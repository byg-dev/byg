//! AIP-132 List bindings for finite pure collections. The snapshot is bounded
//! by Byg's array limit. Production providers need their own cursor semantics.
use super::{Method, Report, handler, request, string};
use crate::failure::Failure;
use crate::interpreter::Interpreter;
use crate::model::{Program, Result};
use prost_reflect::{DynamicMessage, Kind, MessageDescriptor, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Pagination {
    pub default_page_size: usize,
    pub max_page_size: usize,
    pub max_snapshot_size: usize,
}

pub(super) const PAGINATION: Pagination = Pagination {
    default_page_size: 50,
    max_page_size: 1000,
    max_snapshot_size: 1024,
};

pub(super) enum Scope<'a> {
    Root,
    Parent(&'a str),
}

pub(super) fn match_path<'a>(
    path: &'a str,
    binding: &str,
    library: &Program,
) -> Result<Option<Scope<'a>>> {
    let Some((prefix, pattern)) = binding.split_once("{parent=") else {
        return Ok((binding == path).then_some(Scope::Root));
    };
    let Some((shape, suffix)) = pattern.split_once('}') else {
        return Ok(None);
    };
    let Some(parent) = path
        .strip_prefix(prefix)
        .and_then(|s| s.strip_suffix(suffix))
    else {
        return Ok(None);
    };
    Ok(Interpreter::new(library)
        .matches_resource(parent, shape)?
        .then_some(Scope::Parent(parent)))
}

pub(super) fn bind_query(
    input: MessageDescriptor,
    scope: Scope<'_>,
    query: Option<&str>,
) -> Result<DynamicMessage> {
    if input.get_field_by_name("parent").is_some() != matches!(scope, Scope::Parent(_)) {
        return Err(request::invalid());
    }
    let mut message = DynamicMessage::new(input);
    let mut set = |key, value| {
        message
            .try_set_field_by_name(key, value)
            .map_err(|_| request::invalid())
    };
    if let Scope::Parent(name) = scope {
        set("parent", Value::String(name.into()))?;
    }
    let mut seen = BTreeSet::new();
    for pair in query.into_iter().flat_map(|q| q.split('&')) {
        let (key, value) = pair.split_once('=').ok_or_else(request::invalid)?;
        if !seen.insert(key) {
            return Err(request::invalid());
        }
        match key {
            "pageSize" => {
                if value.starts_with('+') {
                    return Err(request::invalid());
                }
                let size = value.parse::<i32>().map_err(|_| request::invalid())?;
                if size != 0 {
                    set("page_size", Value::I32(size))?;
                }
            }
            "pageToken"
                if value.len() <= 1024
                    && value
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_.~".contains(&b)) =>
            {
                if !value.is_empty() {
                    set("page_token", Value::String(value.into()))?;
                }
            }
            _ => return Err(request::invalid()),
        }
    }
    Ok(message)
}

fn item(output: &MessageDescriptor) -> Result<MessageDescriptor> {
    match output.get_field(1).map(|field| field.kind()) {
        Some(Kind::Message(resource)) => Ok(resource),
        _ => Err(handler::invalid("expected resource messages at field 1")),
    }
}

// Use the very same resource and request declarations as Get, so one Byg
// file can supply both operations without duplicate types.
pub(super) fn descriptors(
    report: &Report,
    rpc: &Method,
    input: &MessageDescriptor,
    output: &MessageDescriptor,
) -> Result<(MessageDescriptor, MessageDescriptor)> {
    if input.fields().any(|f| {
        f.supports_presence() || !matches!(f.name(), "parent" | "page_size" | "page_token")
    }) || output.fields().len() != 2
        || output.fields().any(|f| f.supports_presence())
    {
        return Err(handler::invalid(
            "List supports only parent, page_size and page_token with repeated resources and next_page_token",
        ));
    }
    let resource = item(output)?;
    let service = rpc.name.rsplit_once('.').ok_or_else(request::invalid)?.0;
    let get_name = format!("{service}.Get{}", resource.name());
    let get = report
        .methods
        .iter()
        .find(|m| m.name == get_name && m.output == resource.full_name())
        .and_then(|m| report.pool.get_message_by_name(&m.input))
        .ok_or_else(|| handler::invalid("missing Get binding for the collection"))?;
    Ok((get, resource))
}

