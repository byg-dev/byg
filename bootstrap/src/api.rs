//! Descriptor inspection and isolated handler verification. Only a complete evidence set can admit a build.
mod admit;
mod changes;
mod display;
mod handler;
mod list;
mod loopback;
mod request;
mod rules;
mod schema;

use crate::model::{Diagnostic, Result};
use crate::workspace;
pub(crate) use display::{render, transport_summary};
use protox::prost_reflect::{
    DynamicMessage, FieldDescriptor, Kind, MessageDescriptor, MethodDescriptor, Value,
};
use serde::Serialize;
use serde_json::json;
use std::fmt::Write as _;
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TestMode {
    Offline,
    Loopback,
}

const AIP_REVISION: &str = "b78e92a9bfdaa03013e32325ba84068ebc570cd8";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Binding {
    method: String,
    path: String,
    body: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Method {
    name: String,
    input: String,
    output: String,
    connect_path: String,
    http: Vec<Binding>,
    signatures: Vec<String>,
    client_streaming: bool,
    server_streaming: bool,
}

#[derive(Serialize)]
struct Resource {
    #[serde(rename = "type")]
    kind: String,
    patterns: Vec<String>,
    singular: String,
    plural: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Field {
    name: String,
    number: u32,
    #[serde(rename = "type")]
    kind: String,
    repeated: bool,
    behaviors: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    format: Option<String>,
    resource_reference: Option<String>,
    child_reference: Option<String>,
}

#[derive(Serialize)]
struct Message {
    name: String,
    resource: Option<Resource>,
    fields: Vec<Field>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Report {
    #[serde(skip)]
    pool: protox::prost_reflect::DescriptorPool,
    aip_revision: &'static str,
    descriptor_sha256: String,
    files: Vec<String>,
    methods: Vec<Method>,
    messages: Vec<Message>,
    findings: Vec<Diagnostic>,
    conformance: &'static str,
}

fn extension(options: &DynamicMessage, name: &str) -> Option<Value> {
    options
        .extensions()
        .find(|(ext, _)| ext.full_name() == name)
        .map(|(_, v)| v.clone())
}

fn string(message: &DynamicMessage, name: &str) -> String {
    message
        .get_field_by_name(name)
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn strings(value: Option<Value>) -> Vec<String> {
    value
        .as_ref()
        .and_then(Value::as_list)
        .unwrap_or_default()
        .iter()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect()
}

fn bindings(rule: &DynamicMessage, result: &mut Vec<Binding>) {
    for verb in ["get", "post", "put", "patch", "delete", "custom"] {
        if rule.has_field_by_name(verb) {
            result.push(Binding {
                method: verb.to_ascii_uppercase(),
                path: string(rule, verb),
                body: string(rule, "body"),
            });
        }
    }
    if let Some(extra) = rule.get_field_by_name("additional_bindings") {
        for nested in extra
            .as_list()
            .unwrap_or_default()
            .iter()
            .filter_map(Value::as_message)
        {
            bindings(nested, result);
        }
    }
}

impl Method {
    fn is_admit(&self) -> bool {
        self.name
            .rsplit('.')
            .next()
            .is_some_and(|s| s.starts_with("Admit"))
    }

    fn is_get(&self) -> bool {
        self.name
            .rsplit('.')
            .next()
            .is_some_and(|s| s.starts_with("Get"))
    }

    fn is_list(&self) -> bool {
        self.name
            .rsplit('.')
            .next()
            .is_some_and(|s| s.starts_with("List"))
    }

    fn describe(method: &MethodDescriptor) -> Self {
        let options = method.options();
        let mut http = Vec::new();
        if let Some(Value::Message(rule)) = extension(&options, "google.api.http") {
            bindings(&rule, &mut http);
        }
        Self {
            name: method.full_name().into(),
            input: method.input().full_name().into(),
            output: method.output().full_name().into(),
            connect_path: format!("/{}/{}", method.parent_service().full_name(), method.name()),
            http,
            signatures: strings(extension(&options, "google.api.method_signature")),
            client_streaming: method.is_client_streaming(),
            server_streaming: method.is_server_streaming(),
        }
    }
}

fn resource(desc: &MessageDescriptor) -> Option<Resource> {
    let Value::Message(value) = extension(&desc.options(), "google.api.resource")? else {
        return None;
    };
    Some(Resource {
        kind: string(&value, "type"),
        patterns: strings(value.get_field_by_name("pattern").map(|v| v.into_owned())),
        singular: string(&value, "singular"),
        plural: string(&value, "plural"),
    })
}

fn type_name(kind: Kind) -> String {
    match kind {
        Kind::Message(m) => m.full_name().into(),
        Kind::Enum(e) => e.full_name().into(),
        scalar => format!("{scalar:?}").to_ascii_lowercase(),
    }
}

impl Field {
    fn describe(field: &FieldDescriptor) -> Self {
        let options = field.options();
        let mut behaviors = Vec::new();
        if let Some(Value::List(list)) = extension(&options, "google.api.field_behavior")
            && let Some(values) = field
                .parent_pool()
                .get_enum_by_name("google.api.FieldBehavior")
        {
            for number in list.iter().filter_map(Value::as_enum_number) {
                let name = values
                    .get_value(number)
                    .map_or_else(|| format!("UNKNOWN_{number}"), |v| v.name().to_owned());
                behaviors.push(name);
            }
        }
        let format = extension(&options, "google.api.field_info")
            .and_then(|v| {
                v.as_message()?
                    .get_field_by_name("format")?
                    .as_enum_number()
            })
            .and_then(|number| {
                field
                    .parent_pool()
                    .get_enum_by_name("google.api.FieldInfo.Format")?
                    .get_value(number)
            })
            .map(|v| v.name().to_owned());
        let reference = extension(&options, "google.api.resource_reference");
        let resource_reference = reference
            .as_ref()
            .and_then(Value::as_message)
            .map(|r| string(r, "type"))
            .filter(|v| !v.is_empty());
        let child_reference = reference
            .as_ref()
            .and_then(Value::as_message)
            .map(|r| string(r, "child_type"))
            .filter(|v| !v.is_empty());
        let kind = match field.kind() {
            Kind::Message(entry) if entry.is_map_entry() => format!(
                "map<{}, {}>",
                type_name(entry.map_entry_key_field().kind()),
                type_name(entry.map_entry_value_field().kind())
            ),
            other => type_name(other),
        };
        Self {
            name: field.name().into(),
            number: field.number(),
            kind,
            repeated: field.is_list(),
            behaviors,
            format,
            resource_reference,
            child_reference,
        }
    }
}

fn inspect(root: &Path) -> Result<Report> {
    let schema = schema::compile(root)?;
    let mut methods = Vec::new();
    let mut messages = Vec::new();
    let mut findings = Vec::new();
    for file in &schema.files {
        let descriptor = schema
            .pool
            .get_file_by_name(file)
            .ok_or_else(|| Diagnostic::new("BYG9007", "missing compiled descriptor"))?;
        if descriptor.package_name().split('.').next() == Some("google") {
            let mut error = Diagnostic::new(
                "BYG5002",
                "the google package namespace is reserved for pinned imports",
            );
            error.file = Some(root.join(file));
            return Err(error);
        }
        for service in descriptor.services() {
            for rpc in service.methods() {
                let method = Method::describe(&rpc);
                rules::validate(root, &rpc, &method, &mut findings);
                methods.push(method);
            }
        }
    }
    for message in schema.pool.all_messages() {
        if !message.is_map_entry()
            && schema
                .files
                .iter()
                .any(|f| f == message.parent_file().name())
        {
            messages.push(Message {
                name: message.full_name().into(),
                resource: resource(&message),
                fields: message
                    .fields()
                    .map(|field| Field::describe(&field))
                    .collect(),
            });
        }
    }
    messages.sort_by(|a, b| a.name.cmp(&b.name));
    methods.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(Report {
        pool: schema.pool,
        files: schema.files,
        descriptor_sha256: schema.digest,
        aip_revision: AIP_REVISION,
        methods,
        messages,
        findings,
        conformance: "incomplete",
    })
}

// Do not interpolate free-form comments, custom options or Markdown from a schema.
fn inline(value: &str) -> String {
    value
        .chars()
        .map(|c| if c.is_control() || c == '`' { ' ' } else { c })
        .collect()
}

impl Report {
    fn markdown(&self) -> Result<String> {
        let generator = handler::generator()?;
        let mut page = String::from(
            "# API reference\n\nGenerated from Protobuf descriptors and bootstrap bindings. API conformance remains incomplete.\n",
        );
        writeln!(page, "\nDescriptor SHA-256 `{}`", self.descriptor_sha256).expect("write string");
        for method in &self.methods {
            writeln!(
                page,
                "\n## `{}`\n\nRequest `{}` → response `{}`\n\n- Connect `{}`",
                method.name, method.input, method.output, method.connect_path
            )
            .expect("write string");
            for binding in &method.http {
                writeln!(
                    page,
                    "- HTTP `{} {}`",
                    binding.method,
                    inline(&binding.path)
                )
                .expect("write string");
            }
            if !self.findings.is_empty() {
                page.push_str("\nResolve the contract findings before testing handlers.\n");
                continue;
            }
            if method.is_admit() {
                page.push_str("\nAdmission preview accepts an optional UUIDv4 request ID and a validation-only flag. The path supplies the resource name. Live verification requires a separate database test.\n");
                continue;
            }
            if (method.is_get() || method.is_list())
                && let Some(binding) = handler::preview(&generator, self, method)?
            {
                writeln!(
                    page,
                    "\nExpected Byg functions for local tests\n\n```byg\n{}\n```",
                    binding.signature
                )
                .expect("write string");
                if let Some(example) = binding.array_example {
                    writeln!(page, "\nFor a fixed collection you can replace the indexed functions with one function. Set the array length to the number of rows. This example returns one row.\n\n```byg\n{example}\n```").expect("write string");
                }
                if let Some(policy) = binding.pagination {
                    writeln!(page, "\nThe bootstrap test provider reads up to {} rows. Omit `pageSize` or set it to zero for {} results per page. Larger requests are capped at {}.",
                                 policy.max_snapshot_size, policy.default_page_size, policy.max_page_size).expect("write string");
                    page.push_str("\nPass `nextPageToken` as `pageToken` to continue. You can change `pageSize` between pages. When `nextPageToken` is absent, the collection is complete. A negative size or an invalid token returns `INVALID_ARGUMENT` (HTTP 400).\n");
                }
                continue;
            }
            page.push_str("\nNo bootstrap handler is available for this method shape.\n");
        }
        for message in &self.messages {
            writeln!(page, "\n## `{}`\n", message.name).expect("write string");
            if let Some(resource) = &message.resource {
                writeln!(page, "Resource `{}`\n", inline(&resource.kind)).expect("write string");
                for pattern in &resource.patterns {
                    writeln!(page, "- Name pattern `{}`", inline(pattern)).expect("write string");
                }
            }
            for field in &message.fields {
                let repeated = if field.repeated { "repeated " } else { "" };
                let mut behavior = if field.behaviors.is_empty() {
                    String::new()
                } else {
                    format!(" · {}", field.behaviors.join(", "))
                };
                if let Some(format) = &field.format {
                    write!(behavior, " · {format}").expect("write string");
                }
                writeln!(
                    page,
                    "- `{} {}{} {}`{behavior}",
                    field.number, repeated, field.kind, field.name
                )
                .expect("write string");
            }
        }
        Ok(page)
    }
}

fn blocked() -> Diagnostic {
    Diagnostic::new(
        "BYG5001",
        "API evidence incomplete. Full AIP coverage, compatibility and runtime checks are required.",
    )
}

pub fn compare(
    before: &Path,
    after: &Path,
    check: bool,
) -> std::result::Result<serde_json::Value, Vec<Diagnostic>> {
    let old = inspect(before).map_err(|e| vec![e])?;
    let mut new = inspect(after).map_err(|e| vec![e])?;
    let changes = changes::compare(&old, &new);
    if check {
        for change in changes.iter().filter(|c| c.breaking) {
            new.findings.push(Diagnostic::new(
                "BYG5180",
                format!(
                    "{} · AIP-180 incompatible change ({})",
                    change.name, change.aspect
                ),
            ));
        }
        new.findings.push(blocked());
        return Err(new.findings);
    }
    Ok(json!({
        "before":old.descriptor_sha256,
        "after":new.descriptor_sha256,
        "conformance":"incomplete",
        "changes":changes,
        "findings":new.findings
    }))
}

pub fn admission_request(
    root: &Path,
    path: &str,
    body: &str,
    policy: Option<(&str, TestMode)>,
) -> std::result::Result<serde_json::Value, Vec<Diagnostic>> {
    let report = inspect(root).map_err(|error| vec![error])?;
    if !report.findings.is_empty() {
        return Err(report.findings);
    }
    let (rpc, request) =
        admit::bind(&report, path, body.as_bytes()).map_err(|error| vec![error])?;
    let mut result = admit::preview(&report, rpc, &request, path, body.as_bytes())
        .map_err(|error| vec![error])?;
    if let Some((file, mode)) = policy {
        // Only the policy is compiled. The descriptor, request and provider
        // binding must be checked on every invocation, even on a warm build.
        let (program, cache) = crate::cli::admission_program(file)?;
        let graph = crate::check::analyze(&program, &cache)?;
        let plan = graph
            .admission
            .as_ref()
            .ok_or_else(|| vec![Diagnostic::new("BYG6001", "missing admission declaration")])?;
        let function = admit::provider(plan, rpc).map_err(|error| vec![error])?;
        let builds = handler::verify_admission(&program, &graph, plan, &cache)
            .map_err(|error| vec![error])?;
        result["admission"] = json!(plan);
        result["postgresFunction"] = json!(function);
        result["builds"] = json!(builds);
        result["databaseExecuted"] = json!(false);
        if mode == TestMode::Loopback {
            #[cfg(unix)]
            {
                let case = loopback::Admission {
                    report: &report,
                    rpc,
                    input: &request,
                    path,
                    body,
                    plan,
                };
                result["transport"] = case.verify().map_err(|error| vec![error])?;
                result["databaseExecuted"] = json!(true);
            }
            #[cfg(not(unix))]
            return Err(vec![Diagnostic::new(
                "BYG9012",
                "admission loopback requires Unix sockets",
            )]);
        }
    }
    Ok(result)
}

pub fn request(
    root: &Path,
    path: &str,
    handler: Option<(&Path, TestMode)>,
) -> std::result::Result<serde_json::Value, Vec<Diagnostic>> {
    let report = inspect(root).map_err(|error| vec![error])?;
    if !report.findings.is_empty() {
        return Err(report.findings);
    }
    if let Some((file, mode)) = handler {
        return handler::test(&report, file, path, mode);
    }
    request::preview(&report, path).map_err(|error| vec![error])
}

pub fn gate(root: &Path) -> Diagnostic {
    match inspect(root) {
        Ok(report) => report.findings.into_iter().next().unwrap_or_else(blocked),
        Err(error) => error,
    }
}

pub fn run(
    action: &str,
    root: &Path,
    check: bool,
) -> std::result::Result<serde_json::Value, Vec<Diagnostic>> {
    let mut report = inspect(root).map_err(|error| vec![error])?;
    match action {
        "inspect" => Ok(json!(report)),
        "check" => {
            report.findings.push(blocked());
            Err(report.findings)
        }
        "docs" => {
            let path = workspace::output(&root.join("api.proto"), "docs")
                .map_err(|e| vec![e])?
                .join("api.md");
            let markdown = report.markdown().map_err(|e| vec![e])?;
            let mut result = workspace::update(&path, &markdown, check).map_err(|e| vec![e])?;
            result["conformance"] = json!(report.conformance);
            Ok(result)
        }
        _ => unreachable!("checked API command"),
    }
}
