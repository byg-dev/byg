//! Descriptor checks for unary resource reads. Unknown coverage stays blocked.
use super::{Field, Method, resource};
use crate::model::Diagnostic;
use protox::prost_reflect::{FileDescriptor, Kind, MethodDescriptor};
use std::collections::BTreeSet;
use std::path::Path;

fn finding(
    root: &Path,
    file: FileDescriptor,
    path: &[i32],
    code: &'static str,
    message: String,
) -> Diagnostic {
    let mut error = Diagnostic::new(code, message);
    error.file = Some(root.join(file.name()));
    if let Some(position) = file
        .file_descriptor_proto()
        .source_code_info
        .as_ref()
        .and_then(|info| info.location.iter().find(|pos| pos.path == path))
        && let [line, column, ..] = position.span.as_slice()
    {
        error = error.at((*line + 1) as usize, (*column + 1) as usize);
    }
    error
}

// Accept ordinary alternating collection/identifier resource patterns here.
// Singleton resources and other special forms still need separate evidence.
fn get_path(version: &str, pattern: &str) -> Option<String> {
    let mut variables = BTreeSet::new();
    let mut parts = Vec::new();
    let mut segments = pattern.split('/');
    while let Some(collection) = segments.next() {
        let id = segments.next()?.strip_prefix('{')?.strip_suffix('}')?;
        if !collection.starts_with(|c: char| c.is_ascii_lowercase())
            || !collection.bytes().all(|c| c.is_ascii_alphanumeric())
            || !id.starts_with(|c: char| c.is_ascii_lowercase())
            || id.ends_with("_id")
            || id.ends_with('_')
            || !id
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
            || !variables.insert(id)
        {
            return None;
        }
        parts.push(collection);
        parts.push("*");
    }
    Some(format!("/{version}/{{name={}}}", parts.join("/")))
}

pub(super) fn validate(
    root: &Path,
    rpc: &MethodDescriptor,
    method: &Method,
    errors: &mut Vec<Diagnostic>,
) {
    let source = rpc.parent_file();
    let version = source.package_name().rsplit('.').next().unwrap_or_default();
    let mut reject = |id, rule: &str| {
        errors.push(finding(
            root,
            source.clone(),
            rpc.path(),
            id,
            format!("{} · {rule}", rpc.full_name()),
        ));
    };
    if !version
        .strip_prefix('v')
        .is_some_and(|s| s.starts_with(|c: char| c.is_ascii_digit()))
    {
        reject(
            "BYG5185",
            "AIP-185 requires a major version at the end of the package",
        );
    }
    if method.http.is_empty() && !(method.client_streaming && method.server_streaming) {
        reject("BYG5127", "AIP-127 requires a google.api.http binding");
    }
    for binding in &method.http {
        if !matches!(binding.method.as_str(), "GET" | "POST" | "PATCH" | "DELETE") {
            reject("BYG5127", "AIP-127 requires a supported HTTP verb");
        }
        if !binding.path.starts_with(&format!("/{version}/")) {
            reject(
                "BYG5185",
                "AIP-185 requires the API version as the first URI segment",
            );
        }
    }
    if let Some(noun) = rpc.name().strip_prefix("Admit") {
        validate_admit(rpc, method, version, noun, reject);
        return;
    }
    if let Some(noun) = rpc.name().strip_prefix("List") {
        validate_list(rpc, method, version, noun, reject);
        return;
    }
    let Some(noun) = rpc.name().strip_prefix("Get") else {
        return;
    };
    let request = rpc.input();
    let response = rpc.output();
    let package = source.package_name();
    if method.client_streaming || method.server_streaming {
        reject("BYG5131", "AIP-131 Get must be unary");
    }
    if noun.is_empty() || method.output != format!("{package}.{noun}") {
        reject("BYG5131", "AIP-131 Get must return its resource directly");
    }
    if method.input != format!("{package}.{}Request", rpc.name()) {
        reject(
            "BYG5131",
            "AIP-131 expects the RPC name followed by Request",
        );
    }
    if method.signatures != ["name"] {
        reject(
            "BYG5131",
            "AIP-131 expects exactly one method_signature of name",
        );
    }
    if method
        .http
        .iter()
        .any(|b| b.method != "GET" || !b.body.is_empty())
    {
        reject("BYG5131", "AIP-131 requires HTTP GET without a body");
    }
    let Some(resource) = resource(&response) else {
        reject(
            "BYG5123",
            "AIP-123 requires google.api.resource on the Get response",
        );
        return;
    };
    if !resource
        .kind
        .split_once('/')
        .is_some_and(|(host, ty)| !host.is_empty() && ty == response.name())
        || resource.patterns.is_empty()
        || resource.plural.is_empty()
        || resource.singular.is_empty()
    {
        reject(
            "BYG5123",
            "AIP-123 requires a matching resource type, pattern, singular and plural",
        );
    }
    if let Some(plural) = upper_first(&resource.plural)
        && !rpc
            .parent_service()
            .methods()
            .any(|m| m.name() == format!("List{plural}"))
        && resource
            .patterns
            .iter()
            .any(|pattern| get_path(version, pattern).is_some())
    {
        reject(
            "BYG5132",
            "AIP-132 requires a List method for a collection resource",
        );
    }
    let paths = resource
        .patterns
        .iter()
        .filter_map(|p| get_path(version, p))
        .collect::<BTreeSet<_>>();
    if paths.len() != resource.patterns.len() {
        reject(
            "BYG5123",
            "AIP-123 requires unique resource patterns. Only alternating collection and ID segments are supported here",
        );
    }
    let bindings = method
        .http
        .iter()
        .map(|b| b.path.clone())
        .collect::<BTreeSet<_>>();
    if bindings != paths || bindings.len() != method.http.len() {
        reject(
            "BYG5131",
            "AIP-131 requires each name binding to match the resource pattern",
        );
    }
    if !response.get_field_by_name("name").is_some_and(|f| {
        f.kind() == Kind::String && !f.is_list() && Field::describe(&f).behaviors == ["IDENTIFIER"]
    }) {
        reject(
            "BYG5122",
            "AIP-122 requires an IDENTIFIER string name on the resource",
        );
    }
    let Some(name) = request.get_field_by_name("name") else {
        reject("BYG5131", "AIP-131 requires a name field in the request");
        return;
    };
    let field = Field::describe(&name);
    if name.kind() != Kind::String
        || name.is_list()
        || field.resource_reference.as_deref() != Some(&resource.kind)
    {
        errors.push(finding(
            root,
            name.parent_file(),
            name.path(),
            "BYG5131",
            format!(
                "{} · AIP-131 requires a string reference to {}",
                name.full_name(),
                resource.kind
            ),
        ));
    }
    if field.behaviors != ["REQUIRED"] {
        errors.push(finding(
            root,
            name.parent_file(),
            name.path(),
            "BYG5203",
            format!(
                "{} · AIP-203 requires REQUIRED on the Get request name",
                name.full_name()
            ),
        ));
    }
    for other in request.fields().filter(|f| f.name() != "name") {
        let behaviors = Field::describe(&other).behaviors;
        if behaviors.is_empty()
            || behaviors
                .iter()
                .any(|v| v == "REQUIRED" || v == "FIELD_BEHAVIOR_UNSPECIFIED")
        {
            errors.push(finding(root,other.parent_file(),other.path(),"BYG5131",format!("{} · AIP-131 allows no additional required fields and AIP-203 requires explicit field behavior", other.full_name())));
        }
    }
}

