//! Compile the Byg emitter once in an isolated workspace. Feed it actual
//! Byg modules, then check the resulting executables against separate oracles.
use super::invoke;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[test]
fn native_bootstrap_handoff() {
    // Build the Byg compiler once, then use its executable without the Rust driver.
    let dir = tempfile::tempdir().expect("compiler workspace");
    let d = dir.path();
    let compiler = Path::new(env!("CARGO_MANIFEST_DIR")).join("../compiler");
    for name in ["byg.toml", "byg.lock"] {
        fs::copy(compiler.join(name), d.join(name)).expect("workspace input");
    }
    for folder in ["packages/frontend", "packages/backend", "services/emit"] {
        fs::create_dir_all(d.join(folder)).expect("compiler folder");
        for entry in fs::read_dir(compiler.join(folder)).expect("compiler sources") {
            let path = entry.expect("entry").path();
            if path.extension().is_some_and(|ext| ext == "byg") {
                fs::copy(
                    &path,
                    d.join(folder).join(path.file_name().expect("file name")),
                )
                .expect("compiler module");
            }
        }
    }
    let built = invoke(d, &["build", "services/emit", "--release"], 0);
    let seed = d.join(built["result"]["artifact"].as_str().expect("path"));
    let emitter = rebuild_emitter(d, &compiler, &seed);

    let harness = Harness {
        workspace: d,
        seed: &seed,
        emitter: &emitter,
    };
    generated_reads(&harness);
    generated_admission(&harness);
    arithmetic_cases(&harness);
    for binary in [&seed, &emitter] {
        rejected_inputs(binary);
        compiler_limits(binary);
    }
    control_flow(&harness);
    utf8_transitions(&harness);
    compiler_precedence(&harness);
    text_modules(&harness);
    arrays(&harness);
    lists(&harness);
    contracts(&harness);
    attempts(&harness);
    exclusive_access(&harness);
    ownership(&harness);
    records(&harness);
    variants(&harness);
    process_arguments(&harness);
    clock_effects(&harness);
    input_effects(&harness);
    backend_fixed_point(&harness);
}

// The complete compiler exceeds the reference interpreter's step budget.
// Check the fixed point, then exercise the rebuilt compiler independently.
fn rebuild_emitter(workspace: &Path, compiler: &Path, seed: &Path) -> PathBuf {
    let dir = workspace.join("rebuild");
    let result = Command::new("sh")
        .arg(compiler.join("rebuild.sh"))
        .arg(seed)
        .arg(&dir)
        .output()
        .expect("run rebuild");
    assert!(
        result.status.success(),
        "rebuild exited with {}: {}{}",
        result.status,
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr),
    );
    dir.join("emitter")
}

struct Harness<'a> {
    workspace: &'a Path,
    seed: &'a Path,
    emitter: &'a Path,
}
impl Harness<'_> {
    fn verify(&self, source: &str, driver: &str, exit: i32, expected: &str) {
        self.verify_with(source, driver, |exe, opt| {
            let result = Command::new(exe).output().expect("generated executable");
            assert_eq!(result.status.code(), Some(exit), "{opt} {source}");
            assert_eq!(result.stdout, expected.as_bytes(), "{opt} {source}");
        });
    }

    fn verify_with(&self, source: &str, driver: &str, verify: impl Fn(&Path, &str)) {
        let d = self.workspace;
        let ir = d.join("answer.ll");
        let exe = d.join("answer");
        let emitted = Command::new(self.emitter)
            .arg(source)
            .output()
            .expect("emit IR");
        assert!(emitted.status.success(), "{source}\n{:?}", emitted.status);
        let original = Command::new(self.seed)
            .arg(source)
            .output()
            .expect("emit IR with seed-built compiler");
        assert!(original.status.success(), "{}", original.status);
        assert!(
            emitted.stdout == original.stdout,
            "rebuild mismatch for {source}"
        );
        let interpreted = invoke(d, &["interpret", "services/emit", "--", source], 0);
        let reference = interpreted["result"]["value"].as_str().expect("IR");
        assert_eq!(emitted.stdout, format!("{reference}\n").as_bytes());
        let mut bytes = emitted.stdout;
        bytes.extend_from_slice(driver.as_bytes());
        fs::write(&ir, bytes).expect("write module");
        for opt in ["-O0", "-O3"] {
            let output = Command::new("clang")
                .args(["-Wno-override-module", opt])
                .arg(&ir)
                .arg("-o")
                .arg(&exe)
                .output()
                .expect("link emitted IR");
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            verify(&exe, opt);
        }
    }
}

