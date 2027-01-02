use crate::cache::Cache;
use crate::check;
use crate::interpreter::Interpreter;
use crate::model::{Diagnostic, Program, Result};
use crate::modules::Modules;
use crate::{llvm, parser, workspace};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const HELP: &str = "Byg · native bootstrap
  byg api inspect DIR                 inspect Protobuf descriptors and HTTP bindings
  byg api request DIR PATH            preview a Get or List request offline
  byg api request DIR PATH --body JSON  preview an Admit POST offline
  byg api test DIR FILE PATH [--loopback]  compare a Get or List across three engines
  byg api test DIR FILE PATH --body JSON [--loopback]  verify an Admit policy
  byg api changes BEFORE AFTER        compare two Protobuf source directories
  byg api check DIR [--against BASE]  report API violations and missing evidence
  byg api docs DIR [--check]          generate or verify a Markdown API reference
  byg doctor                          verify the workspace lock and native toolchain
  byg postgres FILE [--check | --dry-run]  generate an offline admission transaction
  byg lock [--check]                  pin or verify project inputs and tool binaries
  byg init [--dry-run]                create a standalone program here
  byg check [FILE]                    verify types and contracts' shape
  byg explain CODE                    explain a diagnostic and suggest a next step
  byg cache status [FILE]             preview local check and test reuse without writing
  byg changes BEFORE AFTER            compare checked sources and list affected tests
  byg inspect affected packages.NAME.FUNCTION  trace tests across a workspace
  byg inspect [FILE]                  show calls, checks and behavior keys
  byg inspect QUERY NAME [FILE]       symbol, callers, dependencies, effects or affected
  byg interpret [FILE] [-- ARGS...]  evaluate main with the reference interpreter
  byg run [FILE] [--release] [-- ARGS...]  compile and execute main
  byg build [FILE] [--release]        write a native program to .byg/bin
  byg ir [FILE]                       print generated LLVM IR
  byg test [FILE] [--native]          check test_ functions and optionally both native profiles
  byg docs [FILE] [--check]           generate or verify Markdown in .byg/docs
  byg fmt [FILE] [--check]            normalize syntax and spacing
  byg lint [FILE]                     check semantics and formatting

FILE can be a directory. Defaults to the workspace or main.byg. Example: byg run examples/tickets.byg --release
Use --json for one v1 result. Exit 0 success, 1 rejection, 2 usage, 3 tool error, 130 interrupted.";

fn usage(message: &str) -> Diagnostic {
    Diagnostic::new("BYG0001", format!("{message}\n{HELP}"))
}

