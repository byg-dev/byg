use super::{case, compare, input_file, invoke, invoke_with_input};
use serde_json::json;
use std::fs;

pub(super) const EXAMPLE: &str = include_str!("../../../examples/lists.byg");

pub(super) const PHRASES: &str = r#"function add_one(change items as List of Integer, value as Integer) returns Integer
    add value plus 1 to items
    return count(items)

function main() returns Integer
    variable to is empty list of Integer
    empty is to
    is is add_one(change to, 40)
    equals is 2
    require is equals 1 and count(empty) equals 0
    require equals is above -1 and equals is below 3
    require equals is at least 1 plus 1 and equals is at most 2
    require "a" does not equal "b" and true equals true
    add to[0] plus count(to) to to
    require false or count(to) equals 2 and to[0] equals 41
    return to[1]
"#;

#[test]
fn phrases_preserve_precedence_and_leave_names_available() {
    compare(PHRASES, Ok(42));
    invoke(case(PHRASES).path(), &["fmt", "--check"], 0);
}

#[test]
fn formatter_upgrades_collections_without_changing_programs() {
    let before = r#"function names(items as Array<Text, 2>) returns List<Text>
    variable kept = List<Text>()
    set kept = append(kept, items[0])
    set kept = append(kept, join(["List<Text>()", " to "])) # Array<Text, 2>
    return kept

function test_names() returns Bool
    return join(names(["one", "two"])) equals "oneList<Text>() to "
"#;
    let after = r#"function names(items as Array of Text length 2) returns List of Text
    variable kept is empty list of Text
    add items[0] to kept
    add join(["List<Text>()", " to "]) to kept # Array<Text, 2>
    return kept

function test_names() returns Bool
    return join(names(["one", "two"])) equals "oneList<Text>() to "
"#;
    let d = case(before);
    let path = d.path().join("main.byg");
    let run = || invoke(d.path(), &["test"], 0)["result"].clone();
    assert_eq!(run()["passed"], json!(["test_names"]));
    invoke(d.path(), &["fmt", "--check"], 1);
    assert_eq!(fs::read_to_string(&path).expect("unchanged"), before);
    invoke(d.path(), &["fmt"], 0);
    assert_eq!(fs::read_to_string(&path).expect("formatted"), after);
    invoke(d.path(), &["fmt", "--check"], 0);
    assert_eq!(run()["reused"], json!(["test_names"]));
}

#[test]
fn read_variable_length_input_with_standard_text() {
    let d = case(include_str!("../../../examples/lines.byg"));
    invoke(d.path(), &["fmt", "--check"], 0);
    for args in [
        &["interpret", "--", "color"][..],
        &["run", "--", "color"],
        &["run", "--release", "--", "color"],
    ] {
        for (text, expected) in [
            ("", ""),
            ("blank\ncolor=red=blue\n", ""),
            ("color = blå\r\n\nfruit=lime\ncolor=green", "blå, green"),
        ] {
            let r = invoke_with_input(d.path(), args, 0, input_file(text.as_bytes()));
            assert_eq!(r["result"]["value"], expected);
        }
    }
    compare(
        "use standard.text\nfunction main() returns Integer\n    return count(split(\"a\", \"\"))",
        Err("BYG3001"),
    );
}

pub(super) const BRANCH: &str = r#"function build(amount as Integer) returns List<Integer>
    variable items = List<Integer>()
    while count(items) < amount
        set items = append(items, count(items))
    return items

function main() returns Integer
    let prefix = build(4097)
    let left = append(prefix, 17)
    let right = append(prefix, 25)
    variable snapshot = prefix
    for index, value in snapshot
        require index == value
        set snapshot = append(snapshot, value)
    require count(snapshot) == 8194
    require snapshot[8193] == 4096
    return left[4097] + right[4097]"#;

pub(super) const RECORDS: &str = r#"variant Entry
    Ready as Integer
    Waiting

record Queue
    entries as List<Entry>

function add(change queue as Queue, item as Entry) returns Integer
    set queue.entries = append(queue.entries, item)
    return count(queue.entries)

function checked(entries as List<Entry>) returns List<Entry>
    fails InvalidInput
    require count(entries) > 0 otherwise InvalidInput
    return entries

function main() returns Integer
    variable queue = Queue(entries = List<Entry>())
    let first = add(change queue, Entry.Waiting)
    let saved = queue
    let second = add(change queue, Entry.Ready(42))
    require count(saved.entries) == 1
    match attempt checked(queue.entries)
        Success(items)
            match items[1]
                Ready(value)
                    return value
                Waiting
                    return 0
        InvalidInput
            return -1"#;