// Compile the binding generator with the rebuilt emitter, run it, then compile
// the generated records and entry point together with a real business function.
fn generated_reads(harness: &Harness<'_>) {
    harness.verify(concat!(include_str!("../../../standard/resources/resources.byg"),"\n",
        include_str!("../../../standard/resources/resources.test.byg"),
        "\nfunction main() returns Bool\n    return test_resource_id() and test_invalid_resource_id() and test_resource_path() and test_invalid_resource_path() and test_uuid4() and test_invalid_uuid4()"),
        "",0,"1\n");
    let generator = concat!(
        include_str!("../../../compiler/packages/bindings/get.byg"),
        r#"
function main(method as Text) returns Text
    let fields = get_field("name", "Text")
    let records = get_records("GetTicketRequest", "Ticket", fields)
    let frames = get_frame("name", "Text")
    if method == "List"
        let list = list_entry("ticket", "root", "InvalidInput", frames, "1024", "")
        return join([records, "\n", list])
    if method == "Array"
        let fixed = list_entry("ticket", "root", "InvalidInput", frames, "3", handler_name("list", "Tickets"))
        return join([records, "\n", fixed])
    let entry = get_entry("GetTicketRequest", get_handler_name("Ticket"), "NotFound", frames)
    return join([records, "\n", entry])
"#
    );
    let adapter = std::cell::OnceCell::new();
    let list_adapter = std::cell::OnceCell::new();
    let array_adapter = std::cell::OnceCell::new();
    harness.verify_with(generator, "", |exe, opt| {
        for (method, slot) in [
            ("Get", &adapter),
            ("List", &list_adapter),
            ("Array", &array_adapter),
        ] {
            let run = Command::new(exe)
                .arg(method)
                .output()
                .expect("run generator");
            assert!(run.status.success(), "{opt} {method}");
            let source = String::from_utf8(run.stdout).expect("Byg source");
            assert_eq!(slot.get_or_init(|| source.clone()), &source);
        }
    });
    let program = format!(
        "{}\n{}\n{}",
        include_str!("../../../standard/numbers/numbers.byg"),
        super::api::HANDLER,
        adapter.get().expect("generated source")
    );
    harness.verify_with(&program, "", |exe, opt| {
        for (name, exit, expected) in [
            ("tickets/seat-4", 0, "14:tickets/seat-4\n"),
            ("tickets/seat-5", 66, ""),
        ] {
            let run = Command::new(exe).arg(name).output().expect("run handler");
            assert_eq!(run.status.code(), Some(exit), "{opt} {name}");
            assert_eq!(run.stdout, expected.as_bytes(), "{opt} {name}");
        }
    });
    for (provider, source) in [
        (super::api::LIST, list_adapter),
        (super::api::COLLECTION, array_adapter),
    ] {
        let collection = format!(
            "{}\n{}\n{}",
            include_str!("../../../standard/numbers/numbers.byg"),
            provider,
            source.get().expect("generated List source")
        );
        harness.verify_with(&collection, "", |exe, opt| {
            for (size, exit, expected) in [
                (
                    "2",
                    0,
                    "14:tickets/seat-414:tickets/seat-514:tickets/seat-6\n",
                ),
                ("-1", 65, ""),
            ] {
                let run = Command::new(exe)
                    .arg(size)
                    .output()
                    .expect("run List provider");
                assert_eq!(run.status.code(), Some(exit), "{opt} {size}");
                assert_eq!(run.stdout, expected.as_bytes(), "{opt} {size}");
            }
        });
    }
}

fn arithmetic_cases(harness: &Harness<'_>) {
    use super::adjustments;
    harness.verify(adjustments::COUNTERS, "", 0, "42\n");
    harness.verify(adjustments::BOUNDS, "", 43, "");
    for source in adjustments::OVERFLOW {
        harness.verify(source, "", 42, "");
    }
    for (declarations, expression, expected) in [
        ("", "40 + 6 / 3", Some(42)),
        ("", "(4 + 3) * (10 - 4)", Some(42)),
        (
            "    let group = 2 * (3 + 4)\n    let pair = group * 2\n",
            "group + pair",
            Some(42),
        ),
        ("    let unused = 1 / 0\n", "42", None),
        ("", "20 - 3 - 4 * 3 + -9 / 2", Some(1)),
        ("", "-9223372036854775808 # minimum", Some(i64::MIN)),
        ("", "9223372036854775807 + 1", None),
        ("", "-9223372036854775808 / -1", None),
        ("", "42 / 0", None),
    ] {
        let source =
            format!("function main() returns Integer\n{declarations}    return {expression}\n");

        match expected {
            Some(value) => harness.verify(&source, "", 0, &format!("{value}\n")),
            None => harness.verify(&source, "", 42, ""),
        }
    }
}

