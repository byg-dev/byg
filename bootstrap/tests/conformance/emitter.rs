//! Compile the Byg emitter once in an isolated workspace. Feed it actual
//! Byg modules, then check the resulting executables against separate oracles.
use super::invoke;
use std::fs;
use std::path::Path;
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
    let emitter = d.join(built["result"]["artifact"].as_str().expect("path"));

    let harness = Harness {
        workspace: d,
        emitter: &emitter,
    };
    arithmetic_cases(&harness);
    rejected_inputs(&emitter);
    control_flow(&harness);
    utf8_transitions(&harness);
    compiler_precedence(&harness);
    text_modules(&harness);
}

struct Harness<'a> {
    workspace: &'a Path,
    emitter: &'a Path,
}
impl Harness<'_> {
    fn verify(&self, source: &str, driver: &str, exit: i32, expected: &str) {
        let d = self.workspace;
        let ir = d.join("answer.ll");
        let exe = d.join("answer");
        let emitted = Command::new(self.emitter)
            .arg(source)
            .output()
            .expect("emit IR");
        assert!(emitted.status.success(), "{source}\n{:?}", emitted.status);
        let seed = invoke(d, &["interpret", "services/emit", "--", source], 0);
        let reference = seed["result"]["value"].as_str().expect("IR");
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
            let result = Command::new(&exe).output().expect("generated executable");
            assert_eq!(result.status.code(), Some(exit), "{opt} {source}");
            assert_eq!(result.stdout, expected.as_bytes(), "{opt} {source}");
        }
    }
}

fn arithmetic_cases(harness: &Harness<'_>) {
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
        "let x = x",
        "let true = 1",
        "let x = 1\n    let x = 2",
        "let 4x = 0",
        "let x = missing",
    ] {
        let source = format!("function main() returns Integer\n    {declarations}\n    return 42");
        let rejected = Command::new(emitter)
            .arg(source)
            .output()
            .expect("reject binding");
        assert_eq!(rejected.status.code(), Some(65));
        assert!(rejected.stdout.is_empty());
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
        "byte_at(false, 0)",
        "slice(42, 0, 0)",
        "9223372036854775808",
        "1 # comment\n    return 2",
    ] {
        let source = format!("function main() returns Integer\n    return {invalid}");
        let rejected = Command::new(emitter)
            .arg(&source)
            .output()
            .expect("reject source");
        assert_eq!(rejected.status.code(), Some(65), "{source}");
        assert!(rejected.stdout.is_empty());
    }

    for source in [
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
        let rejected = Command::new(emitter)
            .arg(source)
            .output()
            .expect("reject invalid module");
        assert_eq!(rejected.status.code(), Some(65), "{source}");
        assert!(rejected.stdout.is_empty());
    }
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
        "\nfunction main() returns Bool\n    return test_spaces() and test_prefixes() and test_suffixes()"),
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
