use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::process::Command;
use tempfile::TempDir;

fn invoke(dir: &Path, args: &[&str], exit: i32) -> Value {
    invoke_with_input(dir, args, exit, std::process::Stdio::null())
}

fn input_file(bytes: &[u8]) -> std::process::Stdio {
    use std::io::{Seek, Write};
    let mut file = tempfile::tempfile().expect("input");
    file.write_all(bytes).expect("write fixture");
    file.rewind().expect("rewind fixture");
    file.into()
}

fn invoke_with_input(dir: &Path, args: &[&str], exit: i32, input: std::process::Stdio) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_byg"))
        .current_dir(dir)
        .env("HOME", dir)
        .env_remove("BYG_NO_CACHE")
        .arg("--json")
        .args(args)
        .stdin(input)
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
fn doctor_checks_the_installation_and_lock_without_running_project_code() {
    let dir = case("this program should never be compiled");
    let d = dir.path();
    let result = invoke(d, &["doctor"], 0);
    assert_eq!(result["command"], "doctor");
    assert_eq!(result["result"]["workspace"], "standalone");
    assert_eq!(result["result"]["host"]["os"], std::env::consts::OS);
    assert_eq!(
        result["result"]["passed"],
        json!(["interpreter", "native-debug", "native-release"])
    );
    assert!(!d.join(".byg").exists());
    assert!(!d.join(".cache/byg").exists());

    let manifest = d.join("byg.toml");
    fs::write(&manifest, "[project]\nname='sample'\nversion='1'\n").expect("manifest");
    invoke(d, &["lock"], 0);
    let lock = fs::read(d.join("byg.lock")).expect("read lock");
    assert_eq!(invoke(d, &["doctor"], 0)["result"]["workspace"], "verified");
    fs::write(manifest, "[project]\nname='sample'\nversion='2'\n").expect("edit");
    let rejected = invoke(d, &["doctor"], 1);
    assert_eq!(rejected["diagnostics"][0]["id"], "BYG4002");
    assert_eq!(fs::read(d.join("byg.lock")).expect("same lock"), lock);
    invoke(d, &["doctor", "main.byg"], 2);
    invoke(d, &["doctor", "--native"], 2);
    invoke(d, &["doctor", "--", "extra"], 2);
}