fn rejected_inputs(emitter: &Path) {
    for source in super::adjustments::INVALID {
        reject_module(emitter, source);
    }
    for source in super::lists::INVALID {
        reject_module(emitter, source);
    }
    for source in super::INVALID_INPUT_EFFECTS {
        reject_module(emitter, source);
    }
    for (statement, _) in super::BAD_WRITES {
        reject_module(emitter, &super::invalid_write(statement));
    }
    for (source, _) in super::INVALID_ARRAYS {
        reject_module(emitter, source);
    }
    for declarations in [
        "let x = 1\n    set x = 2",
        "variable x = 1\n    set x = false",
        "set missing = 1",
        "while 1\n        return 2",
        "while true\n    else\n        return 2",
        "for n in [1, true]\n        return 2",
        "for n in []\n        return 2",
        "for n in [1, 2]\n        set n = 1",
        "for n in [1, 2]\n        let local = n\n    let later = local",
        "let a = [1]\n    set a[0] = 2",
        "variable a = [1]\n    set a[true] = 2",
        "variable a = [1]\n    set a[0] = true",
        "variable a = [1]\n    set a[] = 2",
        "variable a = 1\n    set a[0] = 2",
        "let x = 1\n    ensure true",
        "ensure result",
        "ensure missing == 0",
        "fails InvalidInput, InvalidInput",
        "fails Unknown",
        "fails InvalidInput\n    require false otherwise NotFound",
        "require false otherwise InvalidInput",
        "require true otherwise",
        "let x = x",
        "let true = 1",
        "let x = 1\n    let x = 2",
        "let 4x = 0",
        "let x = missing",
    ] {
        let source = format!("function main() returns Integer\n    {declarations}\n    return 42");
        reject_module(emitter, &source);
    }
    for invalid in [
        "(1",
        "1)",
        "1()",
        "()",
        "1 (2)",
        "(1 + )",
        "",
        "1 +",
        "2 3",
        "true",
        "3 == 3",
        r#"byte_count("\u0000")"#,
        r#"byte_count("\uD800")"#,
        r#"byte_count("\uDC00")"#,
        r#"byte_count("\uD800\u0061")"#,
        r#"byte_count("\u00XX")"#,
        r#"byte_count("\q")"#,
        "byte_count(true)",
        "count(1)",
        "count(repeat(true, 0))",
        "count(repeat(true, 1025))",
        "count(repeat([1], 3))",
        "count(repeat(true, 1 + 1))",
        "count(repeat(true, count([1])))",
        "count([])",
        "count([1,])",
        "count([1, false])",
        "count([[1]])",
        "[1][true]",
        "[1][0, 0]",
        "[1][]",
        "[1)[0]",
        "(1][0]",
        "1[0]",
        "byte_count(join([1]))",
        "byte_count(join([\"x\"], [\"y\"]))",
        "byte_count(join(\"x\"))",
        "byte_count(join([\"a\", false]))",
        "byte_at(false, 0)",
        "slice(42, 0, 0)",
        "9223372036854775808",
        "1 # comment\n    return 2",
    ] {
        let source = format!("function main() returns Integer\n    return {invalid}");
        reject_module(emitter, &source);
    }

    for source in [
        "function main() returns Array<Integer, 1>\n    return [1]",
        "function main() returns Bool\n    return [1] == [1]",
        "function main() returns Integer\n    return f([1])\nfunction f(x as Array<Integer, 2>) returns Integer\n    return 0",
        "function main() returns Integer\n    return f([1])\nfunction f(x as Array<Bool, 1>) returns Integer\n    return 0",
        "function main() returns Integer\n    fail InvalidInput",
        "function main() returns Integer\n    fails NotFound\n    return read_stock()\nfunction read_stock() returns Integer\n    fails NotFound, NotAvailable\n    return 3",
        "function main() returns Bool\n    return 0",
        "function main() returns Integer\n    if 1\n        return 2\n    return 3",
        "function main() returns Integer\n    if true\n        return 1",
        "function main() returns Integer\n    if true\n        let local = 1\n    return local",
        "function main() returns Integer\n    else\n        return 42",
        "function main() returns Integer\n    return 1\n    return 2",
        "function main() returns Integer\n    return foo()\nfunction foo() returns Integer\n    return main()",
        "function main() returns Bool\n    return false and main()",
        "function main() returns Bool\n    return true or 1",
        "function main() returns Bool\n    return true < false",
        "function main() returns Bool\n    return true == 0",
        "function main() returns Bool\n    return false and missing()",
        "function main() returns Integer\n    return f(true)\nfunction f(x as Integer) returns Integer\n    return x",
        "function main() returns Integer\n    return f(4,)\nfunction f(x as Integer) returns Integer\n    return x",
        "function main() returns Integer\n    return f(1,2)\nfunction f(x as Integer) returns Integer\n    return x",
        "function main() returns Integer\n    return f()\nfunction f(x as Integer) returns Integer\n    return x",
        "function main() returns Integer\n    return 0\nfunction f(a as Integer,a as Integer) returns Integer\n    return 0",
        "function main() returns Integer\n    return 0\nfunction main() returns Integer\n    return 1",
    ] {
        reject_module(emitter, source);
    }
}

fn compiler_limits(emitter: &Path) {
    use std::fmt::Write as _;

    // Exercise both the table and dependency-depth boundaries. Callers
    // precede their callees so each pass can resolve only one more level.
    // The highest slot must work as a target and a caller. The path
    // main -> f255 -> f2 .. f63 contains exactly 64 functions.
    let mut source = String::from("function main() returns Integer\n    return f255()\n");
    for i in 1..63 {
        writeln!(
            source,
            "function f{i}() returns Integer\n    return f{}()",
            i + 1
        )
        .expect("write call");
    }
    for i in 63..255 {
        writeln!(source, "function f{i}() returns Integer\n    return 42").expect("write leaf");
    }
    source.push_str("function f255() returns Integer\n    return f2()\n");
    let accepted = Command::new(emitter)
        .arg(&source)
        .output()
        .expect("emit at limits");
    assert!(accepted.status.success(), "{}", accepted.status);
    let ir = String::from_utf8(accepted.stdout).expect("LLVM IR");
    assert!(ir.contains("call i64 @byg.f255()"));
    assert!(ir.contains("define i64 @byg.f255()"));
    // Send a complete 256-function unit beyond Linux's common per-argument
    // limit. A trailing declaration must still be parsed and rejected.
    let mut large = format!("{source}# {}\n", "ø".repeat(70_000));
    let stream = |bytes: &[u8]| {
        Command::new(emitter)
            .arg("-")
            .stdin(super::input_file(bytes))
            .output()
            .expect("emit from stdin")
    };
    let streamed = stream(large.as_bytes());
    assert!(streamed.status.success(), "{}", streamed.status);
    assert!(streamed.stdout == ir.as_bytes(), "streamed IR differs");
    large.push_str("function f256() returns Integer\n    return 1");
    let overflow = stream(large.as_bytes());
    assert_eq!(overflow.status.code(), Some(65));
    assert!(overflow.stdout.is_empty());
    let invalid = stream(b"#\xff");
    assert_eq!(invalid.status.code(), Some(47));
    assert!(invalid.stdout.is_empty());
    reject_module(emitter, &source.replacen("return 42", "return f64()", 1));
    reject_module(emitter, &source.replacen("return 42", "return f1()", 1));
    reject_module(emitter, &source.replace("return f255()", "return f256()"));
    source.push_str("function f256() returns Integer\n    return 1");
    reject_module(emitter, &source);
}

