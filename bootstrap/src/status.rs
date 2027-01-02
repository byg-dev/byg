//! A previous successful suite explains changes but never authorizes reuse.
//! Only individual content-addressed pass keys are evidence for a test.
use crate::cache::Cache;
use crate::check::Graph;
use crate::model::Program;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::PathBuf;

fn location(cache: &Cache, files: &[PathBuf]) -> Option<String> {
    let first = files.first()?.canonicalize().ok()?;
    // A one-file input can be a standalone script. Avoid sharing its
    // comparison baseline with another script in the same directory.
    let scope = if files.len() == 1 {
        first.as_path()
    } else {
        first.parent()?
    };
    Some(cache.digest(&scope.to_str()?))
}

pub fn remember(cache: &Cache, files: &[PathBuf], graph: &Graph) {
    if !cache.available() {
        return;
    }
    if let Some(key) = location(cache, files)
        && let Ok(data) = serde_json::to_vec(&graph.definitions)
        && cache.read_blob("suite", &key).as_deref() != Some(&data)
    {
        cache.record_blob("suite", &key, &data);
    }
}

pub fn report(cache: &Cache, files: &[PathBuf], p: &Program, graph: &Graph) -> Value {
    let previous: Option<BTreeMap<String, String>> = location(cache, files)
        .and_then(|key| cache.read_blob("suite", &key))
        .and_then(|data| serde_json::from_slice(&data).ok());
    let mut passes = cache.passes("test");
    let available = cache.available();
    let mut run = BTreeMap::new();
    let mut reuse = Vec::new();
    for (name, f) in &p.functions {
        if !name.starts_with("test_") {
            continue;
        }
        let reason = if f.needs_input {
            "INPUT_REQUIRED"
        } else if f.needs_clock {
            "CLOCK_REQUIRED"
        } else if !available {
            "CACHE_UNAVAILABLE"
        } else if passes.probe(&graph.behavior[name]) {
            reuse.push(name);
            continue;
        } else {
            "NO_MATCHING_PASS"
        };
        let changed = previous.as_ref().map(|prior| {
            graph
                .reachable(name)
                .into_iter()
                .filter(|&n| prior.get(n) != graph.definitions.get(n))
                .collect::<Vec<_>>()
        });
        run.insert(
            name,
            json!({"reason":reason,"changedDefinitionInputs":changed}),
        );
    }
    let mut text = format!(
        "Types   {} checked · {} reused\nTests   {} would run · {} would reuse",
        graph.checked.len(),
        graph.reused.len(),
        run.len(),
        reuse.len()
    );
    for (name, reason) in &run {
        let detail = match reason["reason"].as_str() {
            Some("CLOCK_REQUIRED") => "reads the clock",
            Some("INPUT_REQUIRED") => "reads standard input",
            Some("CACHE_UNAVAILABLE") => "cache unavailable",
            _ => "no matching pass",
        };
        text.push_str(&format!("\n  {name}  {detail}"));
        if let Some(changes) = reason["changedDefinitionInputs"].as_array()
            && !changes.is_empty()
        {
            let names = changes
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(", ");
            text.push_str(&format!(" · changed inputs for {names}"));
        }
    }
    let mut result = json!({
        "available":available,"hasBaseline":previous.is_some(),
        "types":{"checked":graph.checked,"reused":graph.reused},
        "tests":{"wouldRun":run,"wouldReuse":reuse},
    });
    if let Some(plan) = &graph.admission {
        let status = if plan.reused { "reused" } else { "evaluated" };
        text.push_str(&format!(
            "\nAdmission   {} · six decisions {status}",
            plan.binding.policy
        ));
        result["admission"] = json!(plan);
    }
    result["text"] = text.into();
    result
}
