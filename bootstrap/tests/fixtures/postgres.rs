//! Disposable PostgreSQL cluster shared by SQL and HTTP conformance tests.
use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};
use tempfile::TempDir;

pub fn success(output: Output) -> String {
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

pub struct Cluster {
    pub home: TempDir,
    pub bin: PathBuf,
}

impl Cluster {
    pub fn start() -> Self {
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

        db
    }
    pub fn tool(&self, name: &str) -> Command {
        let mut command = Command::new(self.bin.join(name));
        command
            .current_dir(self.home.path())
            .env_clear()
            .env("HOME", self.home.path())
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("LC_ALL", "C");
        command
    }

    pub fn control(&self, action: &str) {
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

    pub fn session(&self, login: &str, label: &str) -> Command {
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

    pub fn execute(&self, login: &str, sql: &str) -> Output {
        let mut child = self.session(login, "query").spawn().expect("psql");
        writeln!(child.stdin.take().expect("input"), "{sql}").expect("write query");
        child.wait_with_output().expect("query")
    }

    pub fn sql(&self, login: &str, sql: &str) -> String {
        success(self.execute(login, sql))
    }

    pub fn wait_for(&self, condition: &str) {
        let until = Instant::now() + Duration::from_secs(8);
        let query = format!("SELECT EXISTS (SELECT FROM pg_stat_activity WHERE {condition});");
        while self.sql("admin", &query) != "t" {
            assert!(Instant::now() < until, "never observed {condition}");
            thread::sleep(Duration::from_millis(20));
        }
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
