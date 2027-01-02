//! Compare verified snapshots without running executables or exposing literals.
use crate::check::Graph;
use crate::model::{Program, Result};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

pub struct Snapshot {
    pub program: Program,
    pub graph: Graph,
    pub inputs: String,
}

#[derive(Serialize)]
struct Change {
    name: String,
    aspect: &'static str,
}

fn declarations(program: &Program) -> BTreeMap<&str, String> {
    let mut result = BTreeMap::new();
    for (name, f) in &program.functions {
        result.insert(name.as_str(), f.signature(name));
    }
    for (name, r) in &program.records {
        result.insert(name.as_str(), r.declaration(name));
    }
    result
}

pub fn compare(before: &Snapshot, after: &Snapshot) -> Result<Value> {
    let old = declarations(&before.program);
    let new = declarations(&after.program);
    let names = old
        .keys()
        .chain(new.keys())
        .copied()
        .collect::<BTreeSet<_>>();
    let mut changes = Vec::new();
    let mut review = Vec::new();
    if before.graph.admission != after.graph.admission {
        changes.push(Change {
            name: "admit".into(),
            aspect: "admission",
        });
        if before.graph.admission.is_some() {
            review.push("admit");
        }
    }
    for name in names {
        if crate::cancelled() {
            return Err(crate::model::Diagnostic::new("BYG9006", "cancelled"));
        }
        let mut add = |aspect| {
            changes.push(Change {
                name: name.to_owned(),
                aspect,
            })
        };
        match (old.get(name), new.get(name)) {
            (None, Some(_)) => add("added"),
            (Some(_), None) => {
                add("removed");
                review.push(name);
            }
            (Some(a), Some(b)) => {
                if a != b {
                    add(if before.program.records.contains_key(name) {
                        "layout"
                    } else {
                        "signature"
                    });
                    review.push(name);
                }
                if let (Some(a), Some(b)) = (
                    before.program.functions.get(name),
                    after.program.functions.get(name),
                ) && serde_json::to_vec(&a.body).expect("serializable body")
                    != serde_json::to_vec(&b.body).expect("serializable body")
                {
                    add("body");
                }
            }
            _ => unreachable!("union of names"),
        }
    }
    let affected = after
        .graph
        .behavior
        .iter()
        .filter(|(name, key)| before.graph.behavior.get(*name) != Some(*key))
        .map(|(name, _)| name.as_str())
        .collect::<Vec<_>>();
    let tests = affected
        .iter()
        .copied()
        .filter(|n| n.starts_with("test_"))
        .collect::<Vec<_>>();
    let inputs = before.inputs != after.inputs;
    let added = after
        .program
        .imports
        .difference(&before.program.imports)
        .collect::<Vec<_>>();
    let removed = before
        .program
        .imports
        .difference(&after.program.imports)
        .collect::<Vec<_>>();
    let mut text = String::from("# Byg source changes\n\n");
    if changes.is_empty() && !inputs && added.is_empty() && removed.is_empty() {
        text.push_str("No declaration or implementation changes.\n");
    }
    for module in &added {
        writeln!(text, "- Added import `{module}`").expect("write string");
    }
    for module in &removed {
        writeln!(text, "- Removed import `{module}`").expect("write string");
    }
    if inputs {
        text.push_str("- Workspace or toolchain inputs changed.\n");
    }
    for change in &changes {
        writeln!(text, "- `{}` · {}", change.name, change.aspect).expect("write string");
    }
    if !review.is_empty() {
        text.push_str("\n## Review compatibility\n\n");
        for name in &review {
            writeln!(text, "- `{name}`").expect("write string");
        }
    }
    writeln!(text, "\n## Affected tests ({})\n", tests.len()).expect("write string");
    for name in &tests {
        writeln!(text, "- `{name}`").expect("write string");
    }
    text.push_str("\nSource comparison only. Tests have not been executed.");
    Ok(
        json!({"text":text,"changes":changes,"review":review,"inputsChanged":inputs,
        "imports":{"added":added,"removed":removed},"affected":affected,"affectedTests":tests}),
    )
}
