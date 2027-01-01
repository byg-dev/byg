//! Debug builds reuse separate native definitions. Release builds give LLVM
//! the whole reachable program so that cross-function optimization stays legal.
use crate::cache::Cache;
use crate::check::Graph;
use crate::llvm;
use crate::model::{Diagnostic, Program, Result};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::process::Command;

fn clang(command: &mut Command) -> Result<std::process::Output> {
    let output = command
        .output()
        .map_err(|e| Diagnostic::new("BYG9003", format!("cannot run Clang ({e})")))?;
    if !output.status.success() {
        return Err(Diagnostic::new(
            "BYG9003",
            String::from_utf8_lossy(&output.stderr),
        ));
    }
    Ok(output)
}

// Ask the driver for the effective target, CPU, SDK, version and cc1 options.
// A driver with no identifiable compilation plan uses the clean build path.
fn profile(cache: &Cache, flags: &[&str]) -> Result<Option<String>> {
    let output = clang(
        Command::new("clang")
            .args(flags)
            .args(["-###", "-", "-o", "/dev/null"]),
    )?;
    let plan = String::from_utf8_lossy(&output.stderr);
    if !plan.contains("-cc1") || !plan.contains("-triple") || !plan.contains("version") {
        return Ok(None);
    }
    Ok(Some(cache.digest(&(flags, &output.stderr))))
}

pub fn build(p: &Program, graph: &Graph, cache: &Cache, exe: &Path, opt: &str) -> Result<Value> {
    if !p.functions.contains_key("main") {
        return Err(Diagnostic::new(
            "BYG2007",
            "define function main() to run a program",
        ));
    }
    let flags = ["-Wno-override-module", opt, "-c", "-x", "ir"];
    let profile = if cache.available() {
        profile(cache, &flags)?
    } else {
        None
    };
    let Some(profile) = profile else {
        llvm::compile(&llvm::lower(p, graph, "main")?, exe, opt)?;
        return Ok(json!({"mode":"whole","compiled":graph.reachable("main"),"reused":[]}));
    };
    let dir = tempfile::tempdir()?;
    let mut compiled = Vec::new();
    let mut reused = Vec::new();
    let mut link = Command::new("clang");
    // LLVM may inline across any reachable definition in a release build.
    // Key the entire optimized object by main's transitive behavior. Debug
    // calls cross object boundaries and depend only on callee signatures.
    let whole = opt != "-O0";
    let reachable = graph.reachable("main");
    let units = if whole {
        vec!["main"]
    } else {
        reachable.iter().copied().collect()
    };
    for (index, name) in units.into_iter().enumerate() {
        if crate::cancelled() {
            return Err(Diagnostic::new("BYG9006", "cancelled"));
        }
        let key = if whole {
            cache.digest(&("whole", &profile, &graph.behavior[name]))
        } else {
            cache.digest(&("definition", &profile, &graph.definitions[name]))
        };
        let object = dir.path().join(format!("{index}.o"));
        let work = if let Some(data) = cache.read_blob("object", &key) {
            fs::write(&object, data)?;
            &mut reused
        } else {
            let input = dir.path().join(format!("{index}.ll"));
            let ir = if whole {
                llvm::lower(p, graph, name)?
            } else {
                llvm::object_ir(p, graph, name)?
            };
            fs::write(&input, ir)?;
            clang(
                Command::new("clang")
                    .args(flags)
                    .arg(&input)
                    .arg("-o")
                    .arg(&object),
            )?;
            cache.record_blob("object", &key, &fs::read(&object)?);
            &mut compiled
        };
        if whole {
            work.extend(reachable.iter().copied());
        } else {
            work.push(name);
        }
        link.arg(object);
    }
    // Always relink against the current system libraries and startup objects.
    clang(link.arg("-o").arg(exe))?;
    let mode = if whole { "whole" } else { "definitions" };
    Ok(json!({"mode":mode,"compiled":compiled,"reused":reused}))
}