fn control_flow(harness: &Harness<'_>) {
    harness.verify(include_str!("../../../examples/tickets.byg"), "", 0, "42\n");
    harness.verify(include_str!("../../../examples/loops.byg"), "", 0, "42\n");
    harness.verify(
        r#"function main() returns Integer
    variable total = 0
    variable active = true
    while active and total < 100
        for flag in [true, false, true]
            if flag
                for item in [10, -1, 12]
                    variable partial = item
                    set total = total + partial
        set active = false
    return total
"#,
        "",
        0,
        "42\n",
    );
    harness.verify(
        "function main() returns Integer\n    require false\n    return 0",
        "",
        41,
        "",
    );
    harness.verify(
        "function main() returns Bool\n    return true and (1 / 0 == 1)",
        "",
        42,
        "",
    );
    harness.verify(
        r#"function main() returns Integer
    let free = false and 1 / 0 == 0
    return score(3, free or (true and skip()))
function skip() returns Bool
    return true or 1 / 0 == 0
function score(quantity as Integer, eligible as Bool) returns Integer
    if eligible
        let factor = 14
        return quantity * factor
    else
        return 0
"#,
        "",
        0,
        "42\n",
    );
}

// Link the runtime unchanged. Walk all 2,048 state/byte pairs in the target,
// including illegal UTF-8 lead bytes and overlong/surrogate boundaries.
fn utf8_transitions(harness: &Harness<'_>) {
    let mut expected = String::new();
    for state in 0..8 {
        for byte in 0..=255 {
            let next = match (state, byte) {
                (0, 0..=127) => 0,
                (0, 194..=223) => 1,
                (0, 224) => 4,
                (0, 237) => 5,
                (0, 225..=236 | 238..=239) => 2,
                (0, 240) => 6,
                (0, 244) => 7,
                (0, 241..=243) => 3,
                (1..=3, 128..=191) => state - 1,
                (4, 160..=191) | (5, 128..=159) => 1,
                (6, 144..=191) | (7, 128..=143) => 2,
                _ => -1,
            };
            expected.push(char::from(
                u8::try_from(next + 65).expect("ASCII transition"),
            ));
        }
    }
    let driver = table_driver("call i64 @byg.utf8_step(i64 %state, i64 %byte)", 2048);
    harness.verify(
        include_str!("../../../runtime/utf8.byg"),
        &driver,
        0,
        &expected,
    );
}

fn compiler_precedence(harness: &Harness<'_>) {
    let expected: String = (0..=u8::MAX)
        .map(|byte| match byte {
            b'*' | b'/' => 'F',
            b'+' | b'-' => 'E',
            b'<' | b'>' => 'D',
            _ => 'A',
        })
        .collect();
    let driver = table_driver("call i64 @byg.single_operator(i64 %byte)", 256);
    harness.verify(
        include_str!("../../../compiler/packages/frontend/precedence.byg"),
        &driver,
        0,
        &expected,
    );
}

fn text_modules(harness: &Harness<'_>) {
    harness.verify(
        include_str!("../../../examples/hello.byg"),
        "",
        0,
        "Hej, verden!\n",
    );
    harness.verify(concat!(include_str!("../../../standard/text/text.byg"),"\n",
        include_str!("../../../standard/text/text.test.byg"),
        "\nfunction main() returns Bool\n    return test_spaces() and test_prefixes() and test_suffixes() and test_lines() and test_split()"),
        "",0,"1\n");
    harness.verify(concat!(include_str!("../../../compiler/packages/frontend/characters.byg"),
        "\nfunction main() returns Bool\n    return test_spelling() and word_character(90) and word_character(0) == false"),
        "",0,"1\n");
    harness.verify(
        r#"function main() returns Text
    let encoded = "\u00d8\u20ac\ud83d\udc99"
    require encoded == "Ø€💙"
    require byte_count(encoded) == 9
    require byte_at(encoded, 8) == 153
    require slice(encoded, 2, 5) != ""
    return "a\"b\\c\/d\t#%lld"
"#,
        "",
        0,
        "a\"b\\c/d\t#%lld\n",
    );
    for statement in [
        r#"byte_at("ø", 2)"#,
        r#"byte_count(slice("ø", 0, 1))"#,
        r#"byte_count(slice("a", -1, 0))"#,
    ] {
        let program = format!("function main() returns Integer\n    return {statement}");
        harness.verify(&program, "", 43, "");
    }
}

