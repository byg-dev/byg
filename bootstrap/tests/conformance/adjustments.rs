use super::{case, compare, invoke};
use std::fs;

pub(super) const COUNTERS: &str = r#"record Stock
    held as Integer

function choose(change visits as Integer) returns Integer
    increase visits by 1
    return 0

function release(change stock as Stock, amount as Integer) returns Integer
    require stock.held is at least amount
    remaining is stock.held minus amount
    decrease stock.held by amount
    require remaining equals stock.held
    return remaining

function main() returns Integer
    variable visits is 0
    variable rows is [Stock(held is 44)]
    saved is rows
    decrease rows[choose(change visits)].held by 1 plus 6 divided by 3
    require visits equals 1 and saved[0].held equals 44
    increase rows[0].held by 2 times 2
    variable stock is rows[0]
    amount is 2 plus 2 times 2 minus 3
    return release(change stock, amount)
"#;

pub(super) const OVERFLOW: &[&str] = &[
    "function main() returns Integer\n    variable n is 9223372036854775807\n    increase n by 1\n    return n",
    "function main() returns Integer\n    variable n is -9223372036854775808\n    decrease n by 1\n    return n",
];
pub(super) const BOUNDS: &str = "function main() returns Integer\n    variable counts is [1]\n    decrease counts[1] by 1 divided by 0\n    return 0";

pub(super) const INVALID: &[&str] = &[
    "function main() returns Integer\n    held is 2\n    decrease held by 1\n    return held",
    "function main() returns Integer\n    held is 2\n    held is 3\n    return held",
    "function main() returns Integer\n    variable held is 2\n    decrease held 1\n    return held",
    "function main() returns Integer\n    variable held is 2\n    increase held by true\n    return held",
    "function main() returns Bool\n    variable held is true\n    increase held by false\n    return held",
    "function main() returns Integer\n    variable held is empty list of Integer\n    decrease held[0] by 1\n    return 0",
    "function main() returns Integer\n    return 2 divided 1",
    "function f(change n as Integer) returns Integer\n    return n\nfunction main() returns Integer\n    variable n is 2\n    increase n by f(change n)\n    return n",
    "function f(take n as Integer) returns Integer\n    return n\nfunction main() returns Integer\n    variable n is 2\n    saved is f(take n)\n    increase n by 1\n    return saved",
];

#[test]
fn adjustments_resolve_the_target_once_and_check_before_writing() {
    compare(COUNTERS, Ok(42));
    invoke(case(COUNTERS).path(), &["fmt", "--check"], 0);
    for source in OVERFLOW {
        compare(source, Err("BYG3002"));
    }
    compare(BOUNDS, Err("BYG3005"));
    for source in INVALID {
        invoke(case(source).path(), &["check"], 1);
    }
}

#[test]
fn formatting_preserves_arithmetic_grouping_and_cached_behavior() {
    let before = r#"function test_adjustments() returns Bool
    variable held = 4
    let remaining = held - 1
    set held = held - remaining
    set held = held + (3 * 14)
    set held = held - 2 - 1
    return held == 40 and "held - 1" == "held - 1" # held - 1
"#;
    let after = r#"function test_adjustments() returns Bool
    variable held is 4
    remaining is held minus 1
    decrease held by remaining
    increase held by (3 times 14)
    set held to held minus 2 minus 1
    return held == 40 and "held - 1" == "held - 1" # held - 1
"#;
    let d = case(before);
    invoke(d.path(), &["test"], 0);
    invoke(d.path(), &["fmt"], 0);
    assert_eq!(
        fs::read_to_string(d.path().join("main.byg")).expect("formatted"),
        after
    );
    invoke(d.path(), &["fmt", "--check"], 0);
    let report = invoke(d.path(), &["test"], 0);
    assert_eq!(report["result"]["reused"][0], "test_adjustments");
}