#[test]
fn doctor_reports_missing_clang_without_printing_environment_details() {
    let dir = tempfile::tempdir().expect("empty PATH");
    let output = Command::new(env!("CARGO_BIN_EXE_byg"))
        .current_dir(dir.path())
        .env("PATH", dir.path())
        .args(["doctor", "--json"])
        .output()
        .expect("start doctor");
    assert_eq!(output.status.code(), Some(3));
    assert!(output.stderr.is_empty());
    let response: Value = serde_json::from_slice(&output.stdout).expect("one result");
    assert_eq!(response["diagnostics"][0]["id"], "BYG9003");
    assert!(
        !response
            .to_string()
            .contains(dir.path().to_str().expect("test path"))
    );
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
    let source = include_str!("../../compiler/packages/frontend/precedence.byg");
    compare(
        &format!(
            "{source}\nfunction main() returns Bool\n    return test_binding() and test_delimiter() and test_compound_operators()"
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

#[test]
fn monorepo_scope_and_tool_pins() {
    let dir = tempfile::tempdir().expect("workspace");
    let d = dir.path();
    fs::create_dir_all(d.join("services/seats")).expect("service");
    fs::create_dir_all(d.join("apps/mobile")).expect("app");
    fs::write(d.join("apps/mobile/ignore.byg"), "unrelated foreign app").expect("foreign source");
    fs::write(
        d.join("services/seats/count.byg"),
        "function seats() returns Integer\n    return 7",
    )
    .expect("source");
    fs::write(
        d.join("services/seats/count.test.byg"),
        "function test_count() returns Bool\n    return seats() == 7",
    )
    .expect("test");
    fs::write(
        d.join("byg.toml"),
        "[project]\nname='tickets'\nversion='1'\n[tools.generator]\nversion='1'\nexecutable='sh'\n",
    )
    .expect("manifest");
    invoke(d, &["lock", "--check"], 1);
    invoke(d, &["lock"], 0);
    invoke(d, &["test"], 0);
    let warm = invoke(d, &["check"], 0);
    assert_eq!(
        warm["result"]["reused"].as_array().expect("checks").len(),
        2
    );
    let lock = fs::read_to_string(d.join("byg.lock")).expect("lockfile");
    assert!(lock.contains("sha256"));
    fs::write(d.join("byg.lock"), lock.replace("sha256", "stale")).expect("simulate drift");
    invoke(d, &["test"], 1);
    invoke(d, &["lock"], 0);
    fs::create_dir(d.join("api")).expect("api");
    fs::write(d.join("api/unknown.proto"), "").expect("unverified input");
    assert_eq!(invoke(d, &["check"], 1)["diagnostics"][0]["id"], "BYG5001");
}

#[test]
fn comment_edits_reuse_verified_results() {
    let src = "function test_valid() returns Bool\n    return true";
    let dir = case(src);
    invoke(dir.path(), &["test"], 0);
    fs::write(dir.path().join("main.byg"), format!("# Context\n{src}")).expect("edit comment");
    assert_eq!(
        invoke(dir.path(), &["test"], 0)["result"]["reused"],
        json!(["test_valid"])
    );
}

#[test]
fn semantic_queries_include_invalidation_paths() {
    let dir = case(include_str!("../../examples/tickets.byg"));
    let query =
        |kind| invoke(dir.path(), &["inspect", kind, "remaining"], 0)["result"]["answer"].clone();
    assert_eq!(query("callers"), json!(["main", "test_last_ticket"]));
    assert_eq!(query("affected")["tests"], json!(["test_last_ticket"]));
    assert_eq!(
        query("affected")["paths"]["main"],
        json!(["remaining", "main"])
    );
    assert_eq!(query("symbol")["line"], 4);
    invoke(dir.path(), &["inspect", "callers", "unknown"], 1);
}

#[test]
fn formatter_preserves_groups_and_is_idempotent() {
    let dir = case("#sample\r\nfunction main( ) returns Integer  \r\n    return (3+4)*-2 #x");
    let d = dir.path();
    invoke(d, &["fmt", "--check"], 1);
    invoke(d, &["fmt"], 0);
    invoke(d, &["fmt", "--check"], 0);
    assert_eq!(
        fs::read_to_string(d.join("main.byg")).expect("file"),
        "# sample\nfunction main() returns Integer\n    return (3 plus 4) times -2 # x\n"
    );
    assert_eq!(invoke(d, &["interpret"], 0)["result"]["value"], -14);
}

#[test]
fn cross_file_records_use_the_same_layout_everywhere() {
    let dir = tempfile::tempdir().expect("inventory");
    let d = dir.path();
    for (name, src) in [
        (
            "main.byg",
            include_str!("../../examples/inventory/main.byg"),
        ),
        (
            "inventory.byg",
            include_str!("../../examples/inventory/inventory.byg"),
        ),
        (
            "inventory.test.byg",
            include_str!("../../examples/inventory/inventory.test.byg"),
        ),
    ] {
        fs::write(d.join(name), src).expect("fixture")
    }
    for args in [
        &["run", "."][..],
        &["interpret", "."],
        &["run", ".", "--release"],
    ] {
        assert_eq!(invoke(d, args, 0)["result"]["value"], 42)
    }
    invoke(d, &["test", "."], 0);
    invoke(d, &["docs", "."], 0);
    invoke(d, &["docs", ".", "--check"], 0);
    assert!(
        fs::read_to_string(d.join(".byg/docs/main.md"))
            .expect("docs")
            .contains("record Inventory")
    );
    let file = d.join("inventory.byg");
    let changed = fs::read_to_string(&file)
        .expect("record")
        .replace("held as Integer", "blocked as Integer");
    fs::write(file, changed).expect("edit");
    invoke(d, &["check", "."], 1);
    invoke(d, &["test", "."], 1);
}
#[test]
fn record_layouts_are_nominal_bounded_and_total() {
    for src in [
        "record Broken\n    other as Broken",
        "record Broken\n    item as Missing",
        "record Broken\n    x as Integer\n    x as Bool",
        "function fail(t as Missing) returns Integer\n    return t.count",
        "record A\n    x as Integer\nfunction main() returns A\n    return A(x = 1)",
        "record A\n    x as Integer\nfunction main() returns Integer\n    return A(x = false).x",
        "record A\n    x as Integer\nfunction main() returns Integer\n    return A(x = 3).y",
        "record A\n    x as Integer\nrecord B\n    x as Integer\nfunction wrong() returns A\n    return B(x = 1)",
        "record A\n    x as Integer\n    y as Bool\nfunction wrong() returns A\n    return A(y = false, x = 1)",
    ] {
        let dir = case(src);
        invoke(dir.path(), &["check"], 1);
    }
    compare(
        "record Boxed\n    value as Integer\nrecord Pair\n    valid as Bool\n    inner as Boxed\nfunction main() returns Integer\n    let pair = Pair(valid = true, inner = Boxed(value = 99))\n    if pair.valid\n        return pair.inner.value\n    return 0",
        Ok(99),
    );
}
#[test]
fn manifest_drives_multifile_build_and_docs() {
    let dir = tempfile::tempdir().expect("workspace");
    let d = dir.path();
    invoke(d, &["init"], 0);
    fs::write(
        d.join("main.byg"),
        "function main() returns Integer\n    return score().points\n",
    )
    .expect("main");
    fs::write(d.join("score.byg"),"record Score\n    points as Integer\nfunction score() returns Score\n    return Score(points = 8)\n").expect("score");
    invoke(d, &["check"], 0);
    invoke(d, &["build"], 0);
    assert_eq!(invoke(d, &["run"], 0)["result"]["value"], 8);
    invoke(d, &["docs"], 0);
    invoke(d, &["docs", "--check"], 0);
    fs::write(d.join("score.byg"),"record Score\n    points as Bool\nfunction score() returns Score\n    return Score(points = true)\n").expect("layout change");
    assert_eq!(invoke(d, &["build"], 1)["diagnostics"][0]["id"], "BYG2005");
}

#[test]
fn loops_and_scoped_mutation() {
    compare(include_str!("../../examples/loops.byg"), Ok(42));
    compare(
        "record Cursor\n    index as Integer\nfunction main() returns Integer\n    variable cursor = Cursor(index = 1)\n    while cursor.index < 8\n        variable step = 2\n        if cursor.index == 5\n            return cursor.index\n        else\n            set cursor = Cursor(index = cursor.index + step)\n    return 0",
        Ok(5),
    );
    compare(
        "function main() returns Bool\n    if true\n        return false\n    else\n        return true",
        Ok(0),
    );
}
#[test]
fn block_scope_is_enforced() {
    for body in [
        "let x = 1\n    set x = 2\n    return x",
        "variable x = 1\n    set x = true\n    return x",
        "if true\n        let x = 5\n    return x",
        "while 0\n        return 2\n    return 0",
        "if false\n        return 1",
        "if true\n        return 1\n    else\n        return 2\n    return 3",
    ] {
        let dir = case(&format!("function main() returns Integer\n    {body}"));
        invoke(dir.path(), &["check"], 1);
    }
}

#[test]
fn text_round_trip_and_byte_bounds() {
    let src = r#"function greet(language as Text) returns Text
    if language == "da"
        return "Æble #1\n\"Byg\" 🚀" # trailing comment
    return "unknown"

function main() returns Text
    return greet("da")
"#;
    let d = case(src);
    invoke(d.path(), &["fmt"], 0);
    for args in [&["interpret"][..], &["run"], &["run", "--release"]] {
        assert_eq!(
            invoke(d.path(), args, 0)["result"]["value"],
            "Æble #1\n\"Byg\" 🚀"
        );
    }
    compare(
        r#"function main() returns Integer
    return byte_count("ø") + byte_at("ø", 1)"#,
        Ok(186),
    );
    for index in [-1, 2] {
        compare(
            &format!("function main() returns Integer\n    return byte_at(\"ø\", {index})"),
            Err("BYG3005"),
        );
    }
}
#[test]
fn scanner_runs_as_native_byg() {
    let src = include_str!("../../compiler/packages/frontend/characters.byg");
    compare(
        &format!(
            "{src}\nfunction main() returns Bool\n    return test_spelling() and valid_spelling(\"a5\")"
        ),
        Ok(1),
    );
}

#[test]
fn postconditions_cover_normal_and_early_returns() {
    for arg in [1, 2] {
        let src = format!(
            "function plus_one(x as Integer) returns Integer\n    require x > 0\n    ensure result == x + 1\n    if x == 1\n        return 0\n    return x\nfunction main() returns Integer\n    return plus_one({arg})"
        );
        compare(&src, Err("BYG3006"));
    }
    let dir = case("function main() returns Integer\n    ensure result\n    return 0");
    invoke(dir.path(), &["check"], 1);
}

#[test]
fn match_covers_each_variant_and_extracts_typed_payloads() {
    let src = include_str!("../../examples/decision.byg");
    for (available, expected) in [
        (0, "Sold out"),
        (1, "Last ticket reserved"),
        (2, "Reserved"),
    ] {
        let d = case(&src.replace("decide(1, 1)", &format!("decide({available}, 1)")));
        for args in [&["interpret"][..], &["run"], &["run", "--release"]] {
            assert_eq!(invoke(d.path(), args, 0)["result"]["value"], expected);
        }
    }
    let dir = case(src);
    invoke(dir.path(), &["test"], 0);
    fs::write(
        dir.path().join("main.byg"),
        src.replace("variant Decision", "variant Decision\n    Expired"),
    )
    .expect("add a case");
    assert_eq!(
        invoke(dir.path(), &["test"], 1)["diagnostics"][0]["id"],
        "BYG2014"
    );
    for bad in [
        src.replace("Reserved(remaining)", "Reserved"),
        src.replace(
            "NotAvailable\n            return",
            "NotAvailable(value)\n            return",
        ),
        src.replace("Decision.NotAvailable", "Decision.NotAvailable(4)"),
        src.replace("available minus requested", "false"),
        src.replace(
            "NotAvailable\n            return",
            "Reserved(other)\n            return",
        ),
    ] {
        let d = case(&bad);
        invoke(d.path(), &["check"], 1);
    }
}

#[test]
fn native_test_mode_rechecks_cached_interpreter_success() {
    let d = case(include_str!("../../examples/decision.byg"));
    invoke(d.path(), &["test"], 0);
    let r = invoke(d.path(), &["test", "--native"], 0);
    assert_eq!(
        r["result"]["engine"],
        "interpreter+native-debug+native-release"
    );
    assert_eq!(r["result"]["passed"], json!(["test_no_tickets"]));
    assert_eq!(r["result"]["reused"], json!([]));
}

#[test]
fn native_suite_relinks_cached_profiles_and_tracks_transitive_changes() {
    let source = r#"function fee() returns Integer
    return 40
function total() returns Integer
    return fee() + 2
function test_price() returns Bool
    return total() >= 42
function unused() returns Integer
    return 99"#;
    let dir = case(source);
    let edit = |s: &str| fs::write(dir.path().join("main.byg"), s).expect("edit");
    let run = || {
        let response = invoke(dir.path(), &["test", "--native"], 0);
        let result = &response["result"];
        assert_eq!(result["passed"], json!(["test_price"]));
        assert_eq!(result["reused"], json!([]));
        assert_eq!(result["codegen"]["mode"], "suite");
        result["codegen"].clone()
    };
    let both = json!(["debug", "release"]);
    assert_eq!(run()["compiled"], both);
    assert_eq!(run()["reused"], both);
    edit(&source.replace("99", "100"));
    assert_eq!(run()["reused"], both);
    edit(&source.replace("40", "41"));
    assert_eq!(run()["compiled"], both);
    edit(source);
    assert_eq!(run()["reused"], both);

    // Damaged objects must trigger recompilation, then be reusable again.
    let version = fs::read_dir(dir.path().join(".cache/byg/bootstrap"))
        .expect("cache")
        .next()
        .expect("compiler version")
        .expect("version")
        .path();
    let objects = fs::read_dir(version.join("object")).expect("objects");
    for object in objects {
        fs::write(object.expect("entry").path(), b"truncated").expect("damage object");
    }
    assert_eq!(run()["compiled"], both);
    assert_eq!(run()["reused"], both);
}

#[test]
fn nested_aggregate_reads_borrow_storage_and_keep_value_semantics() {
    let source = r#"record Prices
    amounts as Array<Integer, 64>
record Catalog
    prices as Array<Prices, 2>
function last(amounts as Array<Integer, 64>) returns Integer
    return amounts[count(amounts) - 1]
function quote(catalog as Catalog) returns Integer
    return last(catalog.prices[1].amounts)
function consume(take catalog as Catalog) returns Integer
    return quote(catalog)
function main() returns Integer
    variable amounts = repeat(20, 64)
    let old = Catalog(prices = repeat(Prices(amounts = amounts), 2))
    set amounts[63] = 22
    return consume(take old) + quote(Catalog(prices = repeat(Prices(amounts = amounts), 2)))
"#;
    compare(source, Ok(42));
    let dir = case(source);
    let output = invoke(dir.path(), &["ir"], 0);
    let ir = output["result"]["text"].as_str().expect("LLVM IR");
    for name in ["last", "quote", "consume"] {
        let (_, definition) = ir
            .split_once(&format!("define internal i64 @byg_{name}("))
            .expect("function");
        let (body, _) = definition.split_once("\n}").expect("end of function");
        assert!(body.contains("* readonly %arg0"), "{body}");
        assert!(!body.contains("load [64 x i64]"), "{body}");
        assert!(!body.contains("load %record."), "{body}");
        assert!(!body.contains("alloca"), "{body}");
    }
}

#[test]
fn arrays_are_values_and_iteration_takes_one_snapshot() {
    compare(include_str!("../../examples/arrays.byg"), Ok(42));
    compare(
        r#"record Batch
    names as Array<Text, 2>

function flags() returns Array<Bool, 2>
    return [true, false]

function main() returns Integer
    let batch = Batch(names = ["A", "B"])
    variable numbers = [2, 4]
    variable sum = 0
    for n in numbers
        set numbers = [10, 20]
        for name in batch.names
            if name == "B" and flags()[0]
                set sum = sum + n
    return sum + numbers[count(numbers) - 1]"#,
        Ok(26),
    );
    compare(
        "function main() returns Integer\n    for number in [42]\n        return number\n    return 0",
        Ok(42),
    );
    for expr in ["[1, 2][-1]", "[3][1]", "count([9, [3][2]])"] {
        compare(
            &format!("function main() returns Integer\n    return {expr}"),
            Err("BYG3005"),
        );
    }
}

#[test]
fn check_in_replays_a_receipt_and_rejects_reuse_for_a_different_ticket() {
    let d = case(include_str!("../../examples/check_in.byg"));
    let tested = invoke(d.path(), &["test", "--native"], 0);
    assert_eq!(
        tested["result"]["passed"],
        json!(["test_request_cannot_be_reused", "test_retry"])
    );
    for mode in [&["interpret"][..], &["run"], &["run", "--release"]] {
        assert_eq!(
            invoke(d.path(), mode, 0)["result"]["value"],
            "tickets/b admitted once at east"
        );
    }
}

#[test]
fn record_arrays_preserve_values_and_variant_tags() {
    compare(include_str!("../../examples/box_office.byg"), Ok(42));
    compare(ARRAY_SNAPSHOT, Ok(42));
    compare(FALLIBLE_ARRAY, Ok(42));
    for (source, id) in INVALID_ARRAYS {
        let d = case(source);
        assert_eq!(
            invoke(d.path(), &["check"], 1)["diagnostics"][0]["id"],
            *id,
            "{source}"
        );
    }
}

// Nine words plus a failure tag. With an implicit large return, Clang 14
// on Linux AArch64 could disagree between caller and callee at -O0.
const FALLIBLE_ARRAY: &str = r#"record Seat
    name as Text
    price as Integer

function seats(open as Bool) returns Array<Seat, 3>
    fails NotAvailable
    ensure count(result) == 3
    require open otherwise NotAvailable
    return repeat(Seat(name = "Floor", price = 42), 3)

function forward(open as Bool) returns Array<Seat, 3>
    fails NotAvailable
    return seats(open)

function main() returns Integer
    fails NotAvailable
    let rows = forward(true)
    match attempt forward(false)
        Success(unexpected)
            return 0
        NotAvailable
            require rows[2].name == "Floor"
            return rows[2].price
"#;

const ARRAY_SNAPSHOT: &str = r#"variant Seat
    Held as Integer
    Free

function price(seat as Seat) returns Integer
    match seat
        Held(amount)
            return amount
        Free
            return 0

function main() returns Integer
    variable seats = repeat(Seat.Held(21), 3)
    set seats[0] = Seat.Free
    variable sum = 0
    for seat in seats
        set seats[2] = Seat.Free
        set sum = sum + price(seat)
    require price(seats[2]) == 0
    return sum
"#;

const INVALID_ARRAYS: &[(&str, &str)] = &[
    (
        "function f(items as Array<Missing, 2>) returns Integer\n    return 0\nfunction main() returns Integer\n    return 1",
        "BYG2010",
    ),
    (
        "record Node\n    children as Array<Node, 1>\nfunction main() returns Integer\n    return 0",
        "BYG2011",
    ),
    (
        "record Box\n    items as Array<Item, 512>\n    extra as Bool\nrecord Item\n    a as Text\n    b as Bool\nfunction main() returns Integer\n    return 0",
        "BYG2011",
    ),
    (
        "record Pair\n    a as Bool\n    b as Bool\nfunction f(items as Array<Pair, 513>) returns Integer\n    return 0\nfunction main() returns Integer\n    return 1",
        "BYG2011",
    ),
    (
        "record Pair\n    a as Bool\n    b as Bool\nfunction main() returns Integer\n    return count(repeat(Pair(a = true, b = true), 513))",
        "BYG2011",
    ),
    (
        "record Block\n    values as Array<Integer, 513>\nfunction main() returns Integer\n    let block = Block(values = repeat(0, 513))\n    return count([block, block])",
        "BYG2011",
    ),
    (
        "record A\n    n as Integer\nrecord B\n    n as Integer\nfunction main() returns Integer\n    return count([A(n = 0), B(n = 0)])",
        "BYG2001",
    ),
    (
        "function main() returns Integer\n    return count([[1]])",
        "BYG2001",
    ),
];

#[test]
fn record_arrays_invalidate_cached_signatures_and_nested_layouts() {
    let src = r#"record Score
    points as Integer
record Board
    scores as Array<Score, 2>
function scores() returns Array<Score, 2>
    return repeat(Score(points = 8), 2)
function first(board as Board) returns Integer
    return board.scores[0].points
function main() returns Integer
    return scores()[1].points
"#;
    let d = tempfile::tempdir().expect("board project");
    invoke(d.path(), &["init"], 0);
    fs::write(d.path().join("main.byg"), src).expect("score program");
    invoke(d.path(), &["check"], 0);
    assert_eq!(
        invoke(d.path(), &["check"], 0)["result"]["reused"],
        json!([".::first", ".::main", ".::scores"])
    );
    fs::write(
        d.path().join("main.byg"),
        src.replace("points as Integer", "points as Bool")
            .replace("points = 8", "points = true"),
    )
    .expect("change score type");
    let result = invoke(d.path(), &["check"], 1);
    let errors = result["diagnostics"].as_array().expect("two stale callers");
    assert_eq!(errors.len(), 2, "{result}");
    assert!(errors.iter().all(|d| d["id"] == "BYG2005"));
}

#[test]
fn arrays_reject_invalid_types_and_scopes() {
    for statement in [
        "return [1, true][0]",
        "return [1][false]",
        "return count(3)",
        "return []",
        "return [1] == [1]",
        "for item in 1\n        return 2\n    return 3",
        "for n in [1]\n        set n = 2\n    return 3",
        "for n in [1]\n        let copy = n\n    return n",
        "let n = 1\n    for n in [1]\n        return n\n    return 2",
    ] {
        let d = case(&format!("function main() returns Integer\n    {statement}"));
        invoke(d.path(), &["check"], 1);
    }
    let d = case(
        "function first(values as Array<Integer, 2>) returns Integer\n    return values[0]\nfunction main() returns Integer\n    return first([1])",
    );
    invoke(d.path(), &["check"], 1);
}

#[test]
fn loop_calls_and_array_literals_track_transitive_behavior() {
    let source = "function fee() returns Integer\n    return 1\nfunction add(n as Integer) returns Integer\n    return n + 2\nfunction test_price() returns Bool\n    for n in [fee()]\n        return [add(n)][0] == 3\n    return false\nfunction test_other() returns Bool\n    return true";
    let d = case(source);
    invoke(d.path(), &["test"], 0);
    for changed in [
        source.replace("return 1", "return 2"),
        source.replace("+ 2", "+ 3"),
    ] {
        fs::write(d.path().join("main.byg"), changed).expect("edit");
        let check = invoke(d.path(), &["check"], 0);
        assert!(
            check["result"]["reused"]
                .as_array()
                .expect("reused")
                .contains(&json!("test_price"))
        );
        assert_eq!(
            invoke(d.path(), &["test"], 1)["diagnostics"][0]["id"],
            "BYG3003"
        );
    }
}

#[test]
fn native_objects_distinguish_body_signature_and_layout_edits() {
    let source = "record Price\n    amount as Integer\nfunction fee() returns Integer\n    return 2\nfunction price() returns Price\n    return Price(amount = fee())\nfunction main() returns Integer\n    return price().amount\nfunction unused() returns Integer\n    return 999";
    let dir = case(source);
    let run = || invoke(dir.path(), &["run"], 0)["result"].clone();
    assert_eq!(
        run()["codegen"]["compiled"],
        json!(["fee", "main", "price"])
    );
    assert_eq!(run()["codegen"]["reused"], json!(["fee", "main", "price"]));
    let edit = |s: &str| fs::write(dir.path().join("main.byg"), s).expect("edit");
    let changed = source.replace("return 2", "return 42");
    edit(&changed);
    let result = run();
    assert_eq!(result["value"], 42);
    assert_eq!(result["codegen"]["compiled"], json!(["fee"]));
    assert_eq!(result["codegen"]["reused"], json!(["main", "price"]));
    let layout = changed
        .replace("    amount", "    valid as Bool\n    amount")
        .replace("Price(amount", "Price(valid = true, amount");
    edit(&layout);
    let result = run();
    assert_eq!(result["value"], 42);
    assert_eq!(result["codegen"]["compiled"], json!(["main", "price"]));
    let signature = layout
        .replace(
            "fee() returns Integer\n    return 42",
            "fee() returns Bool\n    return true",
        )
        .replace("valid = true, amount = fee()", "valid = fee(), amount = 43");
    edit(&signature);
    let result = run();
    assert_eq!(result["value"], 43);
    assert_eq!(result["codegen"]["reused"], json!(["main"]));
    let fresh = invoke(dir.path(), &["run", "--release"], 0);
    assert_eq!(fresh["result"]["value"], 43);
    assert_eq!(fresh["result"]["codegen"]["mode"], "whole");
    assert_eq!(fresh["result"]["codegen"]["reused"], json!([]));
}

#[test]
fn release_objects_follow_the_entire_reachable_program() {
    let source = r#"function fee() returns Integer
    return 40
function total() returns Integer
    return fee() + 2
function main() returns Integer
    return total()
function unused() returns Integer
    return 99"#;
    let dir = case(source);
    let edit = |s: &str| fs::write(dir.path().join("main.byg"), s).expect("edit");
    let release = || invoke(dir.path(), &["run", "--release"], 0)["result"].clone();
    let all = json!(["fee", "main", "total"]);
    invoke(dir.path(), &["build"], 0);
    let first = release();
    assert_eq!(first["codegen"]["mode"], "whole");
    assert_eq!(first["codegen"]["compiled"], all);
    assert_eq!(first["value"], 42);
    let warm = invoke(dir.path(), &["build", "--release"], 0);
    assert_eq!(warm["result"]["codegen"]["reused"], all);
    edit(&source.replace("99", "100"));
    let unrelated = release();
    assert_eq!(unrelated["codegen"]["compiled"], json!([]));
    assert_eq!(unrelated["codegen"]["reused"], all);
    edit(&source.replace("40", "41"));
    let changed = release();
    assert_eq!(changed["codegen"]["compiled"], all);
    assert_eq!(changed["codegen"]["reused"], json!([]));
    assert_eq!(changed["value"], 43);
    edit(source);
    let restored = release();
    assert_eq!(restored["codegen"]["reused"], all);
    assert_eq!(restored["value"], 42);
}

#[test]
fn corrupted_object_is_rebuilt_from_checked_source() {
    let dir = case("function main() returns Text\n    return \"hello\"");
    let run = || invoke(dir.path(), &["run"], 0)["result"].clone();
    assert_eq!(run()["value"], "hello");
    let first = |path: &Path| {
        fs::read_dir(path)
            .expect("cache")
            .next()
            .expect("entry")
            .expect("read")
            .path()
    };
    let version = first(&dir.path().join(".cache/byg/bootstrap"));
    let object = first(&version.join("object"));
    fs::write(object, b"corrupt").expect("truncate");
    let rebuilt = run();
    assert_eq!(rebuilt["value"], "hello");
    assert_eq!(rebuilt["codegen"]["compiled"], json!(["main"]));
}

#[test]
fn failed_batch_never_publishes_tentative_test_passes() {
    let dir = case("function test_wrong() returns Bool\n    return false");
    for _ in 0..2 {
        assert_eq!(
            invoke(dir.path(), &["test"], 1)["diagnostics"][0]["id"],
            "BYG3003"
        );
    }
}

#[test]
fn shared_failure_reasons_keep_business_and_service_errors_distinct() {
    for (reason, code, wire) in [
        ("NotAvailable", 9, "NOT_AVAILABLE"),
        ("ServiceUnavailable", 14, "SERVICE_UNAVAILABLE"),
        ("Conflict", 10, "CONFLICT"),
        ("InvalidInput", 3, "INVALID_INPUT"),
        ("AlreadyCompleted", 9, "ALREADY_COMPLETED"),
        ("QuotaExceeded", 8, "QUOTA_EXCEEDED"),
        ("NotAuthorized", 7, "NOT_AUTHORIZED"),
        ("NotAuthenticated", 16, "NOT_AUTHENTICATED"),
        ("NotFound", 5, "NOT_FOUND"),
        ("AlreadyExists", 6, "ALREADY_EXISTS"),
    ] {
        let d = case(&format!(
            "function reserve() returns Text\n    fails {reason}\n    require false otherwise {reason}\n    return \"ok\"\nfunction main() returns Integer\n    fails {reason}\n    return byte_count(reserve())"
        ));
        for args in [&["interpret"][..], &["run"], &["run", "--release"]] {
            let r = invoke(d.path(), args, 1);
            let error = &r["diagnostics"][0];
            assert_eq!(error["id"], "BYG3011");
            assert_eq!(error["status"]["code"], code);
            assert_eq!(error["status"]["details"][0]["reason"], wire);
            assert_eq!(error["status"]["details"][0]["domain"], "runtime.byg.dev");
        }
    }
}

#[test]
fn attempt_is_exhaustive_and_intercepts_only_the_requested_call() {
    let source = "function choose(value as Integer) returns Integer\n    fails NotAvailable\n    require value > 0 otherwise NotAvailable\n    return 42 / value\nfunction main() returns Integer\n    match attempt choose(0)\n        Success(number)\n            return number\n        NotAvailable\n            return 7";
    compare(source, Ok(7));
    compare(&source.replace("choose(0)", "choose(1)"), Ok(42));
    compare(
        &source
            .replace("42 / value", "42 / 0")
            .replace("choose(0)", "choose(1)"),
        Err("BYG3002"),
    );
    for (edit, id) in [
        (source.replace("choose(0)", "choose(choose(0))"), "BYG2015"),
        (
            source.replace(
                "NotAvailable\n            return 7",
                "InvalidInput\n            return 7",
            ),
            "BYG2016",
        ),
        (source.replace("Success(number)", "Success"), "BYG2016"),
        (
            source.replace("fails NotAvailable", "fails UnknownReason"),
            "BYG1003",
        ),
        (
            source.replace("fails NotAvailable", "fails NotAvailable, NotAvailable"),
            "BYG1003",
        ),
        (source.replace("    fails NotAvailable\n", ""), "BYG2015"),
    ] {
        assert_eq!(
            invoke(case(&edit).path(), &["check"], 1)["diagnostics"][0]["id"],
            id
        );
    }
    let dir = case(source);
    invoke(dir.path(), &["check"], 0);
    fs::write(
        dir.path().join("main.byg"),
        source.replace("fails NotAvailable", "fails NotAvailable, Conflict"),
    )
    .expect("change failure set");
    assert_eq!(
        invoke(dir.path(), &["check"], 1)["diagnostics"][0]["id"],
        "BYG2016"
    );
}

#[test]
fn failure_contracts_are_visible_to_agents_and_documentation() {
    let d = case(include_str!("../../examples/availability.byg"));
    invoke(d.path(), &["fmt", "--check"], 0);
    invoke(d.path(), &["test", "--native"], 0);
    assert_eq!(invoke(d.path(), &["run"], 0)["result"]["value"], "Sold out");
    let effects = invoke(d.path(), &["inspect", "effects", "remaining"], 0);
    assert_eq!(
        effects["result"]["answer"]["fails"],
        json!(["InvalidInput", "NotAvailable"])
    );
    invoke(d.path(), &["docs"], 0);
    assert!(
        fs::read_to_string(d.path().join(".byg/docs/main.md"))
            .expect("docs")
            .contains("fails InvalidInput, NotAvailable")
    );
}

#[test]
fn arguments_are_text_values_and_never_compiler_flags() {
    let dir = case(include_str!("../../examples/arguments.byg"));
    for mode in ["interpret", "run"] {
        let r = invoke(dir.path(), &[mode, "--", "København 💙", "Aarhus"], 0);
        assert_eq!(r["result"]["value"], "København 💙");
        let r = invoke(dir.path(), &[mode, "--", "--help", "--json"], 0);
        assert_eq!(r["result"]["value"], "--json");
        invoke(dir.path(), &[mode, "--", "one"], 2);
        invoke(dir.path(), &[mode, "--", "one", "two", "three"], 2);
    }
    let out = Command::new(env!("CARGO_BIN_EXE_byg"))
        .current_dir(dir.path())
        .args(["interpret", "--", "--json", "Aarhus"])
        .output()
        .expect("text output");
    assert_eq!(out.stdout, b"--json\n");
    invoke(dir.path(), &["check", "--", "arg"], 2);
    let invalid = case("function main(n as Integer) returns Integer\n    return n");
    invoke(invalid.path(), &["check"], 1);
}

#[cfg(unix)]
#[test]
fn standalone_program_validates_utf8_and_arity_before_entry() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let d = case("function main(value as Text) returns Text\n    return value");
    invoke(d.path(), &["build", "--release"], 0);
    let exe = d.path().join(".byg/bin/main");
    for bytes in [
        &b""[..],
        b"ok",
        b"\x7f",
        b"\xc2\x80",
        b"\xe0\xa0\x80",
        b"\xed\x9f\xbf",
        b"\xf0\x90\x80\x80",
        b"\xf4\x8f\xbf\xbf",
        b"\x80",
        b"\xc0\x80",
        b"\xe0\x9f\x80",
        b"\xed\xa0\x80",
        b"\xf0\x8f\xbf\xbf",
        b"\xf4\x90\x80\x80",
        b"\xff",
        b"abc\xe2\x82",
    ] {
        let out = Command::new(&exe)
            .arg(OsStr::from_bytes(bytes))
            .output()
            .expect("execute");
        if std::str::from_utf8(bytes).is_ok() {
            assert!(out.status.success());
            assert_eq!(out.stdout, [bytes, b"\n"].concat());
        } else {
            assert_eq!(out.status.code(), Some(2));
            assert!(out.stdout.is_empty());
        }
    }
    assert_eq!(
        Command::new(&exe).output().expect("missing").status.code(),
        Some(2)
    );
}

#[test]
fn text_slices_preserve_utf8_and_do_not_read_past_the_end() {
    let source = r#"function part(text as Text) returns Text
    let middle = slice(text, 1, 7)
    require middle == "ø💙"
    require middle != text
    require byte_count(middle) == 6
    require slice(middle, 0, 0) == ""
    require slice(middle, 6, 6) == ""
    return slice(middle, 2, 6)

function main() returns Text
    return part("Aø💙Z")"#;
    let dir = case(source);
    for args in [&["interpret"][..], &["run"], &["run", "--release"]] {
        assert_eq!(invoke(dir.path(), args, 0)["result"]["value"], "💙");
    }
    for (start, end) in [(-1, 0), (0, 1), (1, 2), (2, 1), (0, 3)] {
        compare(
            &format!("function main() returns Text\n    return slice(\"ø\", {start}, {end})"),
            Err("BYG3005"),
        );
    }
}

#[test]
fn change_is_exclusive_and_take_requires_reinitialization() {
    compare(include_str!("../../examples/ownership.byg"), Ok(42));
    let helpers = "function consume(take value as Integer) returns Integer\n    return value\nfunction increment(change number as Integer, delta as Integer) returns Integer\n    set number = number + delta\n    return number\n";
    for (body, id) in [
        ("variable x = 1\n    return increment(x, 2)", "BYG2022"),
        ("let x = 1\n    return increment(change x, 2)", "BYG2020"),
        (
            "variable x = 1\n    return increment(change x, x)",
            "BYG2021",
        ),
        (
            "variable x = 1\n    return increment(change x, consume(take x))",
            "BYG2021",
        ),
        (
            "variable x = 1\n    let y = consume(take x)\n    return x",
            "BYG2020",
        ),
        (
            "variable x = 1\n    if true\n        let y = consume(take x)\n    return x",
            "BYG2020",
        ),
        (
            "variable x = 1\n    for i in [1, 2]\n        let y = consume(take x)\n    return 0",
            "BYG2020",
        ),
        (
            "variable x = 1\n    require increment(change x, 1) == 2\n    return x",
            "BYG2020",
        ),
        ("let x = \"abc\"\n    return byte_count(take x)", "BYG2022"),
    ] {
        let d = case(&format!(
            "{helpers}function main() returns Integer\n    {body}"
        ));
        assert_eq!(
            invoke(d.path(), &["check"], 1)["diagnostics"][0]["id"],
            id,
            "{body}"
        );
    }
    for param in ["value", "change value"] {
        let dir = case(&format!(
            "{helpers}function leak({param} as Integer) returns Integer\n    return consume(take value)"
        ));
        assert_eq!(
            invoke(dir.path(), &["check"], 1)["diagnostics"][0]["id"],
            "BYG2020"
        );
    }
    compare(
        &format!(
            "{helpers}function main() returns Integer\n    variable x = 40\n    for i in [1, 2]\n        let owned = consume(take x)\n        set x = owned + 1\n    if x < 42\n        return consume(take x)\n    return x"
        ),
        Ok(42),
    );
}

#[test]
fn change_forwards_storage_and_failures_preserve_completed_writes() {
    let source = "record Counter\n    n as Integer\nfunction advance(change counter as Counter) returns Integer\n    fails Conflict\n    set counter = Counter(n = counter.n + 1)\n    fail Conflict\nfunction forward(change current as Counter) returns Integer\n    fails Conflict\n    return advance(change current)\nfunction main() returns Integer\n    variable item = Counter(n = 41)\n    match attempt forward(change item)\n        Success(value)\n            return value\n        Conflict\n            return item.n";
    compare(source, Ok(42));
}

#[test]
fn ownership_is_part_of_the_incremental_signature() {
    let source = "function read_value(n as Integer) returns Integer\n    return n\nfunction main() returns Integer\n    let n = 1\n    return read_value(n)";
    let dir = case(source);
    invoke(dir.path(), &["check"], 0);
    for mode in ["take", "change"] {
        fs::write(
            dir.path().join("main.byg"),
            source.replace("n as Integer", &format!("{mode} n as Integer")),
        )
        .expect("edit");
        assert_eq!(
            invoke(dir.path(), &["check"], 1)["diagnostics"][0]["id"],
            "BYG2022"
        );
    }
}

const NESTED_WRITES: &str = r#"record Seat
    price as Integer
    label as Text

record Row
    seats as Array<Seat, 2>

function choose(change visits as Integer) returns Integer
    set visits = visits + 1
    return visits - 1

function update(change rows as Array<Row, 2>) returns Integer
    variable outer = 0
    variable inner = 0
    set rows[choose(change outer)].seats[choose(change inner)].price = 20
    require outer == 1 and inner == 1
    variable total = 0
    for i, seat in rows[0].seats
        set rows[0].seats[1].price = 0
        set rows[1].seats[i].price = seat.price + i
        set total = total + rows[1].seats[i].price
    return total

function main() returns Integer
    variable sample = Seat(price = 0, label = "A")
    set sample.price = 21
    variable rows = repeat(Row(seats = repeat(sample, 2)), 2)
    let before = rows
    let amount = update(change rows)
    variable visits = 0
    let original = before[choose(change visits)].seats[1].price
    require visits == 1 and original == 21
    require before[0].seats[0].price == 21 and before[0].seats[1].price == 21
    require rows[0].seats[0].price == 20 and rows[0].seats[1].price == 0
    require rows[1].seats[1].label == "A" and rows[1].seats[1].price == 22
    return amount
"#;

const FIELD_BOUNDS: &str = r#"record Row
    values as Array<Integer, 2>

function main() returns Integer
    variable rows = repeat(Row(values = [1, 2]), 2)
    set rows[0].values[2] = 1 / 0
    return 0
"#;

const FIELD_FAILURE: &str = r#"record Seat
    price as Integer

function price() returns Integer
    fails NotAvailable
    fail NotAvailable

function update(change seats as Array<Seat, 1>) returns Bool
    fails NotAvailable
    set seats[0].price = price()
    return true

function main() returns Integer
    variable seats = [Seat(price = 42)]
    match attempt update(change seats)
        Success(updated)
            return 0
        NotAvailable
            return seats[0].price
"#;

const BAD_WRITES: &[(&str, &str)] = &[
    ("set seat.price = false", "BYG2005"),
    ("set seat.missing = 2", "BYG2005"),
    ("set seat.price.amount = 2", "BYG2005"),
    ("set seat.price[0] = 1", "BYG2005"),
    ("let copy = seat\n    set copy.price = 0", "BYG2012"),
    (
        "let prev = consume(take seat)\n    set seat.price = 0",
        "BYG2020",
    ),
    ("set seat.price = consume(take seat)", "BYG2021"),
    ("set seat.price = change_price(change seat)", "BYG2021"),
    ("for i, i in [seat]\n        return 2", "BYG2004"),
    ("for seat, other in [seat]\n        return 1", "BYG2004"),
    (
        "for i, item in [seat]\n        set item.price = i",
        "BYG2012",
    ),
    ("for i, item in [seat]\n        set i = 0", "BYG2012"),
    (
        "for i, item in [seat]\n        let n = i\n    let late = i",
        "BYG2001",
    ),
];

fn invalid_write(statement: &str) -> String {
    format!(
        r#"record Seat
    price as Integer
function consume(take item as Seat) returns Integer
    return item.price
function change_price(change item as Seat) returns Integer
    set item.price = 2
    return item.price
function main() returns Integer
    variable seat = Seat(price = 1)
    {statement}
    return 0
"#
    )
}

#[test]
fn nested_writes_preserve_snapshots_and_check_paths_before_evaluating_values() {
    compare(NESTED_WRITES, Ok(42));
    compare(FIELD_FAILURE, Ok(42));
    compare(FIELD_BOUNDS, Err("BYG3005"));
    compare(
        &FIELD_BOUNDS.replace("rows[0].values[2]", "rows[-1].values[1 / 0]"),
        Err("BYG3005"),
    );
    for (statement, id) in BAD_WRITES {
        let d = case(&invalid_write(statement));
        assert_eq!(
            invoke(d.path(), &["check"], 1)["diagnostics"][0]["id"],
            *id,
            "{statement}"
        );
    }
}

#[test]
fn indexed_writes_are_checked_before_rhs_and_keep_snapshots() {
    compare(include_str!("../../examples/sort.byg"), Ok(42));
    compare(
        "function main() returns Integer\n    variable values = [20, 22]\n    let original = values\n    variable total = 0\n    for value in values\n        set values[1] = 100\n        set total = total + value\n    require original[1] == 22\n    return total",
        Ok(42),
    );
    for index in [-1, 2] {
        compare(
            &format!(
                "function main() returns Integer\n    variable numbers = [1, 2]\n    set numbers[{index}] = 1 / 0\n    return 0"
            ),
            Err("BYG3005"),
        );
    }
    for bad in [
        "let values = [1]\n    set values[0] = 2",
        "variable values = [1]\n    set values[0] = true",
        "variable values = [1]\n    set values[false] = 1",
        "variable values = 1\n    set values[0] = 2",
    ] {
        let d = case(&format!(
            "function main() returns Integer\n    {bad}\n    return 1"
        ));
        invoke(d.path(), &["check"], 1);
    }
}

#[test]
fn assignment_index_calls_invalidate_dependent_tests() {
    let source = "record Row\n    values as Array<Bool, 2>\nfunction offset() returns Integer\n    return 0\nfunction test_first() returns Bool\n    variable rows = [Row(values = [false, false])]\n    set rows[0].values[offset()] = true\n    return rows[0].values[0]";
    let d = case(source);
    invoke(d.path(), &["test", "--native"], 0);
    fs::write(
        d.path().join("main.byg"),
        source.replace("return 0", "return 1"),
    )
    .expect("edit");
    assert_eq!(
        invoke(d.path(), &["test"], 1)["diagnostics"][0]["id"],
        "BYG3003"
    );
}

#[test]
fn standard_modules_are_embedded_and_only_reachable_definitions_are_lowered() {
    let source = include_str!("../../examples/quantity.byg");
    let dir = case(source);
    let d = dir.path();
    invoke(d, &["fmt", "--check"], 0);
    for mode in ["interpret", "run"] {
        let r = invoke(d, &[mode, "--", "  3\t"], 0);
        assert_eq!(r["result"]["value"], 42);
        if mode == "run" {
            assert_eq!(
                r["result"]["codegen"]["compiled"],
                json!(["ascii_space", "main", "parse_integer", "trim_ascii"])
            );
        }
    }
    let failure = invoke(d, &["run", "--release", "--", "9223372036854775808"], 1);
    assert_eq!(failure["diagnostics"][0]["status"]["code"], 3);
    let info = invoke(d, &["inspect", "symbol", "parse_integer"], 0);
    assert_eq!(info["result"]["file"], "standard/numbers/numbers.byg");
    for (edit, expected) in [
        (
            source.replace("standard.text", "standard.unknown"),
            "BYG2017",
        ),
        (
            source.replace("standard.text", "standard.numbers"),
            "BYG1008",
        ),
        (source.replace("use standard.text\n", ""), "BYG2001"),
        (
            format!("{source}\nfunction clamp() returns Bool\n    return true"),
            "BYG1004",
        ),
    ] {
        fs::write(d.join("main.byg"), edit).expect("change imports");
        assert_eq!(invoke(d, &["check"], 1)["diagnostics"][0]["id"], expected);
    }
}

#[test]
fn changes_distinguish_implementations_contracts_and_transitive_effects() {
    let source = "function policy() returns Text\n    return \"first private value\"\nfunction title() returns Text\n    return policy()\nfunction test_policy() returns Bool\n    return title() != \"\"\nfunction test_unrelated() returns Bool\n    return true";
    let dir = case(source);
    let diff = |edit: &str| {
        fs::write(dir.path().join("after.byg"), edit).expect("after");
        invoke(dir.path(), &["changes", "main.byg", "after.byg"], 0)["result"].clone()
    };
    let unchanged = diff(&format!("# comment\n{source}"));
    assert_eq!(unchanged["changes"], json!([]));
    assert_eq!(unchanged["affectedTests"], json!([]));
    let r = diff(&source.replace("first private value", "second private value"));
    assert_eq!(r["changes"], json!([{"name":"policy","aspect":"body"}]));
    assert_eq!(r["affected"], json!(["policy", "test_policy", "title"]));
    assert_eq!(r["affectedTests"], json!(["test_policy"]));
    assert!(!r.to_string().contains("private value"));
    let changed = diff(&format!(
        "{source}\nfunction added() returns Bool\n    return true"
    ));
    assert_eq!(
        changed["changes"],
        json!([{"name":"added","aspect":"added"}])
    );
    let r = diff(&source.replace(
        "test_unrelated() returns Bool",
        "test_unrelated() returns Bool\n    fails InvalidInput",
    ));
    assert_eq!(r["review"], json!(["test_unrelated"]));
    assert_eq!(r["changes"][0]["aspect"], "signature");
    fs::write(
        dir.path().join("after.byg"),
        "function main() returns Bool\n    return 3",
    )
    .expect("invalid");
    invoke(dir.path(), &["changes", "main.byg", "after.byg"], 1);
    invoke(dir.path(), &["changes", "main.byg"], 2);
}

#[test]
fn changes_track_layouts_and_removed_definitions() {
    let source = "record Item\n    value as Integer\nfunction get(item as Item) returns Integer\n    return item.value\nfunction obsolete() returns Bool\n    return true";
    let d = case(source);
    fs::create_dir(d.path().join("after")).expect("after");
    fs::write(d.path().join("after/item.byg"),"record Item\n    flag as Bool\n    value as Integer\nfunction get(item as Item) returns Integer\n    return item.value").expect("after");
    let r = invoke(d.path(), &["changes", "main.byg", "after"], 0);
    assert_eq!(r["result"]["review"], json!(["Item", "obsolete"]));
    assert_eq!(r["result"]["affected"], json!(["get"]));
}

#[test]
fn diagnostics_keep_the_innermost_file_and_share_explain_guidance() {
    let dir = case("function main() returns Integer\n    return calculate()");
    let helper = dir.path().join("helper.byg");
    for (body, cmd, id) in [
        ("return true", "check", "BYG2005"),
        ("return 1 / 0", "interpret", "BYG3002"),
        ("return !", "check", "BYG1001"),
    ] {
        fs::write(
            &helper,
            format!("function calculate() returns Integer\n    {body}"),
        )
        .expect("edit helper");
        let result = invoke(dir.path(), &[cmd, "."], 1);
        let diagnostic = &result["diagnostics"][0];
        assert_eq!(diagnostic["id"], id);
        assert!(
            diagnostic["file"]
                .as_str()
                .expect("file")
                .ends_with("helper.byg")
        );
        assert_eq!(diagnostic["line"], 2);
        let explanation = invoke(dir.path(), &["explain", id], 0);
        assert_eq!(diagnostic["hint"], explanation["result"]["hint"]);
        assert!(diagnostic["hint"].is_string());
    }
    invoke(dir.path(), &["explain", "BYG9999"], 2);
}

#[test]
fn input_snapshot_is_bounded_and_tests_never_read_real_input() {
    let d = case(include_str!("../../examples/input.byg"));
    let dir = d.path();
    invoke(dir, &["fmt", "--check"], 0);
    let answer = invoke(dir, &["inspect", "effects", "main"], 0);
    assert_eq!(answer["result"]["answer"]["external"], json!(["input"]));
    for args in [&["interpret"][..], &["run"], &["run", "--release"]] {
        for bytes in [&b""[..], "æøå\n".as_bytes(), &vec![b'x'; 1 << 20]] {
            let result = invoke_with_input(dir, args, 0, input_file(bytes));
            assert_eq!(result["result"]["value"], bytes.len());
        }
        for bytes in [&b"a\0b"[..], b"\xf0\x90", &vec![b'x'; (1 << 20) + 1]] {
            let result = invoke_with_input(dir, args, 1, input_file(bytes));
            assert_eq!(result["diagnostics"][0]["id"], "BYG3009");
        }
    }
    for args in [&["test", "--native"][..], &["test"], &["test"]] {
        let run = invoke_with_input(dir, args, 0, input_file(b"not empty"));
        assert_eq!(run["result"]["passed"], json!(["test_empty_input"]));
    }
    let status = invoke(dir, &["cache", "status"], 0);
    assert_eq!(
        status["result"]["tests"]["wouldRun"]["test_empty_input"]["reason"],
        "INPUT_REQUIRED"
    );
}

const INVALID_INPUT_EFFECTS: &[&str] = &[
    "function main() returns Text\n    return read_input()",
    "function main() returns Text\n    needs input\n    return read_input(1)",
    "function main() returns Text\n    needs input, clock\n    return read_input()",
    "function main() returns Text\n    needs input, input\n    return read_input()",
    "function main() returns Text\n    needs input\n    ensure read_input() == result\n    return \"\"",
    "function main() returns Text\n    needs input\n    require read_input() == \"\"\n    return \"\"",
    "function main() returns Text\n    needs clock\n    return stream()\nfunction stream() returns Text\n    needs input\n    return read_input()",
    "function main() returns Text\n    match attempt stream()\n        Success(text)\n            return text\n        InvalidInput\n            return \"\"\nfunction stream() returns Text\n    needs input\n    fails InvalidInput\n    return read_input()",
    "function read_input() returns Text\n    return \"\"\nfunction main() returns Text\n    return read_input()",
];

#[test]
fn input_effect_is_transitive_and_part_of_the_cached_signature() {
    for source in INVALID_INPUT_EFFECTS {
        invoke(case(source).path(), &["check"], 1);
    }
    let pure = "function main() returns Text\n    return stream()\nfunction stream() returns Text\n    return \"\"";
    let d = case(pure);
    let dir = d.path();
    invoke(dir, &["check"], 0);
    let effect = pure.replace("return \"\"", "needs input\n    return read_input()");
    fs::write(dir.join("main.byg"), &effect).expect("effect");
    let result = invoke(dir, &["check"], 1);
    assert_eq!(result["diagnostics"][0]["id"], "BYG2026");
    fs::write(
        dir.join("main.byg"),
        effect.replace("return stream()", "needs clock, input\n    return stream()"),
    )
    .expect("caller");
    let answer = invoke(dir, &["inspect", "effects", "main"], 0);
    assert_eq!(
        answer["result"]["answer"]["external"],
        json!(["clock", "input"])
    );
    invoke(dir, &["docs"], 0);
    assert!(
        fs::read_to_string(dir.join(".byg/docs/main.md"))
            .expect("docs")
            .contains("needs clock, input")
    );
}

#[test]
fn clock_tests_freeze_time_and_only_reuse_pure_results() {
    let d = case(include_str!("../../examples/clock.byg"));
    invoke(d.path(), &["fmt", "--check"], 0);
    let native = invoke(d.path(), &["test", "--native"], 0);
    assert_eq!(
        native["result"]["passed"],
        json!(["test_duration", "test_expiry"])
    );
    let warm = invoke(d.path(), &["test"], 0);
    assert_eq!(warm["result"]["passed"], json!(["test_expiry"]));
    assert_eq!(warm["result"]["reused"], json!(["test_duration"]));
    let effect = invoke(d.path(), &["inspect", "effects", "expired"], 0);
    assert_eq!(effect["result"]["answer"]["external"], json!(["clock"]));
    invoke(d.path(), &["docs"], 0);
    assert!(
        fs::read_to_string(d.path().join(".byg/docs/main.md"))
            .expect("docs")
            .contains("needs clock")
    );
    let now = || {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system clock")
            .as_secs()
    };
    for args in [&["interpret"][..], &["run"], &["run", "--release"]] {
        let start = now();
        let value = invoke(d.path(), args, 0)["result"]["value"]
            .as_u64()
            .expect("timestamp");
        assert!((start..=now()).contains(&value));
    }
}

#[test]
fn clock_is_explicit_across_calls_and_cache_boundaries() {
    let source = "function current() returns Integer\n    return 0\nfunction main() returns Integer\n    return current()";
    let d = case(source);
    invoke(d.path(), &["check"], 0);
    invoke(d.path(), &["check"], 0);
    fs::write(
        d.path().join("main.byg"),
        source.replace("return 0", "needs clock\n    return unix_seconds()"),
    )
    .expect("add clock effect");
    assert_eq!(
        invoke(d.path(), &["check"], 1)["diagnostics"][0]["id"],
        "BYG2023"
    );
    for (body, id) in [
        ("return unix_seconds()", "BYG2023"),
        (
            "needs clock\n    require unix_seconds() > 0\n    return 1",
            "BYG2023",
        ),
        (
            "needs clock\n    ensure result < current()\n    return 0",
            "BYG2023",
        ),
        (
            "match attempt read_time()\n        Success(t)\n            return t\n        NotAvailable\n            return 0",
            "BYG2023",
        ),
        ("needs clock\n    return unix_seconds(1)", "BYG2001"),
        ("needs network\n    return 0", "BYG1003"),
    ] {
        let d = case(&format!(
            "function current() returns Integer\n    needs clock\n    return unix_seconds()\nfunction read_time() returns Integer\n    needs clock\n    fails NotAvailable\n    return current()\nfunction main() returns Integer\n    {body}"
        ));
        assert_eq!(
            invoke(d.path(), &["check"], 1)["diagnostics"][0]["id"],
            id,
            "{body}"
        );
    }
}

fn pricing_workspace() -> TempDir {
    let dir = tempfile::tempdir().expect("workspace");
    let d = dir.path();
    invoke(d, &["init"], 0);
    for (folder, source) in [
        (
            "packages/rates/base",
            "function price() returns Integer\n    return 14\nfunction test_base() returns Bool\n    return price() > 0",
        ),
        (
            "packages/fees",
            "use packages.rates.base\nfunction fee() returns Integer\n    return price() / 2",
        ),
        (
            "packages/tickets",
            "use packages.rates.base\nfunction subtotal() returns Integer\n    return price() * 2",
        ),
        (
            "services/orders",
            "use packages.fees\nuse packages.tickets\nfunction main() returns Integer\n    return subtotal() + fee()\nfunction test_total() returns Bool\n    return main() > 0\nfunction test_other() returns Bool\n    return true",
        ),
        (
            "services/display",
            "use packages.tickets\nfunction test_display() returns Bool\n    return subtotal() > 0",
        ),
        (
            "services/other",
            "function price() returns Integer\n    return 100\nfunction test_other() returns Bool\n    return price() == 100",
        ),
    ] {
        fs::create_dir_all(d.join(folder)).expect("create group");
        fs::write(d.join(folder).join("logic.byg"), source).expect("group source");
    }
    dir
}

#[test]
fn shared_packages_invalidate_only_dependent_behavior_and_native_objects() {
    let dir = pricing_workspace();
    let d = dir.path();
    let query = invoke(d, &["inspect", "affected", "packages.rates.base.price"], 0);
    assert_eq!(
        query["result"]["answer"]["tests"],
        json!([
            "packages/rates/base::test_base",
            "services/display::test_display",
            "services/orders::test_total"
        ])
    );
    assert_eq!(
        query["result"]["answer"]["paths"]["services/display::test_display"],
        json!([
            "packages/rates/base::price",
            "packages/tickets::subtotal",
            "services/display::test_display"
        ])
    );
    let orders = "services/orders";
    let suite = invoke(d, &["test", orders, "--native"], 0);
    assert_eq!(
        suite["result"]["passed"],
        json!(["test_other", "test_total"])
    );
    invoke(d, &["test"], 0);
    for args in [
        &["interpret", orders][..],
        &["run", orders],
        &["run", orders, "--release"],
    ] {
        assert_eq!(invoke(d, args, 0)["result"]["value"], 35);
    }
    let base = d.join("packages/rates/base/logic.byg");
    fs::write(
        &base,
        fs::read_to_string(&base)
            .expect("source")
            .replace("14", "16"),
    )
    .expect("change rate");
    let checked = invoke(d, &["check", orders], 0);
    assert_eq!(checked["result"]["checked"], json!(["price"]));
    let results = invoke(d, &["test"], 0);
    let groups = &results["result"]["groups"];
    assert_eq!(groups["./services/orders"]["passed"], json!(["test_total"]));
    assert_eq!(groups["./services/orders"]["reused"], json!(["test_other"]));
    assert_eq!(
        groups["./services/display"]["passed"],
        json!(["test_display"])
    );
    assert_eq!(groups["./services/other"]["passed"], json!([]));
    let run = invoke(d, &["run", orders], 0);
    assert_eq!(run["result"]["value"], 40);
    assert_eq!(run["result"]["codegen"]["compiled"], json!(["price"]));
}

#[test]
fn package_visibility_and_cycles_are_checked_on_warm_runs() {
    let dir = pricing_workspace();
    let d = dir.path();
    let target = d.join("packages/tickets/logic.byg");
    let service = d.join("services/orders/logic.byg");
    let src = fs::read_to_string(&service).expect("source");
    let check = || invoke(d, &["check", "services/orders"], 1)["diagnostics"][0]["id"].clone();
    invoke(d, &["check", "services/orders"], 0);
    fs::write(
        &target,
        "function subtotal() returns Integer\n    return price() * 2",
    )
    .expect("remove direct import");
    assert_eq!(check(), "BYG2025");
    fs::write(
        &target,
        "use packages.rates.base\nfunction subtotal() returns Integer\n    return main()",
    )
    .expect("illegal caller reference");
    assert_eq!(check(), "BYG2025");
    fs::write(
        &target,
        "use packages.rates.base\nfunction subtotal() returns Integer\n    return price() * 2",
    )
    .expect("restore");
    fs::write(&service,format!("use packages.rates.base\n{src}\nfunction test_use() returns Bool\n    return test_base()")).expect("private test");
    assert_eq!(check(), "BYG2001");
    fs::write(&service, format!("{src}\nrecord Amount\n    unit as Unit")).expect("private type");
    let base = d.join("packages/rates/base/logic.byg");
    fs::write(
        &base,
        "record Unit\n    code as Integer\nfunction price() returns Integer\n    return 14",
    )
    .expect("export type");
    assert_eq!(check(), "BYG2025");
    fs::write(
        &base,
        "use packages.tickets\nfunction price() returns Integer\n    return 14",
    )
    .expect("import cycle");
    assert_eq!(check(), "BYG2024");
    fs::write(&base, "function main() returns Integer\n    return 14").expect("invalid export");
    assert_eq!(check(), "BYG2025");
    fs::write(
        &base,
        "use packages.missing\nfunction price() returns Integer\n    return 14",
    )
    .expect("invalid import");
    assert_eq!(check(), "BYG2017");
}

#[test]
fn joins_preserve_utf8_slices_arrays_and_returned_text() {
    let source = r#"use standard.numbers
function render(words as Array<Text, 3>) returns Text
    return join(words)
function main() returns Text
    let text = render(["", slice("Øst", 0, 2), "🌱"])
    return join([slice(text, 0, byte_count(text)), " ", decimal(-9223372036854775808)])
"#;
    let d = case(source);
    for args in [&["interpret"][..], &["run"], &["run", "--release"]] {
        assert_eq!(
            invoke(d.path(), args, 0)["result"]["value"],
            "Ø🌱 -9223372036854775808"
        );
    }
    for expr in [
        "join([1, 2])",
        "join()",
        "join(1)",
        "join([\"a\"], [\"b\"])",
    ] {
        let d = case(&format!("function main() returns Text\n    return {expr}"));
        assert_eq!(
            invoke(d.path(), &["check"], 1)["diagnostics"][0]["id"],
            "BYG2001"
        );
    }
}

#[test]
fn joined_text_is_bounded_per_execution_and_per_native_test() {
    let body = r#"function grow(times as Integer) returns Integer
    variable text = "x"
    variable n = times
    while n > 0
        set text = join([text, text])
        set n = n - 1
    return byte_count(text)
"#;
    compare(
        &format!("{body}function main() returns Integer\n    return grow(22)"),
        Err("BYG3008"),
    );
    let tests = (0..3)
        .map(|i| {
            format!("function test_growth_{i}() returns Bool\n    return grow(21) == 2097152\n")
        })
        .collect::<String>();
    let d = case(&format!("{body}{tests}"));
    invoke(d.path(), &["test", "--native"], 0);
}

#[path = "conformance/admission.rs"]
mod admission;

#[path = "conformance/api.rs"]
mod api;

#[path = "conformance/emitter.rs"]
mod emitter;

#[path = "conformance/adjustments.rs"]
mod adjustments;

#[path = "conformance/lists.rs"]
mod lists;

#[test]
fn repeated_array_evaluates_once_with_checked_length() {
    compare(
        r#"function next(change current as Integer) returns Integer
    set current = current + 1
    return current
function main() returns Integer
    variable n = 0
    variable values = repeat(next(change n), 1024)
    set values[1] = 39
    require repeat(true, 1)[0]
    require join(repeat("ø", 2)) == "øø"
    return values[0] + values[1] + values[1023] + n
"#,
        Ok(42),
    );
    for args in [
        "false, 0",
        "42, 1025",
        "1, -1",
        "true, 1 + 1",
        "[1], 2",
        "1",
    ] {
        let d = case(&format!(
            "function main() returns Integer\n    return count(repeat({args}))"
        ));
        assert_eq!(
            invoke(d.path(), &["check"], 1)["diagnostics"][0]["id"],
            "BYG2001"
        );
    }
}

#[test]
fn preview_explains_misses_without_running_tests_or_warming_the_cache() {
    let source = "function rate() returns Integer\n    return 3\nfunction fee() returns Integer\n    return rate() * 2\nfunction test_price() returns Bool\n    return fee() == 6\nfunction test_extra() returns Bool\n    return true\nfunction test_time() returns Bool\n    needs clock\n    return unix_seconds() > 0";
    let dir = case(source);
    let d = dir.path();
    let preview = || invoke(d, &["cache", "status"], 0)["result"].clone();
    let cold = preview();
    assert_eq!(cold["hasBaseline"], false);
    assert_eq!(
        cold["tests"]["wouldRun"]["test_price"]["reason"],
        "NO_MATCHING_PASS"
    );
    assert!(!d.join(".cache").exists());
    assert_eq!(preview(), cold);
    invoke(d, &["test"], 0);
    let warm = preview();
    assert_eq!(warm["types"]["checked"], json!([]));
    assert_eq!(
        warm["tests"]["wouldReuse"],
        json!(["test_extra", "test_price"])
    );
    assert_eq!(
        warm["tests"]["wouldRun"]["test_time"]["reason"],
        "CLOCK_REQUIRED"
    );
    fs::write(d.join("main.byg"), source.replace("return 3", "return 4")).expect("change rate");
    let edit = preview();
    assert_eq!(edit["types"]["checked"], json!(["rate"]));
    assert_eq!(
        edit["tests"]["wouldRun"]["test_price"]["changedDefinitionInputs"],
        json!(["rate"])
    );
    assert_eq!(edit["tests"]["wouldReuse"], json!(["test_extra"]));
    assert_eq!(invoke(d, &["test"], 1)["diagnostics"][0]["id"], "BYG3003");
    let after = preview();
    assert_eq!(after["types"]["checked"], json!([]));
    assert_eq!(after["tests"], edit["tests"]);
    fs::write(d.join("main.byg"), source).expect("revert");
    assert_eq!(preview(), warm);
    invoke(d, &["cache"], 2);
    invoke(d, &["cache", "status", "--native"], 2);
}

#[test]
fn cache_preview_covers_workspace_groups_and_does_not_publish_test_results() {
    let dir = pricing_workspace();
    let d = dir.path();
    invoke(d, &["test"], 0);
    let base = d.join("packages/rates/base/logic.byg");
    fs::write(
        &base,
        fs::read_to_string(&base)
            .expect("source")
            .replace("14", "16"),
    )
    .expect("change rate");
    let preview = invoke(d, &["cache", "status"], 0);
    let orders = &preview["result"]["groups"]["./services/orders"];
    assert_eq!(
        orders["tests"]["wouldRun"]["test_total"]["changedDefinitionInputs"],
        json!(["price"])
    );
    let actual = invoke(d, &["test", "services/orders"], 0);
    assert_eq!(actual["result"]["reused"], orders["tests"]["wouldReuse"]);
    assert_eq!(actual["result"]["passed"], json!(["test_total"]));
}

#[test]
fn markdown_tracks_calls_contracts_and_failure_codes_without_literal_contents() {
    let source = r#"function hold(stock as Integer) returns Integer
    fails NotAvailable
    ensure result >= 0
    if stock == 0
        require false otherwise NotAvailable
    return stock - 1
function checkout() returns Integer
    fails NotAvailable
    let private_note = "private fixture"
    return hold(2)
function test_checkout() returns Bool
    fails NotAvailable
    return checkout() == 1
"#;
    let dir = case(source);
    let d = dir.path();
    invoke(d, &["docs"], 0);
    let out = d.join(".byg/docs/main.md");
    let page = fs::read_to_string(&out).expect("generated page");
    assert!(!page.contains("private fixture"));
    assert!(page.contains("Calls [`hold`](#hold)."));
    assert!(page.contains("Called by [`checkout`](#checkout)."));
    assert!(page.contains("Affected tests include [`test_checkout`](#test_checkout)."));
    assert!(page.contains("1 `require` and 1 `ensure`"));
    assert!(page.contains("| `NotAvailable` | `NOT_AVAILABLE` | 9 | 68 |"));
    assert_eq!(invoke(d, &["docs"], 0)["result"]["changed"], false);
    fs::write(
        d.join("main.byg"),
        source.replace("return hold(2)", "return 1"),
    )
    .expect("remove dependency");
    assert_eq!(
        invoke(d, &["docs", "--check"], 1)["diagnostics"][0]["id"],
        "BYG4005"
    );
    assert_eq!(fs::read_to_string(&out).expect("unchanged"), page);
    invoke(d, &["docs"], 0);
    let updated = fs::read_to_string(&out).expect("new page");
    assert!(!updated.contains("Called by [`checkout`]"));
    assert!(!updated.contains("Calls [`hold`]"));
    invoke(d, &["docs", "--check"], 0);
}

#[test]
fn closing_the_output_pipe_preserves_the_command_exit_status() {
    for (args, expected) in [
        (vec!["--help"], 0),
        (vec!["api", "--help", "--json"], 0),
        (vec!["api", "test", "--json"], 2),
    ] {
        let (reader, writer) = std::io::pipe().expect("pipe");
        drop(reader);
        let output = Command::new(env!("CARGO_BIN_EXE_byg"))
            .args(args)
            .stdout(writer)
            .output()
            .expect("run byg");
        assert_eq!(output.status.code(), Some(expected));
        assert!(output.stderr.is_empty(), "{output:?}");
    }
}