fn input_effects(harness: &Harness<'_>) {
    let program = include_str!("../../../examples/input.byg");
    harness.verify_with(program, "", |exe, opt| {
        for (bytes, exit, expected) in [
            (&b""[..], 0, "0\n"),
            ("æøå\n".as_bytes(), 0, "7\n"),
            (&vec![b'x'; 1 << 20], 0, "1048576\n"),
            (&vec![b'x'; (1 << 20) + 1], 47, ""),
            (b"a\0b", 47, ""),
            (b"\xf0\x90", 47, ""),
        ] {
            let result = Command::new(exe)
                .stdin(super::input_file(bytes))
                .output()
                .expect("run with input");
            assert_eq!(result.status.code(), Some(exit), "{opt}");
            assert_eq!(result.stdout, expected.as_bytes(), "{opt}");
        }
    });
    harness.verify_with(
        "function main(prefix as Text) returns Text\n    needs clock, input\n    let now = unix_seconds()\n    require now >= 0\n    return join([prefix, read_input()])",
        "",
        |exe, opt| {
            let result = Command::new(exe)
                .arg("byg ")
                .stdin(super::input_file("blå".as_bytes()))
                .output()
                .expect("argument and input");
            assert!(result.status.success(), "{opt}");
            assert_eq!(result.stdout, "byg blå\n".as_bytes(), "{opt}");
        },
    );
}

fn clock_effects(harness: &Harness<'_>) {
    harness.verify_with(
        include_str!("../../../examples/clock.byg"),
        "",
        |exe, opt| {
            let now = || {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .expect("system clock")
                    .as_secs()
            };
            let start = now();
            let result = Command::new(exe).output().expect("clock");
            let end = now();
            assert!(result.status.success());
            let seconds = std::str::from_utf8(&result.stdout)
                .expect("ASCII")
                .trim()
                .parse::<u64>()
                .expect("timestamp");
            assert!((start..=end).contains(&seconds), "{opt} {seconds}");
        },
    );
    let helper = "function current() returns Integer\n    needs clock\n    fails Conflict\n    return unix_seconds()";
    for body in [
        "return unix_seconds()",
        "fails Conflict\n    return current()",
        "needs network\n    return 0",
        "needs clock\n    needs clock\n    return 0",
        "needs clock\n    require unix_seconds() > 0\n    return 0",
        "needs clock\n    ensure result < unix_seconds()\n    return 0",
        "needs clock\n    fails Conflict\n    require current() > 0\n    return 0",
        "needs clock\n    return unix_seconds(1)",
        "match attempt current()\n        Success(t)\n            return t\n        Conflict\n            return 0",
    ] {
        let source = format!("{helper}\nfunction main() returns Integer\n    {body}");
        reject_module(harness.emitter, &source);
    }
}

fn process_arguments(harness: &Harness<'_>) {
    harness.verify_with(
        include_str!("../../../examples/arguments.byg"),
        "",
        |exe, opt| {
            for (args, exit, expected) in [
                (&["Ø💙", "Aarhus"][..], 0, "Ø💙\n"),
                (&["--json", "Aarhus"], 0, "--json\n"),
                (&["Byg", "Copenhagen"], 0, "Copenhagen\n"),
                (&["", "Aarhus"], 65, ""),
                (&["Byg"], 2, ""),
                (&["Byg", "Aarhus", "extra"], 2, ""),
            ] {
                let result = Command::new(exe).args(args).output().expect("arguments");
                assert_eq!(result.status.code(), Some(exit), "{opt} {args:?}");
                assert_eq!(result.stdout, expected.as_bytes(), "{opt} {args:?}");
            }
            #[cfg(unix)]
            {
                use std::os::unix::ffi::OsStrExt;
                for bad in [
                    &b"\xc0\x80"[..],
                    b"\xed\xa0\x80",
                    b"\xf4\x90\x80\x80",
                    b"\xe2\x82",
                    b"\x80",
                ] {
                    let result = Command::new(exe)
                        .arg("Byg")
                        .arg(std::ffi::OsStr::from_bytes(bad))
                        .output()
                        .expect("invalid UTF-8");
                    assert_eq!(result.status.code(), Some(2), "{opt} {bad:?}");
                    assert!(result.stdout.is_empty());
                }
            }
        },
    );
    reject_module(
        harness.emitter,
        "function main(x as Integer) returns Integer\n    return x",
    );
    reject_module(
        harness.emitter,
        "function main(change x as Text) returns Text\n    return x",
    );
}

fn variants(harness: &Harness<'_>) {
    harness.verify(
        include_str!("../../../examples/decision.byg"),
        "",
        0,
        "Last ticket reserved\n",
    );
    let declaration = "variant Result\n    Value as Text\n    Absent";
    let arms = "        Value(text)\n            return text\n        Absent\n            return \"missing\"";
    let program = |value: &str, body: &str| {
        format!("{declaration}\nfunction main() returns Text\n    match {value}\n{body}")
    };
    harness.verify(&program("Result.Absent", arms), "", 0, "missing\n");
    harness.verify(&program("Result.Value(\"Byg\")", arms), "", 0, "Byg\n");
    for value in [
        "Result.Unknown",
        "Result.Absent(0)",
        "Result.Value",
        "Result.Value(42)",
        "Result.Value(\"a\", \"b\")",
        "Result(Value = \"text\")",
        "Result.Absent.Value",
        "true",
    ] {
        reject_module(harness.emitter, &program(value, arms));
    }
    for body in [
        arms.replace("Value(text)", "Value"),
        arms.replace("Absent", "Absent(x)"),
        arms.replace("Absent", "Other"),
        format!("{arms}\n        Absent\n            return \"again\""),
        "        Absent\n            return \"missing\"".to_owned(),
    ] {
        reject_module(harness.emitter, &program("Result.Absent", &body));
    }
}

