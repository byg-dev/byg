//! Check the installed compiler without compiling the user's project.
use crate::cache::Cache;
use crate::interpreter::Interpreter;
use crate::model::{Diagnostic, Result, Type};
use crate::{check, llvm, parser, workspace};
use serde_json::{Value, json};
use std::path::Path;

const PROBE: &str = r#"function main(name as Text) returns Text
    require byte_count(name) == 6
    let parts = ["Hello, ", name, "!"]
    return join(parts)"#;

fn invalid_probe() -> Diagnostic {
    Diagnostic::new("BYG9007", "the built-in compiler check failed")
}

pub fn run() -> Result<Value> {
    let verified = workspace::verify(Path::new("byg.toml"))?;
    let lock = if verified.lock.is_empty() {
        "standalone"
    } else {
        "verified"
    };
    let program = parser::parse(PROBE).map_err(|_| invalid_probe())?;
    let graph = check::analyze(&program, &Cache::disabled()).map_err(|_| invalid_probe())?;
    let inputs = [String::from("Søren")];
    let expected = json!("Hello, Søren!");
    if Interpreter::new(&program)
        .main_value(&inputs)
        .map_err(|_| invalid_probe())?
        != expected
    {
        return Err(invalid_probe());
    }
    let ir = llvm::lower(&program, &graph, "main").map_err(|_| invalid_probe())?;
    let dir = tempfile::tempdir()?;
    for (profile, opt) in [("debug", "-O0"), ("release", "-O3")] {
        if crate::cancelled() {
            return Err(Diagnostic::new("BYG9006", "cancelled"));
        }
        let exe = dir.path().join(profile);
        // Tool output can contain local paths and environment values.
        llvm::compile(&ir, &exe, opt).map_err(|_| {
            Diagnostic::new(
                "BYG9003",
                format!("Clang could not compile and link the {profile} check"),
            )
        })?;
        let output = llvm::execute(&exe, &Type::Text, &inputs).map_err(|_| {
            Diagnostic::new("BYG9004", format!("could not run the {profile} check"))
        })?;
        if output != expected {
            return Err(Diagnostic::new(
                "BYG9007",
                format!("{profile} output differed from the expected UTF-8 text"),
            ));
        }
    }

    let version = env!("CARGO_PKG_VERSION");
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    let text = format!(
        "Byg {version} · {os} {arch}\nWorkspace  {lock}\nPassed     interpreter, native debug, native release"
    );
    Ok(json!({
        "version": version,
        "host": {"os": os, "architecture": arch},
        "workspace": lock,
        "passed": ["interpreter", "native-debug", "native-release"],
        "text": text,
    }))
}
