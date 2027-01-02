//! Compare named components under AIP-180. Never infer semantic compatibility.
use super::{Field, Report, resource};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Serialize)]
pub(super) struct Change {
    pub name: String,
    pub aspect: &'static str,
    pub breaking: bool,
}

type Attributes = BTreeMap<&'static str, Value>;
type Surface = BTreeMap<String, Attributes>;

fn surface(report: &Report) -> Surface {
    let mut surface = Surface::new();
    for file in &report.files {
        surface.insert(
            format!("file:{file}"),
            BTreeMap::from([("kind", json!("file"))]),
        );
    }
    let local = |file: &str| {
        report
            .files
            .binary_search_by(|name| name.as_str().cmp(file))
            .is_ok()
    };
    for service in report
        .pool
        .services()
        .filter(|s| local(s.parent_file().name()))
    {
        surface.insert(
            service.full_name().into(),
            BTreeMap::from([
                ("kind", json!("service")),
                ("file", json!(service.parent_file().name())),
            ]),
        );
    }
    for method in &report.methods {
        surface.insert(
            method.name.clone(),
            BTreeMap::from([
                ("kind", json!("method")),
                ("input", json!(method.input)),
                ("output", json!(method.output)),
                (
                    "streaming",
                    json!([method.client_streaming, method.server_streaming]),
                ),
                ("http", json!(method.http)),
                ("signatures", json!(method.signatures)),
            ]),
        );
    }
    for enumeration in report
        .pool
        .all_enums()
        .filter(|e| local(e.parent_file().name()))
    {
        surface.insert(
            enumeration.full_name().into(),
            BTreeMap::from([
                ("kind", json!("enum")),
                ("file", json!(enumeration.parent_file().name())),
            ]),
        );
        for value in enumeration.values() {
            surface.insert(
                format!("{}.{}", enumeration.full_name(), value.name()),
                BTreeMap::from([
                    ("kind", json!("enumValue")),
                    ("number", json!(value.number())),
                ]),
            );
        }
    }
    for message in report
        .pool
        .all_messages()
        .filter(|m| !m.is_map_entry() && local(m.parent_file().name()))
    {
        surface.insert(
            message.full_name().into(),
            BTreeMap::from([
                ("kind", json!("message")),
                ("file", json!(message.parent_file().name())),
                ("resourceType", json!(resource(&message).map(|r| r.kind))),
                (
                    "patterns",
                    json!(resource(&message).map(|r| r.patterns).unwrap_or_default()),
                ),
            ]),
        );
        for field in message.fields() {
            let item = Field::describe(&field);
            let oneof = field
                .containing_oneof()
                .filter(|o| !o.is_synthetic())
                .map(|o| o.name().to_owned());
            surface.insert(
                field.full_name().into(),
                BTreeMap::from([
                    ("kind", json!("field")),
                    ("number", json!(item.number)),
                    ("type", json!(item.kind)),
                    ("format", json!(item.format)),
                    ("jsonName", json!(field.json_name())),
                    ("repeated", json!(item.repeated)),
                    ("oneof", json!(oneof)),
                    ("presence", json!(field.supports_presence())),
                    (
                        "resourceReference",
                        json!([item.resource_reference, item.child_reference]),
                    ),
                    (
                        "required",
                        json!(
                            field.is_required() || item.behaviors.iter().any(|b| b == "REQUIRED")
                        ),
                    ),
                    ("behaviors", json!(item.behaviors)),
                ]),
            );
        }
    }
    surface
}

pub(super) fn compare(before: &Report, after: &Report) -> Vec<Change> {
    let old = surface(before);
    let mut new = surface(after);
    let mut changes = Vec::new();
    for (name, previous) in &old {
        let Some(current) = new.remove(name) else {
            changes.push(Change {
                name: name.clone(),
                aspect: "removed",
                breaking: true,
            });
            continue;
        };
        for (&aspect, value) in previous {
            if current.get(aspect) == Some(value) {
                continue;
            }
            let breaking = match aspect {
                "required" => current.get("required") == Some(&Value::Bool(true)),
                "behaviors" | "presence" => false,
                "http" | "signatures" | "patterns" => !current
                    .get(aspect)
                    .and_then(Value::as_array)
                    .is_some_and(|new| value.as_array().is_some_and(|old| new.starts_with(old))),
                _ => true,
            };
            changes.push(Change {
                name: name.clone(),
                aspect,
                breaking,
            });
        }
    }
    for (name, attrs) in new {
        let required = attrs.get("required") == Some(&Value::Bool(true));
        let existing = name
            .rsplit_once('.')
            .is_some_and(|(parent, _)| old.contains_key(parent));
        changes.push(Change {
            name,
            aspect: "added",
            breaking: required && existing,
        });
    }
    changes.sort_by(|a, b| (&a.name, a.aspect).cmp(&(&b.name, b.aspect)));
    changes
}