pub(super) struct Page {
    collection: String,
    contract: String,
    method: String,
    size: i32,
    token: String,
    parent: Option<String>,
}

impl Page {
    pub(super) fn new(
        report: &Report,
        rpc: &Method,
        path: &str,
        input: &DynamicMessage,
    ) -> Result<Self> {
        let collection = path
            .split('?')
            .next()
            .and_then(|s| s.strip_prefix('/'))
            .and_then(|p| p.split_once('/'))
            .ok_or_else(request::invalid)?
            .1;
        Ok(Self {
            collection: collection.into(),
            method: rpc.name.clone(),
            contract: report.descriptor_sha256.clone(),
            size: input
                .get_field_by_name("page_size")
                .and_then(|s| s.as_i32())
                .ok_or_else(request::invalid)?,
            token: string(input, "page_token"),
            parent: input
                .get_field_by_name("parent")
                .map(|_| string(input, "parent")),
        })
    }

    pub(super) fn args(&self) -> Vec<String> {
        std::iter::once(self.size.to_string())
            .chain(self.parent.clone())
            .collect()
    }

    // An opaque position in this exact snapshot, never an authorization grant.
    // Page size is deliberately absent so clients may change it (AIP-158).
    fn position(&self, frames: &str, count: usize) -> Result<(usize, usize, Option<String>)> {
        let mut digest = Sha256::new();
        digest.update(b"byg-list-snapshot-v1");
        for part in [&self.contract[..], &self.method, &self.collection, frames] {
            digest.update((part.len() as u64).to_be_bytes());
            digest.update(part.as_bytes());
        }
        let cursor = |index: usize| {
            let hash = digest
                .clone()
                .chain_update((index as u64).to_be_bytes())
                .finalize();
            request::hex(&hash)
        };
        let invalid = || Failure::InvalidInput.diagnostic();
        let size = match self.size {
            ..0 => return Err(invalid()),
            0 => PAGINATION.default_page_size,
            n => (n as usize).min(PAGINATION.max_page_size),
        };
        let start = if self.token.is_empty() {
            0
        } else {
            (1..count)
                .find(|&index| cursor(index) == self.token)
                .ok_or_else(invalid)?
        };
        let end = (start + size).min(count);
        Ok((start, end, (end < count).then(|| cursor(end))))
    }

    pub(super) fn decode(
        &self,
        output: &MessageDescriptor,
        frames: &str,
    ) -> Result<DynamicMessage> {
        let resource = item(output)?;
        let mut rest = frames;
        let mut rows = Vec::new();
        let mut names = BTreeSet::new();
        let library = request::resource_program()?;
        let prefix = format!("{}/", self.collection);
        while !rest.is_empty() {
            let row = handler::decode_row(&resource, &mut rest)?;
            let name = string(&row, "name");
            let id = name.strip_prefix(&prefix).ok_or_else(|| {
                handler::invalid("List returned a resource outside the requested collection")
            })?;
            if !Interpreter::new(&library).valid_resource_id(id)? || !names.insert(name) {
                return Err(handler::invalid(
                    "List must return unique names from the requested collection",
                ));
            }
            rows.push(Value::Message(row));
        }
        let (start, end, next) = self.position(frames, rows.len())?;
        let mut response = DynamicMessage::new(output.clone());
        if start < end {
            response
                .try_set_field_by_number(1, Value::List(rows.drain(start..end).collect()))
                .map_err(|_| handler::invalid("invalid List resource type"))?;
        }
        if let Some(token) = next {
            response
                .try_set_field_by_name("next_page_token", Value::String(token))
                .map_err(|_| handler::invalid("invalid List token type"))?;
        }
        Ok(response)
    }
}