pub(super) const TEXT: &str = r#"function main() returns Bool
    let empty = List<Text>()
    let one = append(empty, "ø")
    let two = append(one, "🌱")
    let branch = append(one, "x")
    let flags = append(append(List<Bool>(), false), true)
    return flags[1] and join(empty) == "" and join(two) == "ø🌱" and join(branch) == "øx""#;

// Each 1024-integer record takes 8192 bytes. Capacity grows 4, 8, ..., 512.
// The next allocation of 1024 elements alone would fill the entire region.
pub(super) const EXHAUSTION: &str = r#"record Block
    words as Array<Integer, 1024>

function main() returns Integer
    let item = Block(words = repeat(0, 1024))
    variable values = List<Block>()
    while count(values) < 513
        set values = append(values, item)
    return count(values)"#;

pub(super) const BOUNDS: &[&str] = &[
    "function main() returns Integer\n    return List<Integer>()[0]",
    "function main() returns Integer\n    return append(List<Integer>(), 1)[-1]",
    "function main() returns Integer\n    let old = append(List<Integer>(), 1)\n    let new = append(old, 2)\n    return old[1]",
];

pub(super) const INVALID: &[&str] = &[
    "function main() returns Integer\n    variable a = empty list of Integer\n    add true to a\n    return 0",
    "function main() returns Integer\n    let a = empty list of Text\n    add \"no\" to a\n    return 0",
    "function main() returns Integer\n    variable a = empty list of Text\n    add \"missing target\" to\n    return 0",
    "function main() returns Integer\n    variable a = 1\n    add 1 to a\n    return a",
    "function main() returns Integer\n    return count(empty list of List of Text)",
    "function main() returns Integer\n    return count(List of Text())",
    "function first(a as Array of Integer length 0) returns Integer\n    return 0",
    "function main() returns Bool\n    return 1 is at 2",
    "function main() returns Bool\n    return 1 is above true",
    "function size(change a as List of Integer) returns Integer\n    return count(a)\nfunction main() returns Integer\n    variable a = empty list of Integer\n    add size(change a) to a\n    return 0",
    "function main() returns List<Text>\n    return List<Text>()",
    "function main() returns Integer\n    return count(List<Missing>())",
    "function main() returns Integer\n    return count(List<List<Integer>>())",
    "function main() returns Integer\n    return count(List<Integer>(1))",
    "function main() returns Integer\n    return count(append(List<Integer>(), true))",
    "function main() returns Integer\n    return count(append([1], 2))",
    "function main() returns Integer\n    return count(append(List<Integer>()))",
    "function main() returns Integer\n    return List<Integer>()[false]",
    "function main() returns Text\n    return join(List<Bool>())",
    "function main() returns Bool\n    return List<Integer>() == List<Integer>()",
    "function main() returns Integer\n    variable a = append(List<Integer>(), 1)\n    set a[0] = 2\n    return a[0]",
    "record Node\n    children as List<Node>\nfunction main() returns Integer\n    return 0",
    "function n(a as List<Integer>) returns Integer\n    return count(a)\nfunction main() returns Integer\n    return n(List<Bool>())",
];

#[test]
fn lists_keep_snapshots_across_growth_calls_and_branches() {
    compare(BRANCH, Ok(42));
    compare(RECORDS, Ok(42));
    compare(TEXT, Ok(1));
    let d = case(EXAMPLE);
    invoke(d.path(), &["fmt", "--check"], 0);
    let run = invoke(d.path(), &["test", "--native"], 0);
    assert_eq!(
        run["result"]["passed"],
        json!(["test_empty", "test_iteration", "test_snapshots"])
    );
    for args in [&["interpret"][..], &["run"], &["run", "--release"]] {
        assert_eq!(invoke(d.path(), args, 0)["result"]["value"], "South");
    }
}

#[test]
fn lists_reject_incorrect_types_bounds_and_exhaustion() {
    for source in INVALID {
        invoke(case(source).path(), &["check"], 1);
    }
    for source in BOUNDS {
        compare(source, Err("BYG3005"));
    }
    compare(&EXHAUSTION.replace("513", "512"), Ok(512));
    compare(EXHAUSTION, Err("BYG3012"));
}

#[test]
fn list_constructors_track_layouts_even_when_the_signature_does_not() {
    let source = "record Item\n    id as Integer\nfunction test_empty() returns Bool\n    return count(List<Item>()) == 0";
    let d = case(source);
    let run = || invoke(d.path(), &["test"], 0)["result"].clone();
    assert_eq!(run()["passed"], json!(["test_empty"]));
    assert_eq!(run()["reused"], json!(["test_empty"]));
    fs::write(d.path().join("main.byg"), source.replace("Integer", "Text")).expect("edit layout");
    assert_eq!(run()["passed"], json!(["test_empty"]));
}
