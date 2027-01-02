//! Opt-in end-to-end measurements. Timing is informational. Work counts are assertions.
use serde_json::{Value, json};
use std::fmt::Write as _;
use std::fs;
use std::process::Command;
use std::time::Instant;

fn summary(mut times: Vec<u128>) -> Value {
    times.sort_unstable();
    let percentile = |p: usize| times[(p * times.len()).div_ceil(100) - 1];
    json!({"samples":times.len(),"p50_us":percentile(50),"p95_us":percentile(95),"p99_us":percentile(99)})
}

fn version(cmd: &str, args: &[&str]) -> String {
    let output = Command::new(cmd).args(args).output().expect("tool version");
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .next()
        .unwrap_or_default()
        .into()
}

#[test]
#[ignore = "run explicitly with cargo test --release --test measure -- --ignored --nocapture"]
fn edit_and_runtime() {
    const CASES: usize = 500;
    const SAMPLES: usize = 100;
    let tmp = tempfile::tempdir().expect("fixture");
    let dir = tmp.path();
    let source = dir.join("main.byg");
    let mut definitions = String::new();
    for i in 0..CASES {
        writeln!(definitions,"function fee_{i}() returns Integer\n    return {i}\nfunction test_fee_{i}() returns Bool\n    return fee_{i}() >= 0").expect("write fixture");
    }
    let edit = |fee: usize| {
        fs::write(
            &source,
            definitions.replacen("return 0\n", &format!("return {fee}\n"), 1),
        )
        .expect("edit")
    };
    let invoke = |args: &[&str]| {
        let start = Instant::now();
        let out = Command::new(env!("CARGO_BIN_EXE_byg"))
            .current_dir(dir)
            .env("HOME", dir)
            .env_remove("BYG_NO_CACHE")
            .arg("--json")
            .args(args)
            .output()
            .expect("Byg");
        let elapsed = start.elapsed().as_micros();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stdout)
        );
        let result: Value = serde_json::from_slice(&out.stdout).expect("result");
        (elapsed, result["result"].clone())
    };
    edit(0);
    let (cold, result) = invoke(&["check"]);
    assert_eq!(result["checked"].as_array().expect("cold").len(), CASES * 2);
    invoke(&["test"]);
    let mut warm = Vec::new();
    let mut changes = Vec::new();
    let mut tests = Vec::new();
    for i in 1..=SAMPLES {
        let (elapsed, r) = invoke(&["check"]);
        assert_eq!(r["checked"], json!([]));
        warm.push(elapsed);
        edit(i);
        let (elapsed, r) = invoke(&["check"]);
        assert_eq!(r["checked"], json!(["fee_0"]));
        changes.push(elapsed);
        // Use another fresh edit, so test timing includes the changed type check.
        edit(i + SAMPLES);
        let (elapsed, r) = invoke(&["test"]);
        assert_eq!(r["passed"], json!(["test_fee_0"]));
        assert_eq!(r["reused"].as_array().expect("cached").len(), CASES - 1);
        tests.push(elapsed);
    }
    fs::write(source,"function main() returns Integer\n    variable n = 1\n    variable sum = 0\n    while n <= 10000000\n        set sum = sum + n\n        set n = n + 1\n    return sum").expect("workload");
    let (build, _) = invoke(&["build", "--release"]);
    let mut runs = Vec::new();
    for _ in 0..SAMPLES {
        let start = Instant::now();
        let out = Command::new(dir.join(".byg/bin/main"))
            .output()
            .expect("native");
        runs.push(start.elapsed().as_micros());
        assert!(out.status.success());
        assert_eq!(out.stdout, b"50000005000000\n");
    }
    println!(
        "{}",
        json!({
            "revision":version("git",&["rev-parse","HEAD"]),
            "rust":version("rustc",&["--version"]),"clang":version("clang",&["--version"]),
            "os":std::env::consts::OS,"arch":std::env::consts::ARCH,"debug_assertions":cfg!(debug_assertions),
            "functions":CASES*2,"tests":CASES,"cold_check_us":cold,"warm_check":summary(warm),
            "body_edit_check":summary(changes),"body_edit_test":summary(tests),
            "release_build_us":build,"native_sum_including_process_startup":summary(runs)
        })
    );
}

#[test]
#[ignore = "run explicitly with cargo test --release --test measure -- --ignored --nocapture"]
fn shared_pricing_package() {
    const SERVICES: usize = 32;
    const FUNCTIONS: usize = 200;
    let tmp = tempfile::tempdir().expect("workspace");
    let dir = tmp.path();
    let invoke = |command: &str| {
        let start = Instant::now();
        let out = Command::new(env!("CARGO_BIN_EXE_byg"))
            .current_dir(dir)
            .env("HOME", dir)
            .env_remove("BYG_NO_CACHE")
            .args([command, "--json"])
            .output()
            .expect("Byg");
        let elapsed = start.elapsed().as_micros();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stdout)
        );
        let result: Value = serde_json::from_slice(&out.stdout).expect("result");
        (elapsed, result)
    };
    fs::write(
        dir.join("byg.toml"),
        "[project]\nname=\"fanout\"\nversion=\"1\"\n",
    )
    .expect("manifest");
    invoke("lock");
    fs::create_dir_all(dir.join("packages/pricing")).expect("pricing directory");
    let mut pricing = String::new();
    for i in 1..=FUNCTIONS {
        writeln!(pricing,"function fee_{i}(n as Integer) returns Integer\n    require n >= 0\n    return n + {i}\n").expect("function");
    }
    let file = dir.join("packages/pricing/fees.byg");
    fs::write(&file, &pricing).expect("pricing");
    for i in 1..=SERVICES {
        let service = dir.join(format!("services/shop_{i}"));
        fs::create_dir_all(&service).expect("service");
        fs::write(service.join("check.byg"),format!("use packages.pricing\nuse standard.numbers\n\nfunction test_shop_{i}() returns Bool\n    return maximum(fee_{i}(0), 0) == {i}\n")).expect("test");
    }
    let run = |expected: usize| {
        let (elapsed, report) = invoke("test");
        let groups = report["result"]["groups"]
            .as_object()
            .expect("tests by service");
        assert_eq!(groups.len(), SERVICES);
        let count = |key: &str| {
            groups
                .values()
                .map(|g| g[key].as_array().expect("test list").len())
                .sum::<usize>()
        };
        assert_eq!(count("passed"), expected);
        assert_eq!(count("reused"), SERVICES - expected);
        if expected == 1 {
            let (service, group) = groups
                .iter()
                .find(|(_, group)| group["passed"] != json!([]))
                .expect("one affected service");
            assert_eq!(service.trim_start_matches("./"), "services/shop_1");
            assert_eq!(group["passed"], json!(["test_shop_1"]));
        }
        elapsed
    };
    let cold = run(SERVICES);
    let warm = (0..20).map(|_| run(0)).collect();
    fs::write(
        &file,
        pricing.replacen("return n + 1\n", "return 1 + n\n", 1),
    )
    .expect("edit");
    let changed = run(1);
    println!(
        "{}",
        json!({
            "revision":version("git",&["rev-parse","HEAD"]),
            "rust":version("rustc",&["--version"]),"os":std::env::consts::OS,"arch":std::env::consts::ARCH,
            "services":SERVICES,"sharedFunctions":FUNCTIONS,"coldTestUs":cold,
            "warmTest":summary(warm),"singleEditTestUs":changed
        })
    );
}
