//! Offline AIP-127 Get and List bindings to a unary Connect request. No network access.
use super::Report;
use crate::cache::Cache;
use crate::interpreter::Interpreter;
use crate::model::{Diagnostic, Program, Result};
use crate::{check, parser};
use protox::prost::Message;
use protox::prost_reflect::{DynamicMessage, ReflectMessage, Value};
use serde_json::json;
use std::fmt::Write as _;

pub(super) fn invalid() -> Diagnostic {
    Diagnostic::new(
        "BYG5003",
        "no unique supported Get or List binding for this resource path",
    )
}

pub(super) fn resource_program() -> Result<Program> {
    let invalid_library = || Diagnostic::new("BYG9007", "invalid embedded resource library");
    let program = parser::parse(include_str!("../../../standard/resources/resources.byg"))
        .map_err(|_| invalid_library())?;
    check::analyze(&program, &Cache::disabled()).map_err(|_| invalid_library())?;
    Ok(program)
}

pub(super) fn bind<'a>(
    report: &'a Report,
    path: &str,
) -> Result<(&'a super::Method, DynamicMessage)> {
    let (route, query) = path
        .split_once('?')
        .map_or((path, None), |(p, q)| (p, Some(q)));
    let (version, name) = route
        .strip_prefix('/')
        .and_then(|p| p.split_once('/'))
        .ok_or_else(invalid)?;
    let prefix = format!("/{version}/{{name=");
    let program = resource_program()?;
    let mut matched = None;
    for rpc in &report.methods {
        if rpc.is_list() {
            for binding in &rpc.http {
                if let Some(scope) = super::list::match_path(route, &binding.path, &program)? {
                    if matched.is_some() {
                        return Err(invalid());
                    }
                    matched = Some((rpc, scope));
                }
            }
            continue;
        }
        if query.is_some()
            || !rpc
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
                matched = Some((rpc, super::list::Scope::Root));
            }
        }
    }
    let (rpc, scope) = matched.ok_or_else(invalid)?;
    let input = report
        .pool
        .get_message_by_name(&rpc.input)
        .ok_or_else(invalid)?;
    if rpc.is_list() {
        return Ok((rpc, super::list::bind_query(input, scope, query)?));
    }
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
    let output = report
        .pool
        .get_message_by_name(&rpc.output)
        .ok_or_else(invalid)?;
    let handler = super::handler::preview(report, rpc, &request.descriptor(), &output)?;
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
        "message": request
    }))
}
