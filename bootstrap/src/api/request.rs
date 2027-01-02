//! Offline AIP-127 Get binding to a unary Connect request. No network access.
use super::Report;
use crate::cache::Cache;
use crate::interpreter::Interpreter;
use crate::model::{Diagnostic, Result};
use crate::{check, parser};
use protox::prost::Message;
use protox::prost_reflect::{DynamicMessage, ReflectMessage, Value};
use serde_json::json;
use std::fmt::Write as _;

fn invalid() -> Diagnostic {
    Diagnostic::new(
        "BYG5003",
        "no unique supported Get binding for this resource path",
    )
}

pub(super) fn bind<'a>(
    report: &'a Report,
    path: &str,
) -> Result<(&'a super::Method, DynamicMessage)> {
    let (version, name) = path
        .strip_prefix('/')
        .and_then(|p| p.split_once('/'))
        .ok_or_else(invalid)?;
    let prefix = format!("/{version}/{{name=");
    let invalid_library = || Diagnostic::new("BYG9007", "invalid embedded resource library");
    let program = parser::parse(include_str!("../../../standard/resources/resources.byg"))
        .map_err(|_| invalid_library())?;
    check::analyze(&program, &Cache::disabled()).map_err(|_| invalid_library())?;
    let mut matched = None;
    for rpc in &report.methods {
        if !rpc
            .name
            .rsplit('.')
            .next()
            .is_some_and(|s| s.starts_with("Get"))
        {
            continue;
        }
        for binding in &rpc.http {
            if let Some(shape) = binding
                .path
                .strip_prefix(&prefix)
                .and_then(|v| v.strip_suffix('}'))
                && Interpreter::new(&program).matches_resource(name, shape)?
            {
                if matched.is_some() {
                    return Err(invalid());
                }
                matched = Some(rpc);
            }
        }
    }
    let rpc = matched.ok_or_else(invalid)?;
    let input = report
        .pool
        .get_message_by_name(&rpc.input)
        .ok_or_else(invalid)?;
    let mut request = DynamicMessage::new(input);
    request
        .try_set_field_by_name("name", Value::String(name.into()))
        .map_err(|_| invalid())?;
    Ok((rpc, request))
}

pub(super) fn hex(bytes: &[u8]) -> String {
    let mut hex = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(hex, "{byte:02x}").expect("write string");
    }
    hex
}

pub(super) fn preview(report: &Report, path: &str) -> Result<serde_json::Value> {
    let (rpc, request) = bind(report, path)?;
    let name = super::string(&request, "name");
    let output = report
        .pool
        .get_message_by_name(&rpc.output)
        .ok_or_else(invalid)?;
    let handler = super::handler::preview(&request.descriptor(), &output)?;
    Ok(json!({
        "conformance": report.conformance,
        "descriptorSha256": report.descriptor_sha256,
        "input": rpc.input,
        "handler":handler,
        "http": {"method": "GET", "path": path},
        "connect": {
            "method": "POST", "path": rpc.connect_path,
            "headers": {"content-type": "application/proto", "connect-protocol-version": "1"},
            "bodyHex": hex(&request.encode_to_vec())
        },
        "message": {"name": name}
    }))
}
