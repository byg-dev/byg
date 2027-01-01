use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::process::Command;
use tempfile::TempDir;

fn invoke(dir: &Path, args: &[&str], exit: i32) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_byg"))
        .current_dir(dir)
        .env("HOME", dir)
        .env_remove("BYG_NO_CACHE")
        .arg("--json")
        .args(args)
        .output()
        .expect("start byg");
    let result: Value = serde_json::from_slice(&output.stdout).expect("one JSON object");
    assert_eq!(output.status.code(), Some(exit), "{args:?} {result}");
    assert!(output.stderr.is_empty(), "{output:?}");
    assert_eq!(result["schemaVersion"], 1);
    assert_eq!(result["exitCode"], exit);
    assert_eq!(result["ok"], exit == 0);
    result
}
fn case(src: &str) -> TempDir {
    let d = tempfile::tempdir().expect("test workspace");
    fs::write(d.path().join("main.byg"), src).expect("write fixture");
    d
}
fn compare(src: &str, expected: std::result::Result<i64, &str>) {
    let d = case(src);
    for args in [&["interpret"][..], &["run"], &["run", "--release"]] {
        let r = invoke(d.path(), args, i32::from(expected.is_err()));
        match expected {
            Ok(n) => assert_eq!(r["result"]["value"], n, "{args:?} {src}"),
            Err(id) => assert_eq!(r["diagnostics"][0]["id"], id, "{args:?} {src}"),
        }
    }
}
#[test]
fn ticket_fixture() {
    compare(include_str!("../../examples/tickets.byg"), Ok(42))
}
#[test]
fn checked_arithmetic() {
    for (expr, expected) in [
        ("-9 / 2 + 3 * 4", Ok(8)),
        ("9223372036854775807 + 1", Err("BYG3002")),
        ("-9223372036854775808 / -1", Err("BYG3002")),
        ("1 / 0", Err("BYG3002")),
        ("-9223372036854775808 - 1", Err("BYG3002")),
        ("9223372036854775807 * 2", Err("BYG3002")),
    ] {
        compare(
            &format!("function main() returns Integer\n    return {expr}"),
            expected,
        )
    }
}
#[test]
fn conditions_and_contracts() {
    compare(
        "function main() returns Bool\n    return (false and 1 / 0 > 0) or (true or 1 / 0 > 2)",
        Ok(1),
    );
    compare(
        "function main() returns Integer\n    require 3 < 2\n    return 17",
        Err("BYG3001"),
    );
    compare(
        "function main() returns Integer\n    if false\n        return 1 / 0\n    return 9",
        Ok(9),
    );
}
#[test]
fn first_byg_compiler_function() {
    let source = include_str!("../../compiler/precedence.byg");
    compare(
        &format!(
            "{source}\nfunction main() returns Bool\n    return test_binding() and test_delimiter()"
        ),
        Ok(1),
    );
}
#[test]
fn reject_invalid_programs() {
    for (source, id) in [
        (
            "function main() returns Integer\n    return true",
            "BYG2005",
        ),
        (
            "function main() returns Bool\n    return 2 and true",
            "BYG2001",
        ),
        ("function main() returns Bool\n    return main()", "BYG2006"),
        (
            "function main() returns Integer\n    return missing()",
            "BYG2001",
        ),
        ("function main() returns Integer\n    return 1 2", "BYG1003"),
        ("function main() returns Integer\n\treturn 1", "BYG1001"),
        (
            "function main() returns Integer\n    require 1\n    return 0",
            "BYG2005",
        ),
        (
            "function main() returns Integer\n    return 9223372036854775808",
            "BYG1003",
        ),
        ("service Tickets", "BYG1003"),
    ] {
        let dir = case(source);
        let r = invoke(dir.path(), &["build"], 1);
        assert_eq!(r["diagnostics"][0]["id"], id, "{source}");
        assert!(!dir.path().join(".byg/bin").exists());
    }
}
#[test]
fn recovery_and_usage() {
    let dir = case("function bad(\n    return 1\nfunction broken() returns Bool\n  return true");
    let r = invoke(dir.path(), &["check"], 1);
    assert_eq!(r["diagnostics"][0]["line"], 1);
    assert_eq!(r["diagnostics"][1]["line"], 4);
    invoke(dir.path(), &["unknown"], 2);
    invoke(dir.path(), &["check", "--wrong"], 2);
    invoke(dir.path(), &["check", "absent.byg"], 3);
}
#[test]
fn incremental_matches_clean() {
    let src = "function inner() returns Integer\n    return 1\nfunction outer() returns Integer\n    return inner()\nfunction test_first() returns Bool\n    return outer() == 1\nfunction test_other() returns Bool\n    return true";
    let dir = case(src);
    let d = dir.path();
    invoke(d, &["test"], 0);
    assert_eq!(
        invoke(d, &["test"], 0)["result"]["reused"],
        json!(["test_first", "test_other"])
    );
    let edit = src.replace("return 1", "return 2");
    fs::write(d.join("main.byg"), &edit).expect("body edit");
    let warm = invoke(d, &["check"], 0);
    assert_eq!(warm["result"]["checked"], json!(["inner"]));
    let clean = case(&edit);
    assert_eq!(invoke(d, &["test"], 1), invoke(clean.path(), &["test"], 1));
    fs::write(
        d.join("main.byg"),
        src.replace(
            "inner() returns Integer\n    return 1",
            "inner() returns Bool\n    return true",
        ),
    )
    .expect("signature edit");
    assert_eq!(invoke(d, &["check"], 1)["diagnostics"][0]["line"], 4);
}
#[test]
fn generated_files_and_lock() {
    let dir = tempfile::tempdir().expect("workspace");
    let d = dir.path();
    invoke(d, &["init", "--dry-run"], 0);
    assert!(!d.join("main.byg").exists());
    invoke(d, &["init"], 0);
    invoke(d, &["init"], 1);
    invoke(d, &["docs", "--check"], 1);
    assert!(!d.join(".byg/docs").exists());
    invoke(d, &["docs"], 0);
    invoke(d, &["docs", "--check"], 0);
    invoke(d, &["build"], 0);
    let out = Command::new(d.join(".byg/bin/main"))
        .output()
        .expect("standalone binary");
    assert_eq!(&out.stdout, b"42\n");
    fs::write(d.join("byg.lock"), "invalid").expect("drift");
    invoke(d, &["check"], 1);
}
#[test]
fn concurrent_verification() {
    let d = case(include_str!("../../examples/tickets.byg"));
    std::thread::scope(|s| {
        for _ in 0..6 {
            s.spawn(|| invoke(d.path(), &["test"], 0));
        }
    });
    assert_eq!(
        invoke(d.path(), &["test"], 0)["result"]["reused"]
            .as_array()
            .expect("test list")
            .len(),
        2
    );
}
