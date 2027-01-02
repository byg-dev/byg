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
    if !cache.available() {
        return Ok(None);
    }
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

// Generate IR only on a miss. The caller always links the object against
// the current host libraries, even when code generation can be skipped.
fn object_file(
    cache: &Cache,
    key: &str,
    object: &Path,
    flags: &[&str],
    lower: impl FnOnce(&Path) -> Result<()>,
) -> Result<bool> {
    if let Some(data) = cache.read_blob("object", key) {
        fs::write(object, data)?;
        return Ok(true);
    }
    let input = object.with_extension("ll");
    lower(&input)?;
    clang(
        Command::new("clang")
            .args(flags)
            .arg(input)
            .arg("-o")
            .arg(object),
    )?;
    cache.record_blob("object", key, &fs::read(object)?);
    Ok(false)
}

// A suite's entry point returns the position of the failing test. Preserve
// test order as well as each transitive behavior in the key. Test objects use
// a fixed clock, so they must never share keys with normal builds.
pub fn verify_suite(p: &Program, graph: &Graph, names: &[&String], cache: &Cache) -> Result<Value> {
    let dir = tempfile::tempdir()?;
    let tests: Vec<_> = names
        .iter()
        .map(|name| (name, &graph.behavior[*name]))
        .collect();
    let suite = cache.digest(&tests);
    let mut compiled = Vec::new();
    let mut reused = Vec::new();
    let mut module = None;
    for (label, opt) in [("debug", "-O0"), ("release", "-O3")] {
        if crate::cancelled() {
            return Err(Diagnostic::new("BYG9006", "cancelled"));
        }
        let exe = dir.path().join(label);
        let flags = ["-Wno-override-module", opt, "-c", "-x", "ir"];
        let lower = || llvm::suite(p, graph, names);
        let hit = if let Some(profile) = profile(cache, &flags)? {
            let key = cache.digest(&("suite", profile, &suite));
            let object = exe.with_extension("o");
            let hit = object_file(cache, &key, &object, &flags, |input| {
                fs::write(input, suite_ir(&mut module, lower)?)?;
                Ok(())
            })?;
            clang(Command::new("clang").arg(object).arg("-o").arg(&exe))?;
            hit
        } else {
            llvm::compile(suite_ir(&mut module, lower)?, &exe, opt)?;
            false
        };
        if hit {
            reused.push(label);
        } else {
            compiled.push(label);
        }
        let result = llvm::execute(&exe, &crate::model::Type::Integer, &[])?;
        if result != json!(0) {
            let name = result
                .as_u64()
                .and_then(|n| n.checked_sub(1))
                .and_then(|i| names.get(i as usize))
                .ok_or_else(|| Diagnostic::new("BYG9004", "invalid suite result"))?;
            return Err(Diagnostic::new(
                "BYG3010",
                format!("{name} disagrees with the interpreter at {opt}"),
            )
            .at(p.functions[*name].line, 10)
            .located(p, name));
        }
    }
    Ok(json!({"mode":"suite","compiled":compiled,"reused":reused}))
}

fn suite_ir(module: &mut Option<String>, lower: impl FnOnce() -> Result<String>) -> Result<&str> {
    match module {
        Some(ir) => Ok(ir),
        None => Ok(module.insert(lower()?)),
    }
}

pub fn build(p: &Program, graph: &Graph, cache: &Cache, exe: &Path, opt: &str) -> Result<Value> {
    if !p.functions.contains_key("main") {
        return Err(Diagnostic::new(
            "BYG2007",
            "define function main() to run a program",
        ));
    }
    let flags = ["-Wno-override-module", opt, "-c", "-x", "ir"];
    let Some(profile) = profile(cache, &flags)? else {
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
        let hit = object_file(cache, &key, &object, &flags, |input| {
            let ir = if whole {
                llvm::lower(p, graph, name)?
            } else {
                llvm::object_ir(p, graph, name)?
            };
            fs::write(input, ir)?;
            Ok(())
        })?;
        let work = if hit { &mut reused } else { &mut compiled };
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