fn upper_first(name: &str) -> Option<String> {
    let mut chars = name.chars();
    Some(format!(
        "{}{}",
        chars.next()?.to_ascii_uppercase(),
        chars.as_str()
    ))
}

fn validate_list(
    rpc: &MethodDescriptor,
    method: &Method,
    version: &str,
    noun: &str,
    mut reject: impl FnMut(&'static str, &str),
) {
    let request = rpc.input();
    let response = rpc.output();
    let prefix = format!("{}.{}", rpc.parent_file().package_name(), rpc.name());
    if method.input != format!("{prefix}Request") || method.output != format!("{prefix}Response") {
        reject(
            "BYG5132",
            "AIP-132 requires matching List request and response names",
        );
    }
    if method.client_streaming
        || method.server_streaming
        || method
            .http
            .iter()
            .any(|b| b.method != "GET" || !b.body.is_empty())
    {
        reject("BYG5132", "AIP-132 requires unary HTTP GET without a body");
    }
    for (name, kind) in [("page_size", Kind::Int32), ("page_token", Kind::String)] {
        if !request.get_field_by_name(name).is_some_and(|field| {
            field.kind() == kind
                && !field.is_list()
                && Field::describe(&field).behaviors == ["OPTIONAL"]
        }) {
            reject(
                "BYG5158",
                "AIP-158 requires optional int32 page_size and string page_token with AIP-203 behavior",
            );
        }
    }
    if !response
        .get_field_by_name("next_page_token")
        .is_some_and(|f| f.kind() == Kind::String && !f.is_list())
    {
        reject(
            "BYG5158",
            "AIP-158 requires string next_page_token in the response",
        );
    }
    let Some(items) = response.get_field(1).filter(|f| f.is_list()) else {
        reject(
            "BYG5158",
            "AIP-158 requires the repeated resources at field 1",
        );
        return;
    };
    let Kind::Message(item) = items.kind() else {
        reject("BYG5132", "AIP-132 requires repeated resource messages");
        return;
    };
    let Some(resource) = resource(&item) else {
        reject(
            "BYG5123",
            "AIP-123 requires a resource annotation on the collection element",
        );
        return;
    };
    if upper_first(&resource.plural).as_deref() != Some(noun)
        || items.json_name() != resource.plural
    {
        reject(
            "BYG5132",
            "AIP-132 requires the plural resource name on the RPC and repeated field",
        );
    }
    if !rpc
        .parent_service()
        .methods()
        .any(|m| m.name() == format!("Get{}", item.name()) && m.output() == item)
    {
        reject("BYG5131", "AIP-131 requires Get for the listed resource");
    }
    let mut paths = BTreeSet::new();
    let mut has_parent = false;
    for pattern in &resource.patterns {
        let Some((collection, _)) = pattern.rsplit_once('/') else {
            continue;
        };
        if let Some((parent, name)) = collection.rsplit_once('/') {
            has_parent = true;
            if let Some(path) = get_path(version, parent) {
                paths.insert(format!("{}/{name}", path.replacen("{name=", "{parent=", 1)));
            }
        } else {
            paths.insert(format!("/{version}/{collection}"));
        }
    }
    if paths.is_empty()
        || paths != method.http.iter().map(|b| b.path.clone()).collect()
        || paths.len() != method.http.len()
    {
        reject(
            "BYG5132",
            "AIP-132 requires collection paths matching the resource patterns",
        );
    }
    if has_parent {
        if method.signatures != ["parent"]
            || !request.get_field_by_name("parent").is_some_and(|f| {
                let field = Field::describe(&f);
                f.kind() == Kind::String
                    && !f.is_list()
                    && field.behaviors == ["REQUIRED"]
                    && field.child_reference.as_ref() == Some(&resource.kind)
            })
        {
            reject(
                "BYG5132",
                "AIP-132 requires a parent signature and required parent referencing the child type",
            );
        }
    } else if request.get_field_by_name("parent").is_some()
        || (!method.signatures.is_empty() && method.signatures != [""])
    {
        reject(
            "BYG5132",
            "AIP-132 top-level collections have no parent or nonempty signature",
        );
    }
}

// The bootstrap admits just one bounded custom method profile. Report limits
// as such instead of claiming every custom method needs a receipt.
fn validate_admit(
    rpc: &MethodDescriptor,
    method: &Method,
    version: &str,
    noun: &str,
    mut reject: impl FnMut(&'static str, &str),
) {
    let source = rpc.parent_file();
    let package = source.package_name();
    let input = rpc.input();
    let output = rpc.output();
    let resource_name = format!("{package}.{noun}");
    let target = source.parent_pool().get_message_by_name(&resource_name);
    let Some(resource) = target.as_ref().and_then(resource) else {
        reject(
            "BYG5136",
            "Admit requires a declared resource matching its noun",
        );
        return;
    };
    if noun.is_empty()
        || !noun.starts_with(|c: char| c.is_ascii_uppercase())
        || noun.contains("Async")
        || method.client_streaming
        || method.server_streaming
        || method.input != format!("{package}.{}Request", rpc.name())
        || method.output != format!("{package}.{}Response", rpc.name())
        || !rpc
            .parent_service()
            .methods()
            .any(|other| other.name() == format!("Get{noun}"))
    {
        reject(
            "BYG5136",
            "expected a unary Admit method with matching Request, Response and resource Get",
        );
    }
    let pattern = format!("{}/{{{}}}", resource.plural, resource.singular);
    let path = format!("/{version}/{{name={}/*}}:admit", resource.plural);
    if resource.patterns != [pattern]
        || resource.plural.is_empty()
        || !matches!(method.http.as_slice(), [binding] if binding.path == path && binding.method == "POST" && binding.body == "*")
    {
        reject(
            "BYG5136",
            "AIP-136 requires a resource POST with :admit and body *. Only one root collection is supported",
        );
    }
    let matches_field = |name: &str, kind: Kind, behavior: &str| {
        input.get_field_by_name(name).is_some_and(|field| {
            field.kind() == kind
                && !field.is_list()
                && field.containing_oneof().is_none()
                && Field::describe(&field).behaviors == [behavior]
        })
    };
    if input.fields().count() != 3
        || !matches_field("name", Kind::String, "REQUIRED")
        || !input.get_field_by_name("name").is_some_and(|field| {
            let item = Field::describe(&field);
            item.resource_reference.as_deref() == Some(&resource.kind)
                && item.child_reference.is_none()
        })
    {
        reject(
            "BYG5136",
            "expected a required name referencing the resource, request_id and validate_only",
        );
    }
    if !matches_field("request_id", Kind::String, "OPTIONAL")
        || input
            .get_field_by_name("request_id")
            .is_none_or(|field| Field::describe(&field).format.as_deref() != Some("UUID4"))
    {
        reject(
            "BYG5155",
            "this admission profile requires an optional string request_id annotated UUID4 (AIP-155, AIP-202)",
        );
    }
    if !matches_field("validate_only", Kind::Bool, "OPTIONAL") {
        reject(
            "BYG5163",
            "this admission profile requires an optional bool validate_only (AIP-163)",
        );
    }
    if output.fields().count() != 1 || !output.get_field_by_name("admit_time").is_some_and(|f| {
        !f.is_list()
            && f.containing_oneof().is_none()
            && matches!(f.kind(), Kind::Message(m) if m.full_name() == "google.protobuf.Timestamp")
    }) {
        reject(
            "BYG5136",
            "the admission receipt must contain only google.protobuf.Timestamp admit_time",
        );
    }
}
