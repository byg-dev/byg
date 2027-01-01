use crate::cache::Cache;
use crate::check;
use crate::interpreter::Interpreter;
use crate::model::{Diagnostic, Program, Result};
use crate::{llvm, parser, workspace};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

const HELP: &str = "Byg · native bootstrap
  byg init [--dry-run]                create a standalone program here
  byg check [FILE]                    verify types and contracts' shape
  byg inspect [FILE]                  show calls, checks and behavior keys
  byg interpret [FILE]                evaluate main with the reference interpreter
  byg run [FILE] [--release]          compile and execute main
  byg build [FILE] [--release]        write a native program to .byg/bin
  byg ir [FILE]                       print generated LLVM IR
  byg test [FILE]                     run pure test_ functions
  byg docs [FILE] [--check]           generate or verify Markdown in .byg/docs
  byg fmt [FILE] [--check]            normalize whitespace
  byg lint [FILE]                     check semantics and formatting

FILE defaults to main.byg. Example: byg run examples/tickets.byg --release
Use --json for one v1 result. Exit 0 success, 1 rejection, 2 usage, 3 tool error, 130 interrupted.";

fn usage(message: &str) -> Diagnostic {
    Diagnostic::new("BYG0001", format!("{message}\n{HELP}"))
}

pub fn run(args: &[String]) -> std::result::Result<Value, Vec<Diagnostic>> {
    let args: Vec<_> = args
        .iter()
        .map(String::as_str)
        .filter(|a| *a != "--json")
        .collect();
    if args.contains(&"--help") || args.is_empty() || args == ["help"] {
        return Ok(json!({"text":HELP}));
    }
    if args == ["--version"] {
        return Ok(json!({"text":env!("CARGO_PKG_VERSION")}));
    }
    let mut positional = args.iter().copied().filter(|a| !a.starts_with('-'));
    let cmd = positional.next().unwrap_or_default();
    let file = positional.next();
    if positional.next().is_some()
        || !matches!(
            cmd,
            "init"
                | "check"
                | "inspect"
                | "interpret"
                | "run"
                | "build"
                | "ir"
                | "test"
                | "docs"
                | "fmt"
                | "lint"
        )
    {
        return Err(vec![usage("unknown command or too many arguments")]);
    }
    for a in &args {
        if a.starts_with('-')
            && !matches!(
                (cmd, *a),
                ("init", "--dry-run")
                    | ("build" | "run", "--release")
                    | ("docs" | "fmt", "--check")
            )
        {
            return Err(vec![usage("unsupported option")]);
        }
    }
    let single = |e| vec![e];
    if cmd == "init" {
        if file.is_some() {
            return Err(vec![usage("run init in the project directory")]);
        }
        return workspace::init(args.contains(&"--dry-run")).map_err(single);
    }
    let path = Path::new(file.unwrap_or("main.byg"));
    if path.extension().is_none_or(|s| s != "byg") {
        return Err(vec![usage("expected a .byg file")]);
    }
    workspace::verify(path).map_err(single)?;
    let source = fs::read_to_string(path).map_err(|e| {
        vec![Diagnostic::new(
            "BYG9001",
            format!("{} ({e})", path.display()),
        )]
    })?;
    let program = parser::parse(&source)?;
    if cmd == "fmt" {
        return workspace::format(path, &source, args.contains(&"--check")).map_err(single);
    }
    let cache = Cache::new();
    let graph = check::analyze(&program, &cache)?;
    match cmd {
        "check" | "inspect" => Ok(json!(graph)),
        "lint" => workspace::format(path, &source, true),
        "test" => tests(&program, &graph, &cache),
        "docs" => workspace::docs(path, &program, &graph, args.contains(&"--check")),
        "interpret" => {
            if program.contains_key("main") {
                Interpreter::new(&program)
                    .call("main", &[])
                    .map(|v| json!({"value":v}))
            } else {
                Err(Diagnostic::new(
                    "BYG2007",
                    "define function main() to run a program",
                ))
            }
        }
        "ir" => llvm::lower(&program, "main").map(|text| json!({"text":text})),
        _ => native(
            &program,
            path,
            cmd,
            if args.contains(&"--release") {
                "-O3"
            } else {
                "-O0"
            },
        ),
    }
    .map_err(single)
}
fn tests(program: &Program, graph: &check::Graph, cache: &Cache) -> Result<Value> {
    let mut passed = Vec::new();
    let mut reused = Vec::new();
    for (name, f) in program {
        if !name.starts_with("test_") {
            continue;
        }
        let key = &graph.behavior[name];
        if cache.hit("test", key) {
            reused.push(name);
            continue;
        }
        if Interpreter::new(program).call(name, &[])? != 1 {
            return Err(Diagnostic::new("BYG3003", format!("{name} returned false")).at(f.line, 10));
        }
        passed.push(name);
        cache.record("test", key);
    }
    if passed.is_empty() && reused.is_empty() {
        return Err(Diagnostic::new(
            "BYG3004",
            "define a test_ function returning Bool",
        ));
    }
    Ok(json!({"passed":passed,"reused":reused,"engine":"interpreter"}))
}
fn native(program: &Program, path: &Path, cmd: &str, opt: &str) -> Result<Value> {
    let ir = llvm::lower(program, "main")?;
    let dir = tempfile::tempdir()?;
    let exe = dir.path().join("program");
    llvm::compile(&ir, &exe, opt)?;
    if crate::cancelled() {
        return Err(Diagnostic::new("BYG9006", "cancelled"));
    }
    if cmd == "run" {
        return llvm::execute(&exe).map(|v| json!({"value":v}));
    }
    let target = workspace::output(path, "bin")?;
    fs::create_dir_all(&target)?;
    let output = target.join(path.file_stem().expect("checked extension"));
    let tmp = tempfile::NamedTempFile::new_in(&target)?;
    fs::copy(exe, tmp.path())?;
    tmp.persist(&output).map_err(|e| e.error)?;
    Ok(json!({"artifact":output,"optimization":opt}))
}
