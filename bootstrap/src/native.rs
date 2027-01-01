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

const FLAGS: &[&str] = &["-Wno-override-module", "-O0", "-c", "-x", "ir"];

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
fn profile(cache: &Cache) -> Result<Option<String>> {
    let output = clang(
        Command::new("clang")
            .args(FLAGS)
            .args(["-###", "-", "-o", "/dev/null"]),
    )?;
    let plan = String::from_utf8_lossy(&output.stderr);
    if !plan.contains("-cc1") || !plan.contains("-triple") || !plan.contains("version") {
        return Ok(None);
    }
    Ok(Some(cache.digest(&(FLAGS, &output.stderr))))
}

pub fn build(p: &Program, graph: &Graph, cache: &Cache, exe: &Path, opt: &str) -> Result<Value> {
    if !p.functions.contains_key("main") {
        return Err(Diagnostic::new(
            "BYG2007",
            "define function main() to run a program",
        ));
    }
    let profile = if opt == "-O0" && std::env::var_os("BYG_NO_CACHE").is_none() {
        profile(cache)?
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
    for (index, name) in graph.reachable("main").into_iter().enumerate() {
        if crate::cancelled() {
            return Err(Diagnostic::new("BYG9006", "cancelled"));
        }
        let key = cache.digest(&(&profile, &graph.definitions[name]));
        let object = dir.path().join(format!("{index}.o"));
        if let Some(data) = cache.read_blob("object", &key) {
            fs::write(&object, data)?;
            reused.push(name);
        } else {
            let input = dir.path().join(format!("{index}.ll"));
            fs::write(&input, llvm::object_ir(p, graph, name)?)?;
            clang(
                Command::new("clang")
                    .args(FLAGS)
                    .arg(&input)
                    .arg("-o")
                    .arg(&object),
            )?;
            cache.record_blob("object", &key, &fs::read(&object)?);
            compiled.push(name);
        }
        link.arg(object);
    }
    // Always relink against the current system libraries and startup objects.
    clang(link.arg("-o").arg(exe))?;
    Ok(json!({"mode":"definitions","compiled":compiled,"reused":reused}))
}
