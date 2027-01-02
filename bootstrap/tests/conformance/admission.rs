//! A finite Byg policy and its PostgreSQL adapter. No existing database is used.
use super::{case, invoke};
use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};
use tempfile::TempDir;

pub(super) const POLICY: &str = include_str!("../../../examples/admission/policy.byg");
pub(super) const EXPECTED: &str = "false,Fresh,Admit\nfalse,Retry,Conflict\nfalse,Changed,InvalidInput\n\
                       true,Fresh,AlreadyCompleted\ntrue,Retry,Replay\ntrue,Changed,InvalidInput";
const FIRST: &str = "a1000000-0000-4000-8000-000000000001";
const SECOND: &str = "b2000000-0000-4000-8000-000000000002";
const FIXTURE: &str = include_str!("../../../examples/admission/fixture.sql");

fn pass_policy() -> String {
    POLICY
        .replace("Ticket from tickets", "Pass from passes")
        .replace("decide", "verify_pass")
        .replace("AlreadyCompleted", "NotAvailable")
}

#[test]
fn admission_generation_tracks_checked_decisions_and_rejects_drift() {
    let dir = case(POLICY);
    let d = dir.path();
    let preview = invoke(d, &["postgres", ".", "--dry-run"], 0);
    let plan = &preview["result"]["admission"];
    assert_eq!(plan["resource"], "Ticket");
    assert_eq!(plan["collection"], "tickets");
    assert_eq!(plan["policy"], "decide");
    let rows = plan["decisions"].as_array().expect("six outcomes");
    let csv = rows
        .iter()
        .map(|row| {
            format!(
                "{},{},{}",
                row["used"],
                row["request"].as_str().expect("history"),
                row["action"].as_str().expect("action")
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(csv, EXPECTED);
    assert_eq!(preview["result"]["changed"], true);
    assert!(!d.join(".byg").exists());
    assert!(!d.join(".cache/byg").exists());
    let sql = d.join(".byg/postgres/main.sql");
    let check = ["postgres", ".", "--check"];
    assert_eq!(invoke(d, &check, 1)["diagnostics"][0]["id"], "BYG4005");
    assert!(!sql.exists());
    assert_eq!(invoke(d, &["postgres", "."], 0)["result"]["changed"], true);
    let original = fs::read_to_string(&sql).expect("generated SQL");
    assert!(!original.contains("{{"));
    assert!(original.contains("gate.admit_ticket"));
    assert_eq!(
        invoke(d, &check, 0)["result"]["admission"]["decisions"],
        plan["decisions"]
    );
    assert_eq!(
        invoke(d, &["postgres", "main.byg"], 0)["result"]["changed"],
        false
    );
    let doc = invoke(d, &["docs", "."], 0);
    let markdown = fs::read_to_string(d.join(doc["result"]["artifact"].as_str().expect("docs")))
        .expect("read docs");
    assert!(markdown.contains("| true | Retry | Replay |"));

    fs::write(
        d.join("main.byg"),
        POLICY.replace("AlreadyCompleted", "NotAvailable"),
    )
    .expect("change policy");
    assert_eq!(invoke(d, &check, 1)["diagnostics"][0]["id"], "BYG4005");
    invoke(d, &["docs", ".", "--check"], 1);
    assert_eq!(fs::read_to_string(&sql).expect("unchanged SQL"), original);
    let before = case(POLICY);
    let diff = invoke(
        d,
        &["changes", before.path().to_str().expect("path"), "."],
        0,
    );
    assert!(
        diff["result"]["review"]
            .as_array()
            .expect("review")
            .iter()
            .any(|name| name == "admit")
    );
    invoke(d, &["postgres", "."], 0);
    assert!(
        fs::read_to_string(&sql)
            .expect("edited SQL")
            .contains("(true, 'Fresh', 'NotAvailable')")
    );
    fs::remove_file(&sql).expect("remove generated SQL");
    std::os::unix::fs::symlink(d.join("main.byg"), &sql).expect("link");
    assert_eq!(
        invoke(d, &["postgres", "."], 1)["diagnostics"][0]["id"],
        "BYG4004"
    );
    invoke(d, &["postgres", ".", "--check", "--dry-run"], 2);
}

#[test]
fn admission_cache_follows_the_policy_and_all_reachable_helpers() {
    let policy = POLICY.replace("require used == false", "require can_enter(used)");
    let dir = case(&policy);
    let d = dir.path();
    let helpers = d.join("helpers.byg");
    let edit = |condition: &str, unrelated: i32| {
        fs::write(&helpers, format!(
            "function can_enter(used as Bool) returns Bool\n    return unused(used)\n\nfunction unused(used as Bool) returns Bool\n    return {condition}\n\nfunction price() returns Integer\n    return {unrelated}\n"
        )).expect("helpers");
    };
    let check = || invoke(d, &["check", "."], 0)["result"]["admission"].clone();
    let preview = || invoke(d, &["cache", "status", "."], 0)["result"]["admission"].clone();
    edit("used == false", 1);
    assert_eq!(preview()["reused"], false);
    assert_eq!(check()["reused"], false);
    assert_eq!(check()["reused"], true);
    edit("used == false", 2);
    assert_eq!(preview()["reused"], true);
    assert_eq!(
        invoke(d, &["postgres", "."], 0)["result"]["admission"]["reused"],
        true
    );

    let first = |path: &std::path::Path| {
        fs::read_dir(path)
            .expect("cache")
            .next()
            .expect("entry")
            .expect("read")
            .path()
    };
    let version = first(&d.join(".cache/byg/bootstrap"));
    let tables = version.join("admission");
    fs::write(first(&tables), b"truncated").expect("damage cached decisions");
    assert_eq!(preview()["reused"], false);
    assert_eq!(check()["reused"], false);
    assert_eq!(check()["reused"], true);

    // This indirect body edit changes no signatures. Replaying a previous
    // success here would allow the provider to ship an invalid decision.
    edit("true", 2);
    for _ in 0..2 {
        assert_eq!(
            invoke(d, &["postgres", ".", "--check"], 1)["diagnostics"][0]["id"],
            "BYG6003"
        );
    }
    assert_eq!(fs::read_dir(&tables).expect("cache").count(), 1);
    edit("used == false", 3);
    assert_eq!(check()["reused"], true);
    fs::write(
        d.join("main.byg"),
        policy.replace("Ticket from tickets", "Pass from passes"),
    )
    .expect("new binding");
    assert_eq!(check()["reused"], false);
    assert_eq!(check()["resource"], "Pass");
}

#[test]
fn admission_rejects_invalid_bindings_and_unsafe_decisions_before_codegen() {
    for (bad, expected) in [
        (POLICY.replace("from tickets", "from passes"), "BYG6001"),
        (
            POLICY.replace("Ticket from tickets", "Scanner from scanners"),
            "BYG6001",
        ),
        (POLICY.replace("using decide", "using absent"), "BYG6002"),
        (POLICY.replace("used as Bool", "used as Integer"), "BYG6002"),
        (
            POLICY.replace("    fails", "    needs clock\n    fails"),
            "BYG6002",
        ),
        (
            POLICY.replace("AlreadyCompleted", "ServiceUnavailable"),
            "BYG6002",
        ),
        (
            POLICY.replace("used as Bool", "change used as Bool"),
            "BYG6002",
        ),
        (
            format!("{POLICY}\nfunction main() returns Bool\n    return true\n"),
            "BYG6002",
        ),
        (
            POLICY.replace("return Admission.Replay", "return Admission.Admit"),
            "BYG6003",
        ),
        (
            POLICY.replace("fail InvalidInput", "return Admission.Replay"),
            "BYG6003",
        ),
        (
            POLICY.replace("require used == false", "require true"),
            "BYG6003",
        ),
    ] {
        let dir = case(&bad);
        for cmd in ["check", "postgres"] {
            let result = invoke(dir.path(), &[cmd, "."], 1);
            assert_eq!(result["diagnostics"][0]["id"], expected, "{result}");
            assert_eq!(result["diagnostics"][0]["line"], 1);
        }
        assert!(!dir.path().join(".byg/postgres").exists());
    }
}

#[test]
fn admission_binds_once_across_source_files() {
    let policy = pass_policy();
    let (entry, rules) = policy.split_once("\n\n").expect("declaration");
    let dir = case(&format!("{entry}\n"));
    let d = dir.path();
    fs::write(d.join("policy.byg"), rules).expect("rules");
    invoke(d, &["fmt", "main.byg", "--check"], 0);
    invoke(d, &["lint", "."], 0);
    let result = invoke(d, &["postgres", "."], 0);
    assert_eq!(result["result"]["admission"]["policy"], "verify_pass");
    fs::write(d.join("other.byg"), entry).expect("duplicate");
    assert_eq!(
        invoke(d, &["check", "."], 1)["diagnostics"][0]["id"],
        "BYG6001"
    );
}

#[test]
fn admission_decisions_cover_the_complete_state_space() {
    let dir = case(POLICY);
    for mode in [&["interpret"][..], &["run"], &["run", "--release"]] {
        assert_eq!(invoke(dir.path(), mode, 0)["result"]["value"], EXPECTED);
    }
    invoke(dir.path(), &["test", "--native"], 0);
}

fn success(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .expect("UTF-8")
        .trim_end()
        .to_owned()
}

struct Cluster {
    home: TempDir,
    bin: PathBuf,
}

impl Cluster {
    fn new() -> Self {
        Self::with_policy(POLICY, EXPECTED, FIXTURE)
    }

    fn with_policy(policy: &str, expected: &str, fixture: &str) -> Self {
        // Keep the private socket path below the macOS Unix socket limit.
        let home = tempfile::Builder::new()
            .prefix("byg-pg-")
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir_in("/tmp")
            .expect("private directory");
        let bin = std::env::var_os("BYG_PG_BIN")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(success(
                    Command::new("pg_config")
                        .arg("--bindir")
                        .output()
                        .expect("pg_config"),
                ))
            });
        let db = Self { home, bin };
        success(
            db.tool("initdb")
                .args([
                    "-D",
                    "data",
                    "-U",
                    "admin",
                    "--no-locale",
                    "-E",
                    "UTF8",
                    "--auth-local=trust",
                    "--auth-host=reject",
                ])
                .output()
                .expect("initdb"),
        );
        let mut config = fs::OpenOptions::new()
            .append(true)
            .open(db.home.path().join("data/postgresql.conf"))
            .expect("configuration");
        writeln!(
            config,
            "listen_addresses = ''\n\
                          unix_socket_directories = '{}'\n\
                          statement_timeout = '15s'\n\
                          idle_in_transaction_session_timeout = '30s'",
            db.home.path().display()
        )
        .expect("socket configuration");
        db.control("start");

        let source = case(policy);
        let native = invoke(source.path(), &["run", "--release"], 0);
        let csv = native["result"]["value"]
            .as_str()
            .expect("compiled decisions");
        assert_eq!(csv, expected);
        let generated = invoke(source.path(), &["postgres", "."], 0);
        let path = source
            .path()
            .join(generated["result"]["artifact"].as_str().expect("SQL path"));
        db.sql("admin", &fs::read_to_string(path).expect("generated SQL"));
        let actual = db.sql("admin", "SELECT used::text || ',' || request::text || ',' || action::text FROM gate.policy ORDER BY used, request");
        assert_eq!(actual, csv);
        db.sql("admin", fixture);
        db
    }

    fn tool(&self, name: &str) -> Command {
        let mut command = Command::new(self.bin.join(name));
        command
            .current_dir(self.home.path())
            .env_clear()
            .env("HOME", self.home.path())
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("LC_ALL", "C");
        command
    }

    fn control(&self, action: &str) {
        let result = self
            .tool("pg_ctl")
            .args([
                "-D",
                "data",
                "-w",
                "-t",
                "30",
                "-l",
                "postgres.log",
                "-m",
                "immediate",
                action,
            ])
            .output()
            .expect("pg_ctl");
        assert!(
            result.status.success(),
            "{result:?} {:?}",
            fs::read_to_string(self.home.path().join("postgres.log"))
        );
    }

    fn session(&self, login: &str, label: &str) -> Command {
        let mut command = self.tool("psql");
        command
            .args([
                "-XAtq",
                "-v",
                "ON_ERROR_STOP=1",
                "-U",
                login,
                "-d",
                "postgres",
                "-h",
            ])
            .arg(self.home.path())
            .env("PGAPPNAME", label)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }

    fn execute(&self, login: &str, sql: &str) -> Output {
        let mut child = self.session(login, "query").spawn().expect("psql");
        writeln!(child.stdin.take().expect("input"), "{sql}").expect("write query");
        child.wait_with_output().expect("query")
    }

    fn sql(&self, login: &str, sql: &str) -> String {
        success(self.execute(login, sql))
    }

    fn wait_for(&self, condition: &str) {
        let until = Instant::now() + Duration::from_secs(8);
        let query = format!("SELECT EXISTS (SELECT FROM pg_stat_activity WHERE {condition});");
        while self.sql("admin", &query) != "t" {
            assert!(Instant::now() < until, "never observed {condition}");
            thread::sleep(Duration::from_millis(20));
        }
    }

    fn hold(&self, query: &str) -> Child {
        let mut child = self.session("east", "winner").spawn().expect("winner");
        // Save the response in this client only. It never reaches the scanner.
        writeln!(
            child.stdin.as_mut().expect("input"),
            "BEGIN;\n{query} \\gset"
        )
        .expect("hold");
        self.wait_for("application_name = 'winner' AND state = 'idle in transaction' AND query LIKE 'SELECT%admit_ticket%'");
        child
    }

    fn contend(&self, login: &str, query: &str) -> Child {
        let child = self
            .session(login, "waiter")
            .arg("-c")
            .arg(query)
            .spawn()
            .expect("waiter");
        self.wait_for("application_name = 'waiter' AND wait_event_type = 'Lock' AND cardinality(pg_blocking_pids(pid)) > 0");
        child
    }

    fn lose_response(&self, mut child: Child) {
        writeln!(child.stdin.as_mut().expect("input"), "COMMIT;").expect("commit");
        self.wait_for("application_name = 'winner' AND state = 'idle' AND query LIKE 'COMMIT%'");
        child.kill().expect("lose response");
        let output = child.wait_with_output().expect("join winner");
        assert!(output.stdout.is_empty(), "{output:?}");
    }
}

impl Drop for Cluster {
    fn drop(&mut self) {
        if self.home.path().join("data/postmaster.pid").exists() {
            let _ = self
                .tool("pg_ctl")
                .args(["-D", "data", "-w", "-m", "fast", "stop"])
                .output();
        }
    }
}

// Only constant test fixture values reach these statements.
fn scan(ticket: &str, request: &str) -> String {
    format!("SELECT * FROM gate.admit_ticket('tickets/{ticket}', '{request}')")
}

#[test]
#[ignore = "requires local PostgreSQL server tools and an unprivileged user"]
fn postgres_admission_uses_the_declared_resource_and_rejection() {
    let db = Cluster::with_policy(
        &pass_policy(),
        &EXPECTED.replace("AlreadyCompleted", "NotAvailable"),
        &FIXTURE.replace("ticket", "pass"),
    );
    let call = "SELECT outcome FROM gate.admit_pass('passes/a')";
    assert_eq!(
        db.sql("east", "SELECT outcome FROM gate.admit_pass('tickets/a')"),
        "InvalidInput"
    );
    assert_eq!(db.sql("east", call), "Admit");
    assert_eq!(db.sql("west", call), "NotAvailable");
    assert_eq!(db.sql("admin", COUNTS), "1|1|1");
}

#[test]
#[ignore = "requires local PostgreSQL server tools and an unprivileged user"]
fn postgres_admission_survives_contention_and_lost_responses() {
    let db = Cluster::new();
    let first = scan("a", FIRST);
    assert_eq!(
        db.sql("visitor", "SELECT * FROM gate.admit_ticket('?', '?')"),
        "NotAuthorized|"
    );
    assert_eq!(
        db.sql("east", "SELECT * FROM gate.admit_ticket('?', '?')"),
        "InvalidInput|"
    );
    assert_eq!(db.sql("east", &scan("missing", FIRST)), "NotFound|");
    assert_eq!(
        db.sql(
            "east",
            &format!("SELECT * FROM gate.admit_ticket('tickets/a', '{FIRST}', true)")
        ),
        "Admit|"
    );
    assert_eq!(db.sql("admin", COUNTS), "0|0|0");
    assert_eq!(db.sql("east", &scan("a", "not-a-uuid")), "InvalidInput|");

    let winner = db.hold(&first);
    let waiter = db.contend("west", &scan("a", SECOND));
    assert!(
        db.sql("west", "SELECT * FROM gate.admit_ticket('tickets/b')")
            .starts_with("Admit|")
    );
    db.lose_response(winner);
    assert_eq!(
        success(waiter.wait_with_output().expect("competing scan")),
        "AlreadyCompleted|"
    );
    let timestamp = db.sql(
        "admin",
        &format!("SELECT admit_time FROM gate.admission WHERE request_id = '{FIRST}'"),
    );
    assert!(!timestamp.is_empty());
    db.control("stop");
    db.control("start");
    assert_eq!(db.sql("east", &first), format!("Admit|{timestamp}"));
    assert_eq!(
        db.sql("east", &scan("a", &FIRST.to_uppercase())),
        format!("Admit|{timestamp}")
    );
    assert_eq!(db.sql("west", &first), "InvalidInput|");
    assert_eq!(db.sql("east", &scan("c", FIRST)), "InvalidInput|");
    db.sql(
        "admin",
        "UPDATE gate.scanner SET enabled = false WHERE login = 'east'",
    );
    assert_eq!(db.sql("east", &first), "NotAuthorized|");
    assert_eq!(db.sql("south", &scan("b", FIRST)), "NotFound|");
    assert!(db.sql("south", &first).starts_with("Admit|"));
    assert_eq!(db.sql("admin", COUNTS), "3|3|3");
    assert_eq!(
        db.sql(
            "admin",
            "SELECT gate.project_admission(uid) FROM gate.admission_outbox"
        ),
        "t\nt\nt"
    );
    db.control("stop");
    db.control("start");
    assert_eq!(
        db.sql(
            "admin",
            "SELECT gate.project_admission(uid) FROM gate.admission_outbox"
        ),
        "f\nf\nf"
    );
    assert_eq!(
        db.sql("admin", "SELECT count(*) FROM gate.entrance_projection"),
        "3"
    );
}

const COUNTS: &str = "SELECT (SELECT count(*) FROM gate.admission),
    (SELECT count(*) FROM gate.admission_audit), (SELECT count(*) FROM gate.admission_outbox)";

#[test]
#[ignore = "requires local PostgreSQL server tools and an unprivileged user"]
fn postgres_admission_arbitrates_concurrent_retries_and_changed_intent() {
    let db = Cluster::new();
    let first = scan("a", FIRST);
    let winner = db.hold(&first);
    let retry = db.contend("east", &first);
    db.lose_response(winner);
    let replay = success(retry.wait_with_output().expect("concurrent retry"));
    assert!(replay.starts_with("Admit|"));
    assert_eq!(replay, db.sql("east", &first));

    let winner = db.hold(&scan("b", SECOND));
    let changed = db.contend("east", &scan("c", SECOND));
    db.lose_response(winner);
    assert_eq!(
        success(changed.wait_with_output().expect("changed intent")),
        "InvalidInput|"
    );
    assert_eq!(db.sql("admin", COUNTS), "2|2|2");
    let without_key = "SELECT * FROM gate.admit_ticket('tickets/c')";
    assert!(db.sql("east", without_key).starts_with("Admit|"));
    assert_eq!(db.sql("east", without_key), "AlreadyCompleted|");
}

#[test]
#[ignore = "requires local PostgreSQL server tools and an unprivileged user"]
fn postgres_admission_releases_a_ticket_after_a_crash_before_commit() {
    let db = Cluster::new();
    let mut abandoned = db.hold(&scan("a", FIRST));
    let waiter = db.contend("west", &scan("a", SECOND));
    assert_eq!(db.sql("admin", COUNTS), "0|0|0");
    abandoned.kill().expect("disconnect before commit");
    abandoned.wait().expect("join client");
    let result = success(waiter.wait_with_output().expect("waiting scanner"));
    assert!(result.starts_with("Admit|"));
    assert_eq!(result, db.sql("west", &scan("a", SECOND)));
    assert_eq!(db.sql("admin", COUNTS), "1|1|1");
}

#[test]
#[ignore = "requires local PostgreSQL server tools and an unprivileged user"]
fn postgres_admission_rolls_back_if_required_writes_fail() {
    let db = Cluster::new();
    let first = scan("a", FIRST);
    for relation in ["admission_audit", "admission_outbox"] {
        db.sql(
            "admin",
            &format!("ALTER TABLE gate.{relation} ADD CONSTRAINT injected_fault CHECK (false)"),
        );
        let failed = db.execute("east", &first);
        assert!(!failed.status.success());
        assert!(String::from_utf8_lossy(&failed.stderr).contains("injected_fault"));
        assert_eq!(db.sql("admin", COUNTS), "0|0|0");
        db.sql(
            "admin",
            &format!("ALTER TABLE gate.{relation} DROP CONSTRAINT injected_fault"),
        );
    }
    db.sql(
        "admin",
        "DELETE FROM gate.policy WHERE NOT used AND request = 'Fresh'",
    );
    assert!(!db.execute("east", &first).status.success());
    assert_eq!(db.sql("admin", COUNTS), "0|0|0");
    db.sql(
        "admin",
        "INSERT INTO gate.policy VALUES (false, 'Fresh', 'Admit')",
    );
    assert!(db.sql("east", &first).starts_with("Admit|"));
    assert_eq!(db.sql("admin", COUNTS), "1|1|1");
}
