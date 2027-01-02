//! An explicitly requested, short-lived test database. Never consume a DSN,
//! server address, data directory, role, or SQL script from the project.
use super::postgres::unavailable;
use crate::model::{Diagnostic, Result};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use tempfile::TempDir;

pub(super) struct Cluster {
    home: TempDir,
    bin: PathBuf,
    server: Option<Child>,
}

fn tools() -> Result<PathBuf> {
    let dir = if let Some(dir) = std::env::var_os("BYG_PG_BIN") {
        PathBuf::from(dir)
    } else {
        let output = Command::new("pg_config")
            .arg("--bindir")
            .output()
            .map_err(|_| unavailable())?;
        if !output.status.success() {
            return Err(unavailable());
        }
        PathBuf::from(
            std::str::from_utf8(&output.stdout)
                .map_err(|_| unavailable())?
                .trim(),
        )
    };
    if !dir.is_absolute()
        || ["initdb", "postgres", "pg_ctl"]
            .iter()
            .any(|name| !dir.join(name).is_file())
    {
        return Err(unavailable());
    }
    Ok(dir)
}

impl Cluster {
    pub fn start() -> Result<Self> {
        let bin = tools()?;
        let home = tempfile::Builder::new()
            .prefix("byg-api-")
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir_in("/tmp")
            .map_err(|_| unavailable())?;
        let mut cluster = Self {
            home,
            bin,
            server: None,
        };
        let mut init = cluster
            .command("initdb")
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
            .spawn()
            .map_err(|_| unavailable())?;
        let until = Instant::now() + Duration::from_secs(30);
        loop {
            if let Some(status) = init.try_wait().map_err(|_| unavailable())? {
                if !status.success() {
                    return Err(unavailable());
                }
                break;
            }
            if crate::cancelled() || Instant::now() >= until {
                let _ = init.kill();
                let _ = init.wait();
                return Err(unavailable());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let server = cluster
            .command("postgres")
            .args(["-D", "data", "-p", "5432", "-h", "", "-k"])
            .arg(cluster.socket())
            .args([
                "-c",
                "statement_timeout=5000",
                "-c",
                "idle_in_transaction_session_timeout=5000",
            ])
            .spawn()
            .map_err(|_| unavailable())?;
        cluster.server = Some(server);
        Ok(cluster)
    }

    pub fn socket(&self) -> &Path {
        self.home.path()
    }

    fn command(&self, tool: &str) -> Command {
        let mut cmd = Command::new(self.bin.join(tool));
        cmd.current_dir(self.socket())
            .env_clear()
            .env("HOME", self.socket())
            .env("LC_ALL", "C")
            .env("PATH", &self.bin)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        cmd
    }

    pub async fn ready(&mut self) -> Result<super::postgres::Session> {
        let until = Instant::now() + Duration::from_secs(8);
        while Instant::now() < until && !crate::cancelled() {
            if self
                .server
                .as_mut()
                .ok_or_else(unavailable)?
                .try_wait()?
                .is_some()
            {
                return Err(unavailable());
            }
            if self.socket().join(".s.PGSQL.5432").exists()
                && let Ok(session) = super::postgres::Session::open(self.socket(), "admin").await
            {
                return Ok(session);
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        Err(unavailable())
    }

    pub fn stop(&mut self) -> Result<()> {
        let Some(mut server) = self.server.take() else {
            return Ok(());
        };
        let stopped = self
            .command("pg_ctl")
            .args(["-D", "data", "-m", "fast", "-w", "-t", "5", "stop"])
            .status()
            .is_ok_and(|s| s.success());
        if !stopped {
            let _ = server.kill();
        }
        let status = server.wait().map_err(|_| unavailable())?;
        if !stopped || !status.success() {
            return Err(Diagnostic::new(
                "BYG9012",
                "the disposable PostgreSQL server did not stop cleanly",
            ));
        }
        Ok(())
    }
}

impl Drop for Cluster {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}
