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

        let source = case(POLICY);
        let native = invoke(source.path(), &["run", "--release"], 0);
        let csv = native["result"]["value"]
            .as_str()
            .expect("compiled decisions");
        assert_eq!(csv, EXPECTED);
        db.sql(
            "admin",
            include_str!("../../../examples/admission/provider.sql"),
        );
        db.sql(
            "admin",
            &format!("COPY gate.policy FROM STDIN WITH (FORMAT csv);\n{csv}\n\\.\n"),
        );
        db.sql(
            "admin",
            include_str!("../../../examples/admission/fixture.sql"),
        );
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