fn records(harness: &Harness<'_>) {
    harness.verify(
        concat!(
            include_str!("../../../examples/inventory/inventory.byg"),
            "\n",
            include_str!("../../../examples/inventory/inventory.test.byg"),
            "\n",
            include_str!("../../../examples/inventory/main.byg")
        ),
        "",
        0,
        "42\n",
    );
    harness.verify(
        r#"function read_price(product as Product) returns Integer
    return product.prices.values[1]
record Product
    title as Text
    prices as Prices
function main() returns Integer
    let prices = Prices(values = [21, 42])
    return read_price(Product(title = "Ticket", prices = prices))
record Prices
    values as Array<Integer, 2>
"#,
        "",
        0,
        "42\n",
    );
    let lexer = include_str!("../../../compiler/packages/frontend/lexer.byg")
        .strip_prefix("module compiler.lexer\n")
        .expect("lexer module name");
    let characters = include_str!("../../../compiler/packages/frontend/characters.byg");
    let program = format!(
        "{characters}\n{lexer}\nfunction main() returns Bool\n    fails InvalidInput\n    return test_spelling() and test_spans() and test_tokens() and test_unfinished_comparison()"
    );
    harness.verify(&program, "", 0, "1\n");

    let record = "record Ticket\n    price as Integer\n    held as Bool";
    for invalid in [
        "Ticket(price = 42).price",
        "Ticket(held = false, price = 42).price",
        "Ticket(price = 42, price = 1).price",
        "Ticket(price = false, held = false).price",
        "Ticket(price = 42, held = false).unknown",
        "Ticket(price = 42, held = false, extra = 1).price",
        "Unknown(price = 42).price",
        "42.price",
        "count([Ticket(price = 42, held = false), 42])",
    ] {
        let source = format!("{record}\nfunction main() returns Integer\n    return {invalid}");
        reject_module(harness.emitter, &source);
    }
    for declaration in [
        "record Text\n    value as Integer",
        "record Ticket",
        "record Ticket\n    price as Integer\n    price as Integer",
        "record A\n    b as B\nrecord B\n    a as A",
        "record A\n    b as Unknown",
        "record A\n    a as Array<Text, 1024>\n    b as Bool",
        "function bad(x as Unknown) returns Integer\n    return 0",
    ] {
        let source = format!("{declaration}\nfunction main() returns Integer\n    return 0");
        reject_module(harness.emitter, &source);
    }
}

fn reject_module(emitter: &Path, source: &str) {
    let rejected = Command::new(emitter)
        .arg(source)
        .output()
        .expect("reject invalid module");
    assert_eq!(rejected.status.code(), Some(65), "{source}");
    assert!(rejected.stdout.is_empty());
}

fn ownership(harness: &Harness<'_>) {
    harness.verify(
        include_str!("../../../examples/ownership.byg"),
        "",
        0,
        "42\n",
    );
    let consume = "function consume(take value as Integer) returns Integer\n    return value";
    let main = |body: &str| format!("{consume}\nfunction main() returns Integer\n    {body}");
    for body in [
        "variable x = 1\n    let y = consume(take x)\n    return x",
        "variable x = 1\n    return consume(take x) + x",
        "variable x = 1\n    return x + consume(take x)",
        "variable x = 1\n    return consume(x)",
        "variable x = 1\n    if false\n        let y = consume(take x)\n    return x",
        "variable x = 1\n    if true\n        let y = 0\n    else\n        let z = consume(take x)\n    return x",
        "variable x = 1\n    for n in [1, 2]\n        let y = consume(take x)\n    return 0",
        "variable x = 1\n    while consume(take x) > 0\n        return 2\n    return 0",
        "for n in [1, 2]\n        return consume(take n)\n    return 0",
        "variable x = 1\n    require consume(take x) == 1\n    return 0",
        "return 0\nfunction bad(x as Integer) returns Integer\n    return consume(take x)",
        "return 0\nfunction bad(take x as Integer) returns Integer\n    ensure x > 0\n    return consume(take x)",
    ] {
        reject_module(harness.emitter, &main(body));
    }
    harness.verify(
        &main("variable x = 40\n    for n in [1, 2]\n        let y = consume(take x)\n        set x = y + 1\n    if x < 42\n        return consume(take x)\n    return x"),
        "",
        0,
        "42\n",
    );
    harness.verify(
        &main("variable x = 1\n    let y = consume(take x)\n    if true\n        set x = 42\n    else\n        set x = 0\n    return consume(take x)"),
        "",
        0,
        "42\n",
    );
}

fn exclusive_access(harness: &Harness<'_>) {
    harness.verify(
        r#"function update(change prices as Array<Integer, 2>) returns Integer
    set prices[1] = prices[0] + prices[1]
    return prices[1]
function relay(change data as Array<Integer, 2>) returns Integer
    return update(change data)
function main() returns Integer
    variable values = [20, 22]
    let price = relay(change values)
    require price == values[1]
    return values[1]
"#,
        "",
        0,
        "42\n",
    );
    for body in [
        "let x = 1\n    return add(change x, 1)",
        "variable x = 1\n    return add(x, 1)",
        "variable x = 1\n    return add(change x, x)",
        "variable x = 1\n    return x + add(change x, 2)",
        "variable x = 1\n    require add(change x, 1) > 0\n    return x",
        "variable x = 1\n    return add(change x, add(change x, 1))",
        "variable x = 1\n    return add(change x + 1, 1)",
    ] {
        let source = format!(
            "function add(change x as Integer, by as Integer) returns Integer\n    set x = x + by\n    return x\nfunction main() returns Integer\n    {body}"
        );
        reject_module(harness.emitter, &source);
    }
    harness.verify(
        concat!(
            include_str!("../../../standard/numbers/numbers.byg"),
            "\n",
            include_str!("../../../compiler/services/emit/literals.byg"),
            r#"
function main() returns Text
    fails InvalidInput
    variable globals = ""
    let operand = text_literal("\"Ø\\ud83d\\udc99\"", 42, change globals)
    require byte_count(operand) > 0
    return globals
"#
        ),
        "",
        0,
        "@literal42 = private unnamed_addr constant [7 x i8] c\"\\C3\\98\\F0\\9F\\92\\99\\00\"\n\n",
    );
}