pub fn run(args: &[String]) -> std::result::Result<Value, Vec<Diagnostic>> {
    let (args, inputs) = match args.iter().position(|a| a == "--") {
        Some(i) => (&args[..i], Some(&args[i + 1..])),
        None => (args, None),
    };
    let args: Vec<_> = args
        .iter()
        .map(String::as_str)
        .filter(|a| *a != "--json")
        .collect();
    if args == ["help", "api"] || (args.first() == Some(&"api") && args.contains(&"--help")) {
        const API_HELP: &str = "byg api · Protobuf tools

  byg api inspect contracts                     List methods, bindings and findings
  byg api request contracts /v1/tickets/seat-4   Preview wire bytes and handler types
  byg api request contracts /v1/tickets/a:admit --body '{\"validateOnly\":true}'
      Preview a POST and its Connect encoding without making a request.
  byg api test contracts policy.byg /v1/tickets/a:admit --body '{}'
      Verify the binding and all six decisions in three engines. No live database.
  byg api test contracts policy.byg /v1/tickets/a:admit --body '{}' --loopback
      Exercise three HTTP requests on a private disposable PostgreSQL cluster.
      Requires local server tools. Set BYG_PG_BIN to select their directory.
  byg api test contracts get.byg /v1/tickets/seat-4
      Run a trusted Get handler in the interpreter and two temporary native builds.
  byg api test contracts tickets.byg '/v1/tickets?pageSize=2' --loopback
      List the first page. Pass nextPageToken as pageToken on the next request.
  byg api test contracts get.byg /v1/tickets/seat-4 --loopback
      Also verify REST and unary Connect JSON and Protobuf over local HTTP.
  byg api docs contracts                        Write contracts/.byg/docs/api.md
  byg api docs contracts --check                Report drift without writing
  byg api changes previous contracts            Compare snapshots for review
  byg api check contracts [--against previous]   Reject violations and incomplete evidence

Each directory is a local Protobuf import root. Only --loopback opens local sockets.
The bootstrap lacks full conformance evidence, so api check always rejects.
Use --json for one v1 result. Exit 0 success, 1 rejection, 2 usage, 3 tool error, 130 interrupted.";
        return Ok(json!({"text":API_HELP}));
    }
    if matches!(
        args.as_slice(),
        ["postgres", "--help"] | ["help", "postgres"]
    ) {
        return Ok(json!({"text":crate::admission::HELP}));
    }
    if matches!(args.as_slice(), ["doctor", "--help"] | ["help", "doctor"]) {
        const DOCTOR_HELP: &str = "byg doctor [--json]
Verify the enclosing workspace lock, then compile and run an embedded UTF-8 check
in a temporary directory. Project code stays untouched.

    byg doctor --json

Exit 0 success, 1 workspace rejection, 2 usage, 3 tool error, 130 interrupted.";
        return Ok(json!({"text": DOCTOR_HELP}));
    }
    if args.contains(&"--help") || args.is_empty() || args == ["help"] {
        return Ok(json!({"text":HELP}));
    }
    if args == ["--version"] {
        return Ok(json!({"text":env!("CARGO_PKG_VERSION")}));
    }
    let mut positional = args.iter().copied().filter(|a| !a.starts_with('-'));
    let cmd = positional.next().unwrap_or_default();
    if inputs.is_some() && !matches!(cmd, "run" | "interpret") {
        return Err(vec![usage("program arguments require run or interpret")]);
    }
    let inputs = inputs.unwrap_or_default();
    if cmd == "api" {
        if let ["api", "changes", before, after] | ["api", "check", after, "--against", before] =
            args.as_slice()
        {
            if [before, after]
                .iter()
                .any(|path| path.starts_with('-') || path.is_empty())
            {
                return Err(vec![usage("expected two Protobuf directories")]);
            }
            return crate::api::compare(Path::new(before), Path::new(after), args[1] == "check");
        }
        if let ["api", "test", rest @ ..] = args.as_slice() {
            let mode = if rest.contains(&"--loopback") {
                crate::api::TestMode::Loopback
            } else {
                crate::api::TestMode::Offline
            };
            let positional = rest
                .iter()
                .copied()
                .filter(|arg| *arg != "--loopback")
                .collect::<Vec<_>>();
            if let [root, file, path, "--body", body] = positional.as_slice() {
                if rest.len() > 6
                    || root.starts_with('-')
                    || root.is_empty()
                    || file.starts_with('-')
                    || file.is_empty()
                    || !path.starts_with('/')
                {
                    return Err(vec![usage(
                        "expected api test DIR POLICY PATH --body JSON [--loopback]",
                    )]);
                }
                return crate::api::admission_request(
                    Path::new(root),
                    path,
                    body,
                    Some((file, mode)),
                );
            }
            let [root, file, path] = positional.as_slice() else {
                return Err(vec![usage(
                    "expected api test DIR HANDLER.byg PATH [--loopback]",
                )]);
            };
            if rest.len() > 4
                || root.starts_with('-')
                || root.is_empty()
                || file.starts_with('-')
                || !file.ends_with(".byg")
                || !path.starts_with('/')
            {
                return Err(vec![usage(
                    "expected api test DIR HANDLER.byg PATH [--loopback]",
                )]);
            }
            return crate::api::request(Path::new(root), path, Some((Path::new(file), mode)));
        }
        if let ["api", "request", root, path, "--body", body] = args.as_slice() {
            if root.starts_with('-') || root.is_empty() || !path.starts_with('/') {
                return Err(vec![usage("expected api request DIR PATH --body JSON")]);
            }
            return crate::api::admission_request(Path::new(root), path, body, None);
        }
        if let ["api", "request", root, path] = args.as_slice() {
            if root.starts_with('-') || root.is_empty() || !path.starts_with('/') {
                return Err(vec![usage("expected api request DIR PATH")]);
            }
            return crate::api::request(Path::new(root), path, None);
        }
        let (action, root, check) = match args.as_slice() {
            ["api", action @ ("inspect" | "check" | "docs"), root] => (*action, *root, false),
            ["api", "docs", root, "--check"] => ("docs", *root, true),
            _ => {
                return Err(vec![usage(
                    "expected an API command with its required arguments",
                )]);
            }
        };
        if root.starts_with('-') || root.is_empty() {
            return Err(vec![usage("expected a Protobuf directory")]);
        }
        return crate::api::run(action, Path::new(root), check);
    }
    if cmd == "doctor" {
        if args != ["doctor"] {
            return Err(vec![usage("expected doctor with no arguments")]);
        }
        return crate::doctor::run().map_err(|e| vec![e]);
    }
    if cmd == "explain" {
        let ["explain", id] = args.as_slice() else {
            return Err(vec![usage("expected explain CODE")]);
        };
        let hint =
            crate::explain::guidance(id).ok_or_else(|| vec![usage("unknown diagnostic code")])?;
        return Ok(json!({"id":id,"hint":hint,"text":format!("{id}  {hint}")}));
    }
    if cmd == "changes" {
        let ["changes", before, after] = args.as_slice() else {
            return Err(vec![usage("expected changes BEFORE AFTER")]);
        };
        if before.starts_with('-') || after.starts_with('-') {
            return Err(vec![usage("expected two input paths")]);
        }
        return crate::changes::compare(&snapshot(before)?, &snapshot(after)?)
            .map_err(|error| vec![error]);
    }
    if cmd == "cache" && positional.next() != Some("status") {
        return Err(vec![usage("expected cache status [FILE]")]);
    }
    let mut file = positional.next();
    if cmd == "postgres"
        && (file.is_none_or(str::is_empty) || args.len() > 3 || args.first() != Some(&"postgres"))
    {
        return Err(vec![usage("expected postgres FILE [--check | --dry-run]")]);
    }
    let mut query = None;
    if cmd == "inspect"
        && let Some(kind @ ("symbol" | "callers" | "dependencies" | "affected" | "effects")) = file
    {
        let name = positional
            .next()
            .ok_or_else(|| vec![usage("expected a function name")])?;
        query = Some((kind, name));
        file = positional.next();
    }
    if positional.next().is_some()
        || !matches!(
            cmd,
            "init"
                | "postgres"
                | "lock"
                | "check"
                | "cache"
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
                    | ("postgres", "--check" | "--dry-run")
                    | ("test", "--native")
                    | ("build" | "run", "--release")
                    | ("docs" | "fmt" | "lock", "--check")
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
    if cmd == "lock" {
        if file.is_some() {
            return Err(vec![usage("run lock in the project directory")]);
        }
        return workspace::relock(args.contains(&"--check")).map_err(single);
    }
    let engine = if args.contains(&"--native") {
        Engine::Differential
    } else {
        Engine::Reference
    };
    let mode = if args.contains(&"--check") {
        Mode::Check
    } else {
        Mode::Write
    };
    if let Some(("affected", name)) = query
        && file.is_none()
        && name.starts_with("packages.")
    {
        return workspace_impact(name);
    }
    if query.is_none()
        && file.is_none()
        && Path::new("byg.toml")
            .try_exists()
            .map_err(|e| vec![Diagnostic::from(e)])?
        && matches!(
            cmd,
            "cache" | "check" | "inspect" | "test" | "lint" | "docs" | "fmt"
        )
    {
        return verify_workspace(cmd, mode, engine);
    }
    let (target, files, context) = selection(file, cmd)?;
    let path = target.as_path();
    let program = Program::load(&files, cmd, mode, &mut Modules::new(&context))?;
    if cmd == "fmt" {
        return Ok(json!({"files":files}));
    }
    let cache = Cache::new(context.lock);
    let cache = if cmd == "cache" || (cmd == "postgres" && args.contains(&"--dry-run")) {
        cache.preview()
    } else {
        cache
    };
    let graph = check::analyze(&program, &cache)?;
    if matches!(cmd, "run" | "interpret")
        && let Some(main) = program.functions.get("main")
        && main.params.len() != inputs.len()
    {
        return Err(vec![Diagnostic::new(
            "BYG0001",
            format!(
                "main expects {} text arguments after --, received {}",
                main.params.len(),
                inputs.len()
            ),
        )]);
    }
    if let Some((kind, name)) = query {
        let mut result = graph.query(&program, kind, name).map_err(single)?;
        result["file"] = json!(program.origins[name]);
        return Ok(result);
    }
    match cmd {
        "postgres" => crate::admission::generate(
            path,
            &graph,
            mode == Mode::Check,
            args.contains(&"--dry-run"),
        ),
        "check" | "inspect" => Ok(json!(graph)),
        "lint" => Ok(json!({"files":files})),
        "test" => tests(&program, &graph, &cache, engine, &files),
        "cache" => Ok(crate::status::report(&cache, &files, &program, &graph)),
        "docs" => workspace::docs(path, &program, &graph, args.contains(&"--check")),
        "interpret" => {
            if program.functions.contains_key("main") {
                Interpreter::for_cli(&program)
                    .main_value(inputs)
                    .map(|v| json!({"value":v}))
            } else {
                Err(Diagnostic::new(
                    "BYG2007",
                    "define function main() to run a program",
                ))
            }
        }
        "ir" => llvm::lower(&program, &graph, "main").map(|text| json!({"text":text})),
        _ => native(
            &program,
            &graph,
            &cache,
            path,
            cmd,
            inputs,
            if args.contains(&"--release") {
                "-O3"
            } else {
                "-O0"
            },
        ),
    }
    .map_err(single)
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Engine {
    Reference,
    Differential,
}

fn tests(
    program: &Program,
    graph: &check::Graph,
    cache: &Cache,
    engine: Engine,
    files: &[PathBuf],
) -> Result<Value> {
    let mut passed = Vec::new();
    let mut passes = cache.passes("test");
    let mut reused = Vec::new();
    for (name, f) in &program.functions {
        if !name.starts_with("test_") {
            continue;
        }
        let key = &graph.behavior[name];
        if !f.has_effects() && passes.probe(key) && engine == Engine::Reference {
            reused.push(name);
            continue;
        }
        if Interpreter::for_test(program).call(name, &[])? != 1 {
            return Err(Diagnostic::new("BYG3003", format!("{name} returned false"))
                .at(f.line, 10)
                .located(program, name));
        }
        passed.push(name);
    }
    if passed.is_empty() && reused.is_empty() {
        return Err(Diagnostic::new(
            "BYG3004",
            "define a test_ function returning Bool",
        ));
    }
    let codegen = if engine == Engine::Differential {
        Some(crate::native::verify_suite(program, graph, &passed, cache)?)
    } else {
        None
    };
    passes.publish();
    crate::status::remember(cache, files, graph);
    let verified = match engine {
        Engine::Reference => "interpreter",
        Engine::Differential => "interpreter+native-debug+native-release",
    };
    let mut result = json!({"passed":passed,"reused":reused,"engine":verified});
    if let Some(codegen) = codegen {
        result["codegen"] = codegen;
    }
    Ok(result)
}
fn native(
    program: &Program,
    graph: &check::Graph,
    cache: &Cache,
    path: &Path,
    cmd: &str,
    inputs: &[String],
    opt: &str,
) -> Result<Value> {
    let dir = tempfile::tempdir()?;
    let exe = dir.path().join("program");
    let codegen = crate::native::build(program, graph, cache, &exe, opt)?;
    if crate::cancelled() {
        return Err(Diagnostic::new("BYG9006", "cancelled"));
    }
    if cmd == "run" {
        return llvm::execute(&exe, &program.functions["main"].result, inputs)
            .map(|v| json!({"value":v,"codegen":codegen}));
    }
    let target = workspace::output(path, "bin")?;
    fs::create_dir_all(&target)?;
    let output = target.join(path.file_stem().expect("checked extension"));
    let tmp = tempfile::NamedTempFile::new_in(&target)?;
    fs::copy(exe, tmp.path())?;
    tmp.persist(&output).map_err(|e| e.error)?;
    Ok(json!({"artifact":output,"optimization":opt,"codegen":codegen}))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Check,
    Write,
}

fn sources(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().is_some_and(|ext| ext == "proto") {
            return Err(crate::api::gate(dir));
        }
        if path.extension().is_some_and(|ext| ext == "byg") {
            if !entry.file_type()?.is_file() {
                return Err(Diagnostic::new(
                    "BYG4007",
                    "expected a regular Byg source file",
                ));
            }
            files.push(path)
        }
    }
    files.sort();
    if files.is_empty() {
        return Err(Diagnostic::new(
            "BYG4008",
            format!("no Byg files in {}", dir.display()),
        ));
    }
    Ok(files)
}

impl Program {
    fn load(
        files: &[PathBuf],
        cmd: &str,
        mode: Mode,
        modules: &mut Modules<'_>,
    ) -> std::result::Result<Self, Vec<Diagnostic>> {
        // Formatting must check each root's actual source even on an import hit.
        let mut program = if matches!(cmd, "fmt" | "lint") {
            Self::directory(files, cmd, mode)?
        } else {
            modules.directory(files, |paths| Self::directory(paths, cmd, mode))?
        };
        if cmd != "fmt" && !program.imports.is_empty() {
            program.resolve_modules(modules, files, |paths| {
                Self::directory(paths, "check", Mode::Check)
            })?;
        }
        if cmd != "fmt"
            && let Some(binding) = program.admission.take()
        {
            binding.expand(&mut program).map_err(|e| vec![e])?;
            program.admission = Some(binding);
        }
        Ok(program)
    }

    fn directory(
        files: &[PathBuf],
        cmd: &str,
        mode: Mode,
    ) -> std::result::Result<Self, Vec<Diagnostic>> {
        let mut program = Program::default();

        for path in files {
            let source = fs::read_to_string(path).map_err(|e| {
                vec![Diagnostic::new(
                    "BYG9001",
                    format!("{} ({e})", path.display()),
                )]
            })?;
            let parsed = parser::parse(&source).map_err(|mut errors| {
                for e in &mut errors {
                    e.file = Some(path.clone());
                }
                errors
            })?;
            if matches!(cmd, "fmt" | "lint") {
                workspace::format(path, &source, cmd == "lint" || mode == Mode::Check)
                    .map_err(|e| vec![e])?;
            }
            let names = parsed.functions.keys().chain(parsed.records.keys());
            for n in names {
                if let Some(first) = program.origins.insert(n.clone(), path.clone()) {
                    return Err(vec![Diagnostic::new(
                        "BYG1004",
                        format!(
                            "duplicate {n} in {} and {}",
                            first.display(),
                            path.display()
                        ),
                    )]);
                }
            }
            if let Some(mut binding) = parsed.admission {
                binding.file = Some(path.clone());
                if program.admission.is_some() {
                    return Err(vec![binding.duplicate()]);
                }
                program.admission = Some(binding);
            }
            program.imports.extend(parsed.imports);
            program.records.extend(parsed.records);
            program.functions.extend(parsed.functions);
        }
        Ok(program)
    }
}
fn workspace_impact(symbol: &str) -> std::result::Result<Value, Vec<Diagnostic>> {
    let (module, name) = symbol.rsplit_once('.').expect("qualified package symbol");
    let context = workspace::verify(Path::new("main.byg")).map_err(|e| vec![e])?;
    let unknown = || {
        vec![Diagnostic::new(
            "BYG2008",
            format!("unknown package function {symbol}"),
        )]
    };
    let owner = context.packages.get(module).ok_or_else(unknown)?;
    let cache = Cache::new(context.lock.clone());
    let mut paths = BTreeMap::new();
    let mut file = None;
    let mut modules = Modules::new(&context);
    let mut checks = check::WorkspaceChecks::new(&cache);
    for (dir, files) in &context.groups {
        let program = Program::load(files, "inspect", Mode::Check, &mut modules)?;
        if dir == owner {
            if !program.functions.contains_key(name) || program.owners.contains_key(name) {
                return Err(unknown());
            }
            file = Some(program.origins[name].clone());
        } else if program.owners.get(name).map(String::as_str) != Some(module) {
            continue;
        }
        let graph = checks.analyze(&program)?;
        let relative = dir.strip_prefix(".").unwrap_or(dir);
        let label = if relative.as_os_str().is_empty() {
            "."
        } else {
            relative
                .to_str()
                .ok_or_else(|| vec![Diagnostic::new("BYG4007", "expected UTF-8 directory names")])?
        };
        for (test, path) in graph.affected(name) {
            if test.starts_with("test_") {
                let qualify = |n: &str| match program.owners.get(n) {
                    Some(owner) => format!("{}::{n}", owner.replace('.', "/")),
                    None => format!("{label}::{n}"),
                };
                paths.insert(
                    qualify(test),
                    path.into_iter().map(qualify).collect::<Vec<_>>(),
                );
            }
        }
    }
    let tests = paths.keys().collect::<Vec<_>>();
    Ok(json!({"query":"affected","name":symbol,"file":file,"answer":{"tests":tests,"paths":paths}}))
}

fn verify_workspace(
    cmd: &str,
    mode: Mode,
    engine: Engine,
) -> std::result::Result<Value, Vec<Diagnostic>> {
    let single = |e| vec![e];
    let context = workspace::verify(Path::new("main.byg")).map_err(single)?;
    let cache = Cache::new(context.lock.clone());
    let cache = if cmd == "cache" {
        cache.preview()
    } else {
        cache
    };
    if context.groups.is_empty() {
        return Err(vec![Diagnostic::new(
            "BYG4008",
            "no Byg files in root, services or packages",
        )]);
    }
    let mut result = BTreeMap::new();
    let mut checked = Vec::new();
    let mut reused = Vec::new();
    let mut modules = Modules::new(&context);
    let mut checks = check::WorkspaceChecks::new(&cache);
    for (dir, files) in &context.groups {
        let program = Program::load(files, cmd, mode, &mut modules)?;
        if cmd == "fmt" {
            result.insert(dir, json!({"files":files}));
            continue;
        }
        let graph = checks.analyze(&program)?;
        for n in &graph.checked {
            checked.push(format!("{}::{n}", dir.display()))
        }
        for n in &graph.reused {
            reused.push(format!("{}::{n}", dir.display()))
        }
        if cmd == "docs" {
            let artifact =
                workspace::docs(&dir.join("main.byg"), &program, &graph, mode == Mode::Check)
                    .map_err(single)?;
            result.insert(dir, artifact);
        } else if cmd == "cache" {
            result.insert(dir, crate::status::report(&cache, files, &program, &graph));
        } else if cmd == "test" {
            if program.functions.keys().any(|n| n.starts_with("test_")) {
                result.insert(
                    dir,
                    tests(&program, &graph, &cache, engine, files).map_err(single)?,
                );
            }
        } else {
            result.insert(dir, json!({"graph":graph,"files":program.origins}));
        }
    }
    if result.is_empty() {
        return Err(vec![Diagnostic::new(
            "BYG3004",
            "no test_ functions found in the workspace",
        )]);
    }
    if cmd == "cache" {
        let text = result
            .iter()
            .map(|(dir, report)| {
                format!(
                    "{}\n{}",
                    dir.display(),
                    report["text"].as_str().unwrap_or_default()
                )
            })
            .collect::<Vec<_>>()
            .join("\n\n");
        return Ok(json!({"text":text,"groups":result,"checked":checked,"reused":reused}));
    }
    Ok(json!({"groups":result,"checked":checked,"reused":reused}))
}

fn selection(
    file: Option<&str>,
    cmd: &str,
) -> std::result::Result<(PathBuf, Vec<PathBuf>, workspace::Verified), Vec<Diagnostic>> {
    let single = |e| vec![e];
    let selected = Path::new(file.unwrap_or("main.byg"));
    let directory = selected.is_dir();
    let target = if directory {
        selected.join("main.byg")
    } else {
        selected.to_owned()
    };
    let path = target.as_path();
    if path.extension().is_none_or(|s| s != "byg") {
        return Err(vec![usage("expected a directory or .byg file")]);
    }
    let context = workspace::verify(path).map_err(single)?;
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let files = if directory || (!context.lock.is_empty() && cmd != "fmt") {
        if !directory && file.is_some() && !path.is_file() {
            return Err(vec![Diagnostic::new(
                "BYG9001",
                format!("missing input {}", path.display()),
            )]);
        }
        sources(dir).map_err(single)?
    } else {
        vec![path.to_owned()]
    };

    Ok((target, files, context))
}

pub(crate) fn admission_program(
    path: &str,
) -> std::result::Result<(Program, Cache), Vec<Diagnostic>> {
    let (_, files, context) = selection(Some(path), "check")?;
    let program = Program::load(&files, "check", Mode::Check, &mut Modules::new(&context))?;
    Ok((program, Cache::new(context.lock)))
}

fn snapshot(path: &str) -> std::result::Result<crate::changes::Snapshot, Vec<Diagnostic>> {
    let (_, files, context) = selection(Some(path), "changes")?;
    let program = Program::load(&files, "changes", Mode::Check, &mut Modules::new(&context))?;
    let cache = Cache::new(context.lock);
    let graph = check::analyze(&program, &cache)?;
    Ok(crate::changes::Snapshot {
        program,
        graph,
        inputs: cache.digest(&"workspace"),
    })
}
