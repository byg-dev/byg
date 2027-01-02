//! Native driver for the admission provider. Only a private Unix socket can
//! be supplied by the harness. No connection string or request selects a role.
use crate::api::string;
use crate::failure::Failure;
use crate::model::{Diagnostic, Result};
use prost_reflect::DynamicMessage;
use std::path::Path;
use std::time::Duration;
use tokio::sync::Mutex;
use tokio_postgres::{Client, Config, IsolationLevel, NoTls, Statement};

pub(super) fn unavailable() -> Diagnostic {
    Diagnostic::new("BYG9012", "could not run the disposable PostgreSQL test")
}

// Keep the driver task scoped to its session, including timeout paths.
pub(super) struct Session {
    pub client: Client,
    driver: tokio::task::JoinHandle<()>,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.driver.abort();
    }
}

impl Session {
    pub async fn open(socket: &Path, role: &str) -> Result<Self> {
        if !socket.is_absolute() {
            return Err(unavailable());
        }
        let (client, connection) = Config::new()
            .host_path(socket)
            .port(5432)
            .user(role)
            .dbname("postgres")
            .application_name("replica")
            .connect_timeout(Duration::from_secs(3))
            .connect(NoTls)
            .await
            .map_err(|_| unavailable())?;
        let driver = tokio::spawn(async move {
            // Callers observe any disconnect through the client. Never send
            // server diagnostics or connection parameters over HTTP.
            let _ = connection.await;
        });
        Ok(Self { client, driver })
    }
}

pub(super) struct Provider {
    session: Mutex<Session>,
    statement: Statement,
}

impl Provider {
    pub async fn open(socket: &Path, login: &str, function: &str) -> Result<Self> {
        // Only a compiler-checked identifier enters SQL. All request fields
        // travel as parameters, including the resource name and request ID.
        let noun = function
            .strip_prefix("gate.admit_")
            .ok_or_else(unavailable)?;
        if noun.is_empty() || noun.len() > 57 || !noun.bytes().all(|c| c.is_ascii_lowercase()) {
            return Err(unavailable());
        }
        let session = Session::open(socket, login).await?;
        let statement = session.client.prepare(&format!(
            r#"SELECT outcome::text, to_char(admit_time AT TIME ZONE 'UTC','YYYY-MM-DD"T"HH24:MI:SS.US"Z"')
               FROM {function}($1, $2, $3)"#
        )).await.map_err(|_| unavailable())?;
        Ok(Self {
            session: Mutex::new(session),
            statement,
        })
    }

    pub async fn admit(&self, input: &DynamicMessage) -> Result<Option<String>> {
        let name = string(input, "name");
        let id = string(input, "request_id");
        let id = (!id.is_empty()).then_some(id);
        let validate = input
            .get_field_by_name("validate_only")
            .and_then(|v| v.as_bool())
            .ok_or_else(super::mismatch)?;
        let failed = |_: tokio_postgres::Error| Failure::ServiceUnavailable.diagnostic();
        let mut session = self.session.lock().await;
        let tx = session
            .client
            .build_transaction()
            .isolation_level(IsolationLevel::ReadCommitted)
            .start()
            .await
            .map_err(failed)?;
        let row = tx
            .query_one(&self.statement, &[&name, &id, &validate])
            .await
            .map_err(failed)?;
        let decision: String = row.try_get(0).map_err(failed)?;
        let time: Option<String> = row.try_get(1).map_err(failed)?;
        if decision != "Admit" {
            tx.rollback().await.map_err(failed)?;
            return Err(Failure::from_name(&decision)
                .ok_or_else(super::mismatch)?
                .diagnostic());
        }
        if validate {
            // Even when checking an existing receipt, validation can never commit.
            tx.rollback().await.map_err(failed)?;
        } else {
            if time.is_none() {
                return Err(super::mismatch());
            }
            // Never retry an ambiguous commit. Only the caller has the intent
            // and request ID needed to replay an entire transaction.
            tx.commit().await.map_err(failed)?;
        }
        Ok(time)
    }
}