fn attempts(harness: &Harness<'_>) {
    harness.verify(
        include_str!("../../../examples/availability.byg"),
        "",
        0,
        "Sold out\n",
    );
    harness.verify(
        concat!(
            include_str!("../../../standard/numbers/numbers.byg"),
            "\n",
            include_str!("../../../standard/numbers/numbers.test.byg"),
            "\nfunction main() returns Bool\n    fails InvalidInput\n    return test_limits() and test_invalid_numbers() and test_clamping() and test_decimal()"
        ),
        "",
        0,
        "1\n",
    );
    let lookup = "function lookup(value as Integer) returns Integer\n    fails NotFound\n    require value > 0 otherwise NotFound\n    return value";
    let success = "        Success(found)\n            return found";
    let missing = "        NotFound\n            return 0";
    let program = |call: &str, arms: &str| {
        format!("{lookup}\nfunction main() returns Integer\n    match attempt {call}\n{arms}")
    };
    harness.verify(
        &program("lookup(42)", &format!("{missing}\n{success}")),
        "",
        0,
        "42\n",
    );
    harness.verify(
        &program(
            "lookup(42)",
            &format!("        Success(first)\n            match attempt lookup(first)\n                Success(second)\n                    return second\n                NotFound\n                    return -1\n{missing}"),
        ),
        "",
        0,
        "42\n",
    );
    let arms = format!("{success}\n{missing}");
    for invalid in [
        program("lookup(0)", success),
        program("lookup(0)", missing),
        program("lookup(0)", &format!("{arms}\n{missing}")),
        program("lookup(0)", &arms.replace("NotFound", "NotAvailable")),
        program("lookup(0)", &arms.replace("NotFound", "NotFound(x)")),
        program("lookup(0)", &arms.replace("Success(found)", "Success")),
        program("lookup(0)", &arms.replace("return 0", "return found")),
        program("lookup(0)", &arms.replace("return found", "let x = found")),
        program("lookup(0) + 1", &arms),
        program("lookup(lookup(0))", &arms),
    ] {
        reject_module(harness.emitter, &invalid);
    }
}

fn contracts(harness: &Harness<'_>) {
    harness.verify(
        concat!(include_str!("../../../standard/numbers/numbers.byg"),
            "\nfunction main() returns Text\n    fails InvalidInput\n    let n = parse_integer(\"-9223372036854775808\")\n    require clamp(n, 0, 100) == 0\n    return decimal(n)"),
        "", 0, "-9223372036854775808\n",
    );
    harness.verify(
        r#"function main() returns Integer
    fails InvalidInput, NotAvailable
    ensure result == 42
    return validate(-2) + 1
function validate(quantity as Integer) returns Integer
    fails InvalidInput
    ensure result > 0
    require quantity > 0 otherwise InvalidInput
    return quantity
"#,
        "",
        65,
        "",
    );
    harness.verify(
        r#"function main() returns Bool
    fails NotAvailable
    ensure result
    return true or unavailable()
function unavailable() returns Bool
    fails NotAvailable
    fail NotAvailable
"#,
        "",
        0,
        "1\n",
    );
    harness.verify(
        "function main() returns Text\n    fails Conflict\n    fail Conflict",
        "",
        70,
        "",
    );
    harness.verify(
        "function main() returns Integer\n    ensure result > 0\n    ensure result < 42\n    if false\n        return 2\n    return 42",
        "",
        44,
        "",
    );
}

fn generated_admission(harness: &Harness<'_>) {
    let generator = include_str!("../../../compiler/packages/bindings/admission.byg");
    let checker = format!(
        r#"{generator}
function main(flag as Text, request as Text, action as Text) returns Bool
    return admission_allows(flag == "true", request, action)"#
    );
    harness.verify_with(&checker, "", |exe, opt| {
        for (used, request, allowed) in [
            ("false", "Fresh", &["Admit", "NotAvailable"][..]),
            ("true", "Fresh", &["AlreadyCompleted", "NotAvailable"]),
            ("false", "Retry", &["Conflict"]),
            ("true", "Retry", &["Replay"]),
            ("false", "Changed", &["InvalidInput"]),
            ("true", "Changed", &["InvalidInput"]),
            ("false", "Unknown", &[]),
        ] {
            for action in [
                "Admit",
                "NotAvailable",
                "AlreadyCompleted",
                "Conflict",
                "Replay",
                "InvalidInput",
                "Unknown",
            ] {
                let run = Command::new(exe)
                    .args([used, request, action])
                    .output()
                    .expect("run admission checker");
                assert!(run.status.success(), "{opt} {used} {request} {action}");
                let expected = if allowed.contains(&action) {
                    b"1\n"
                } else {
                    b"0\n"
                };
                assert_eq!(run.stdout, expected, "{opt} {used} {request} {action}");
            }
        }
    });

    // Generate the adapter with the rebuilt compiler, then feed its output
    // and the user policy back through both emitters.
    let source = format!(
        r#"{generator}
function main() returns Text
    let failures = join([admission_failure("InvalidInput"), admission_failure("Conflict"), admission_failure("AlreadyCompleted")])
    return admission_binding("decide", failures)"#
    );
    let binding = std::cell::OnceCell::new();
    harness.verify_with(&source, "", |exe, opt| {
        let run = Command::new(exe).output().expect("run admission generator");
        assert!(run.status.success(), "{opt}");
        let text = String::from_utf8(run.stdout).expect("binding");
        assert_eq!(binding.get_or_init(|| text.clone()), &text);
    });
    let policy = super::admission::POLICY
        .strip_prefix("admit Ticket from tickets once using decide\n")
        .expect("policy");
    harness.verify(
        &format!("{}{policy}", binding.get().expect("binding")),
        "",
        0,
        &format!("{}\n", super::admission::EXPECTED),
    );
}

