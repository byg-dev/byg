//! Descriptor-bound admission requests. No caller-supplied actor or tenant.
use super::{Method, Report, request};
use crate::interpreter::Interpreter;
use crate::model::{Diagnostic, Result};
use prost_reflect::{DynamicMessage, ReflectMessage, Value};
use protox::prost::{Message, encoding::decode_key};
use serde::Deserialize;
use serde_json::json;

fn invalid() -> Diagnostic {
    let mut error = Diagnostic::new(
        "BYG5006",
        "expected a unique Admit route, resource name and valid admission body",
    );
    let failure = crate::failure::Failure::InvalidInput;
    error.status = failure.diagnostic().status;
    error.failure = Some(failure);
    error
}

fn violation(field: &str, description: &str) -> Diagnostic {
    let mut error = invalid();
    error.message = format!("{field} · {description}");
    if let Some(status) = &mut error.status
        && let Some(details) = status["details"].as_array_mut()
    {
        details.push(json!({
            "@type":"type.googleapis.com/google.rpc.BadRequest",
            "fieldViolations":[{"field":field, "description":description}]
        }));
    }
    error
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Body {
    #[serde(default, alias = "request_id")]
    request_id: String,
    #[serde(default, alias = "validate_only")]
    validate_only: bool,
}

// Protobuf merges repeated scalar keys. A second spelling of validateOnly
// must never turn a dry run into a write before we inspect the request.
#[derive(Deserialize)]
struct ConnectBody {
    #[serde(rename = "name")]
    _name: String,
    #[serde(flatten)]
    _body: Body,
}

pub(super) fn bind<'a>(
    report: &'a Report,
    path: &str,
    body: &[u8],
) -> Result<(&'a Method, DynamicMessage)> {
    if body.len() > 65536 || !body.trim_ascii_start().starts_with(b"{") {
        return Err(invalid());
    }
    let body: Body = serde_json::from_slice(body).map_err(|_| invalid())?;
    let library = request::resource_program()?;
    let mut interpreter = Interpreter::new(&library);
    if !body.request_id.is_empty() && !interpreter.valid_uuid4(&body.request_id)? {
        return Err(violation("request_id", "Use a UUIDv4 request ID."));
    }
    let (version, name) = path
        .strip_prefix('/')
        .and_then(|s| s.strip_suffix(":admit"))
        .and_then(|s| s.split_once('/'))
        .ok_or_else(invalid)?;
    let (collection, _) = name.split_once('/').ok_or_else(invalid)?;
    let template = format!("/{version}/{{name={collection}/*}}:admit");
    let mut candidates = report
        .methods
        .iter()
        .filter(|rpc| rpc.is_admit() && rpc.http.iter().any(|binding| binding.path == template));
    let rpc = candidates.next().ok_or_else(invalid)?;
    if candidates.next().is_some() {
        return Err(invalid());
    }
    if !interpreter.matches_resource(name, &format!("{collection}/*"))? {
        return Err(violation(
            "name",
            "Use a resource name with a lower-case resource ID.",
        ));
    }
    let desc = report
        .pool
        .get_message_by_name(&rpc.input)
        .ok_or_else(invalid)?;
    let mut input = DynamicMessage::new(desc);
    input
        .try_set_field_by_name("name", Value::String(name.into()))
        .map_err(|_| invalid())?;
    // Omitted scalar fields must round-trip through proto3's default elision.
    if !body.request_id.is_empty() {
        input
            .try_set_field_by_name("request_id", Value::String(body.request_id))
            .map_err(|_| invalid())?;
    }
    if body.validate_only {
        input
            .try_set_field_by_name("validate_only", Value::Bool(true))
            .map_err(|_| invalid())?;
    }
    Ok((rpc, input))
}

// Decode Connect with the declared descriptor, then require exactly the same
// binding as REST. A binary sender cannot select an undeclared field or route.
pub(super) fn connect<'a>(
    report: &'a Report,
    route: &str,
    bytes: &[u8],
    binary: bool,
) -> Result<(&'a Method, DynamicMessage)> {
    let rpc = report
        .methods
        .iter()
        .find(|rpc| rpc.is_admit() && rpc.connect_path == route)
        .ok_or_else(invalid)?;
    let desc = report
        .pool
        .get_message_by_name(&rpc.input)
        .ok_or_else(invalid)?;
    let input = if binary {
        // This profile has exactly three singular fields. Reject repeated
        // tags before protobuf merges them, regardless of field order.
        let mut input = DynamicMessage::new(desc.clone());
        let mut seen = Vec::with_capacity(3);
        let mut rest = bytes;
        while !rest.is_empty() {
            let (tag, wire) = decode_key(&mut rest).map_err(|_| invalid())?;
            if desc.get_field(tag).is_none() || seen.contains(&tag) {
                return Err(invalid());
            }
            seen.push(tag);
            input
                .merge_field(tag, wire, &mut rest, Default::default())
                .map_err(|_| invalid())?;
        }
        input
    } else {
        serde_json::from_slice::<ConnectBody>(bytes).map_err(|_| invalid())?;
        let mut decoder = serde_json::Deserializer::from_slice(bytes);
        let value = DynamicMessage::deserialize(desc, &mut decoder).map_err(|_| invalid())?;
        decoder.end().map_err(|_| invalid())?;
        value
    };
    let name = super::string(&input, "name");
    let binding = rpc.http.first().ok_or_else(invalid)?;
    let prefix = binding.path.split_once('{').ok_or_else(invalid)?.0;
    let path = format!("{prefix}{name}:admit");
    let mut body = input.clone();
    body.clear_field_by_name("name");
    let body = serde_json::to_vec(&body).map_err(|_| invalid())?;
    let (selected, checked) = bind(report, &path, &body)?;
    if selected.name != rpc.name || checked.encode_to_vec() != input.encode_to_vec() {
        return Err(invalid());
    }
    Ok((rpc, checked))
}

pub(super) fn provider(plan: &crate::admission::Plan, rpc: &Method) -> Result<String> {
    let binding = &plan.binding;
    let method = format!("Admit{}", binding.resource);
    let suffix = format!("/{{name={}/*}}:admit", binding.collection);
    if rpc.name.rsplit('.').next() != Some(method.as_str())
        || !matches!(rpc.http.as_slice(), [route] if route.path.ends_with(&suffix))
    {
        return Err(binding.error(
            "BYG6004",
            "admission resource or collection disagrees with the selected RPC",
        ));
    }
    Ok(format!(
        "gate.admit_{}",
        binding.resource.to_ascii_lowercase()
    ))
}

pub(super) fn preview(
    report: &Report,
    rpc: &Method,
    request: &DynamicMessage,
    path: &str,
    body: &[u8],
) -> Result<serde_json::Value> {
    let bytes = request.encode_to_vec();
    let json = serde_json::to_vec(request).map_err(|_| invalid())?;
    for (payload, binary) in [(&bytes, true), (&json, false)] {
        if &connect(report, &rpc.connect_path, payload, binary)?.1 != request {
            return Err(invalid());
        }
    }
    Ok(json!({
        "conformance": report.conformance,
        "descriptorSha256": report.descriptor_sha256,
        "input": request.descriptor().full_name(),
        "http": {"method":"POST", "path":path, "body":serde_json::from_slice::<serde_json::Value>(body).map_err(|_|invalid())?},
        "connect": {
            "method":"POST","path":rpc.connect_path,
            "headers":{"content-type":"application/proto","connect-protocol-version":"1"},
            "bodyHex":request::hex(&bytes)
        },
        "message": request
    }))
}
