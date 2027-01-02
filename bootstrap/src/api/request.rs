//! Offline AIP-127 Get and List bindings to a unary Connect request. No network access.
use super::Report;
use crate::cache::Cache;
use crate::interpreter::Interpreter;
use crate::model::{Diagnostic, Program, Result};
use crate::{check, parser};
use protox::prost::Message;
use protox::prost_reflect::{DynamicMessage, Value};
use serde_json::json;
use std::fmt::Write as _;
use std::rc::Rc;

pub(super) fn invalid() -> Diagnostic {
    Diagnostic::new(
        "BYG5003",
        "no unique supported Get or List binding for this resource path",
    )
}

pub(super) fn resource_program() -> Result<Rc<Program>> {
    // The AST uses Rc. Reuse it on this worker, with fresh interpreter
    // state and execution limits for each request.
    fn compile() -> Option<Rc<Program>> {
        let program =
            parser::parse(include_str!("../../../standard/resources/resources.byg")).ok()?;
        check::analyze(&program, &Cache::disabled()).ok()?;
        Some(Rc::new(program))
    }
    thread_local! {
        static LIBRARY: Option<Rc<Program>> = compile();
    }
    LIBRARY
        .with(Clone::clone)
        .ok_or_else(|| Diagnostic::new("BYG9007", "invalid embedded resource library"))
}

#[test]
fn reuse_checked_library_on_worker() {
    crate::precedence::initialize_for_tests();
    let first = resource_program().expect("checked library");
    let next = resource_program().expect("cached library");
    assert!(Rc::ptr_eq(&first, &next));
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
        if query.is_some() || !rpc.is_get() {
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
    let handler = super::handler::preview(&super::handler::generator()?, report, rpc)?;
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