fn lists(harness: &Harness<'_>) {
    use super::lists;
    harness.verify(lists::EXAMPLE, "", 0, "South\n");
    harness.verify(lists::PHRASES, "", 0, "42\n");
    harness.verify(lists::BRANCH, "", 0, "42\n");
    harness.verify(lists::RECORDS, "", 0, "42\n");
    harness.verify(lists::TEXT, "", 0, "1\n");
    for source in lists::BOUNDS {
        harness.verify(source, "", 43, "");
    }
    harness.verify(lists::EXHAUSTION, "", 48, "");
}

fn arrays(harness: &Harness<'_>) {
    harness.verify(super::NESTED_WRITES, "", 0, "42\n");
    harness.verify(super::FIELD_FAILURE, "", 0, "42\n");
    harness.verify(super::FIELD_BOUNDS, "", 43, "");
    harness.verify(
        include_str!("../../../examples/check_in.byg"),
        "",
        0,
        "tickets/b admitted once at east\n",
    );
    harness.verify(
        include_str!("../../../examples/box_office.byg"),
        "",
        0,
        "42\n",
    );
    harness.verify(super::ARRAY_SNAPSHOT, "", 0, "42\n");
    harness.verify(super::FALLIBLE_ARRAY, "", 0, "42\n");
    harness.verify(include_str!("../../../examples/arrays.byg"), "", 0, "42\n");
    harness.verify(
        r#"function pair(x as Text) returns Array<Text, 2>
    return [x, join(["ø", "💙"])]
function main() returns Text
    variable words = pair("Byg")
    require count(words) == 2
    variable sentence = ""
    for word in words
        set words = ["changed", "ignored"]
        set sentence = join([sentence, word])
    let suffix = ["?", "!"][count(words) - 1]
    require [true, false][0] and words[1] == "ignored"
    return join([sentence, suffix])
"#,
        "",
        0,
        "Bygø💙!\n",
    );
    harness.verify(
        r#"function main() returns Text
    variable words = repeat("?", 3)
    let before = words
    let offsets = [2, 0, 1]
    variable i = 0
    for letter in ["g", "B", "y"]
        set words[offsets[i]] = letter
        set i = i + 1
    require join(before) == "???"
    return join(words)
"#,
        "",
        0,
        "Byg\n",
    );
    harness.verify(
        "function main() returns Integer\n    variable a = [42]\n    set a[1] = 1 / 0\n    return 0",
        "",
        43,
        "",
    );
    for index in ["-1", "2"] {
        let source = format!("function main() returns Integer\n    return [42, 43][{index}]");
        harness.verify(&source, "", 43, "");
    }
    harness.verify(
        r#"function main() returns Integer
    variable word = "a"
    while byte_count(word) < 8388608
        set word = join([word, word])
    return byte_count(word)
"#,
        "",
        46,
        "",
    );
}

// Rebuild the runtime generators with the Byg compiler. The generated
// programs must reproduce the exact IR embedded in their own executables.
fn backend_fixed_point(harness: &Harness<'_>) {
    for (name, module) in [
        (
            "text",
            include_str!("../../../compiler/packages/backend/text.byg"),
        ),
        (
            "join",
            include_str!("../../../compiler/packages/backend/join.byg"),
        ),
    ] {
        let source =
            format!("{module}\nfunction main() returns Text\n    return {name}_runtime()\n");
        let fixture = super::case(&source);
        let reference = invoke(fixture.path(), &["interpret"], 0);
        let runtime = reference["result"]["value"].as_str().expect("LLVM runtime");
        assert!(runtime.contains("define internal"));
        harness.verify(&source, "", 0, &format!("{runtime}\n"));
        let ir = fs::read_to_string(harness.workspace.join("answer.ll")).expect("emitted IR");
        assert!(ir.contains(runtime), "runtime differs for {name}");
    }
}

fn table_driver(call: &str, count: usize) -> String {
    r#"
declare i32 @putchar(i32)
define i32 @main() {
entry:
  br label %step
step:
  %i = phi i64 [0, %entry], [%next, %step]
  %state = lshr i64 %i, 8
  %byte = and i64 %i, 255
  %value = CALL
  %small = trunc i64 %value to i32
  %code = add i32 %small, 65
  call i32 @putchar(i32 %code)
  %next = add i64 %i, 1
  %more = icmp ult i64 %next, COUNT
  br i1 %more, label %step, label %done
done:
  ret i32 0
}
"#
    .replace("CALL", call)
    .replace("COUNT", &count.to_string())
}
