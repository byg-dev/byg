//! Exercise one real transaction and two subsequent requests on the same
//! resource. Observe committed state independently of the scanner session.
use super::{
    MAX_RESPONSE, Method, Report, Wire, cluster::Cluster, mismatch, pair, postgres::unavailable,
    read, worker::Worker,
};
use crate::admission::Plan;
use crate::api::string;
use crate::failure::Failure;
use crate::model::Result;
use http_body_util::Full;
use hyper::body::Bytes;
use hyper::service::service_fn;
use hyper::{Request, Response};
use hyper_util::rt::TokioIo;
use prost_reflect::{DynamicMessage, Value};
use protox::prost::Message;
use serde_json::{Value as Json, json};
use std::time::Duration;
use tokio_postgres::Client;

pub(crate) struct Admission<'a> {
    pub report: &'a Report,
    pub rpc: &'a Method,
    pub input: &'a DynamicMessage,
    pub path: &'a str,
    pub body: &'a str,
    pub plan: &'a Plan,
}

impl Admission<'_> {
    pub fn verify(&self) -> Result<Json> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let mut cluster = Cluster::start()?;
        let result = runtime.block_on(async {
            let cancelled = async {
                while !crate::cancelled() {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            };
            tokio::select! {
                _ = cancelled => Err(unavailable()),
                result = tokio::time::timeout(Duration::from_secs(25), self.run(&mut cluster)) =>
                    result.map_err(|_| unavailable())?,
            }
        });
        cluster.stop()?;
        result
    }

    async fn seed(&self, db: &Client) -> Result<String> {
        db.batch_execute(&self.plan.sql())
            .await
            .map_err(|_| unavailable())?;
        db.batch_execute(
            "CREATE ROLE scanner_test LOGIN IN ROLE gate_client;
            INSERT INTO gate.scanner(uid, tenant_uid, login)
            VALUES (gen_random_uuid(), gen_random_uuid(), 'scanner_test');",
        )
        .await
        .map_err(|_| unavailable())?;
        // The compiler restricts this identifier to a single ASCII noun.
        // All user data is passed separately from the SQL text.
        let table = self.plan.binding.resource.to_ascii_lowercase();
        let name = string(self.input, "name");
        let (_, id) = name.split_once('/').ok_or_else(mismatch)?;
        let sql = format!(
            r#"INSERT INTO gate."{table}"(uid, tenant_uid, {table}_id)
            SELECT gen_random_uuid(), tenant_uid, $1 FROM gate.scanner
            RETURNING gen_random_uuid()::text"#
        );
        let token: String = db
            .query_one(&sql, &[&id])
            .await
            .map_err(|_| unavailable())?
            .try_get(0)
            .map_err(|_| unavailable())?;
        Ok(format!("Bearer {token}"))
    }

    async fn run(&self, cluster: &mut Cluster) -> Result<Json> {
        let observer = cluster.ready().await?;
        let db = &observer.client;
        let grant = self.seed(db).await?;
        let worker = Worker::open(
            self.report,
            self.rpc,
            cluster.socket(),
            "scanner_test",
            grant.clone(),
            self.plan,
        )
        .await?;
        let validate = self
            .input
            .get_field_by_name("validate_only")
            .and_then(|v| v.as_bool())
            .ok_or_else(mismatch)?;
        let identified = !string(self.input, "request_id").is_empty();
        let admitted = self.action(false)? == "Admit";
        let written = admitted && !validate;
        let mut original = None;
        let mut exchanges = Vec::new();
        for wire in [Wire::Rest, Wire::ConnectJson, Wire::ConnectProto] {
            let response = self.post(&worker, &grant, wire).await?;
            let saved = self.observe(db, written).await?;
            if !exchanges.is_empty() && saved != original {
                return Err(mismatch());
            }
            let replay = original.is_some() && identified;
            let action = if replay {
                "Replay"
            } else {
                self.action(original.is_some())?
            };
            let expected = match action {
                "Admit" | "Replay" => Ok(self.receipt(saved)?),
                reason => Err(Failure::from_name(reason)
                    .ok_or_else(mismatch)?
                    .diagnostic()),
            };
            let mut evidence = wire.verify(response, &expected)?;
            evidence["action"] = json!(if action == "Admit" && validate {
                "Validate"
            } else {
                action
            });
            exchanges.push(evidence);
            original = saved;
        }
        let count = u8::from(written);
        let evidence = json!({
            "mode":"loopback", "version":"HTTP/1.1", "exchanges":exchanges,
            "postgres":{"disposable":true,"receipts":count,"auditRecords":count,"outboxEvents":count}
        });
        if !admitted {
            let mut error = Failure::NotAvailable.diagnostic();
            error.transport = Some(Box::new(evidence));
            return Err(error);
        }
        Ok(evidence)
    }

    fn action(&self, used: bool) -> Result<&str> {
        self.plan
            .decisions
            .iter()
            .find(|row| row.used == used && row.request == "Fresh")
            .map(|row| row.action.as_str())
            .ok_or_else(mismatch)
    }

    // Read integer microseconds from another session instead of repeating
    // the provider's string formatting. Audit and outbox must match the receipt.
    async fn observe(&self, db: &Client, written: bool) -> Result<Option<i64>> {
        let id = string(self.input, "request_id");
        let row = db.query_one(
            "SELECT (SELECT count(*) FROM gate.admission),
                    (SELECT count(*) FROM gate.admission_audit),
                    (SELECT count(*) FROM gate.admission_outbox),
                    (SELECT (extract(epoch FROM a.admit_time) * 1000000)::bigint
                     FROM gate.admission a JOIN gate.scanner s ON s.uid = a.scanner_uid
                     WHERE s.login = 'scanner_test' AND a.request_id IS NOT DISTINCT FROM nullif($1::text, '')::uuid)",
            &[&id]).await.map_err(|_| unavailable())?;
        for i in 0..3 {
            if row.try_get::<_, i64>(i).map_err(|_| mismatch())? != i64::from(written) {
                return Err(mismatch());
            }
        }
        let time: Option<i64> = row.try_get(3).map_err(|_| mismatch())?;
        if time.is_some() != written {
            return Err(mismatch());
        }
        Ok(time)
    }

    fn receipt(&self, micros: Option<i64>) -> Result<DynamicMessage> {
        let message = |name| {
            self.report
                .pool
                .get_message_by_name(name)
                .map(DynamicMessage::new)
                .ok_or_else(mismatch)
        };
        let mut receipt = message(&self.rpc.output)?;
        if let Some(time) = micros {
            let mut timestamp = message("google.protobuf.Timestamp")?;
            timestamp
                .try_set_field_by_name("seconds", Value::I64(time.div_euclid(1_000_000)))
                .map_err(|_| mismatch())?;
            let nanos = (time.rem_euclid(1_000_000) * 1000) as i32;
            if nanos != 0 {
                timestamp
                    .try_set_field_by_name("nanos", Value::I32(nanos))
                    .map_err(|_| mismatch())?;
            }
            receipt
                .try_set_field_by_name("admit_time", Value::Message(timestamp))
                .map_err(|_| mismatch())?;
        }
        Ok(receipt)
    }

    async fn post(&self, worker: &Worker<'_>, grant: &str, wire: Wire) -> Result<Response<Bytes>> {
        let (server, client, host) = pair().await?;
        let (target, media, body) = match wire {
            Wire::Rest => (self.path, "application/json", self.body.as_bytes().to_vec()),
            Wire::ConnectJson => (
                self.rpc.connect_path.as_str(),
                "application/json",
                serde_json::to_vec(self.input).map_err(|_| mismatch())?,
            ),
            Wire::ConnectProto => (
                self.rpc.connect_path.as_str(),
                "application/proto",
                self.input.encode_to_vec(),
            ),
        };
        let mut builder = Request::post(target)
            .header("host", host)
            .header("authorization", grant)
            .header("content-type", media);
        if wire != Wire::Rest {
            builder = builder.header("connect-protocol-version", "1");
        }
        let request = builder
            .body(Full::new(Bytes::from(body)))
            .map_err(|_| mismatch())?;
        let service = service_fn(|request| async {
            worker
                .post(request)
                .await
                .map_err(|_| std::io::Error::other("admission test failed"))
        });
        let serve = async {
            hyper::server::conn::http1::Builder::new()
                .keep_alive(false)
                .serve_connection(TokioIo::new(server), service)
                .await
                .map_err(|_| super::unavailable())
        };
        let (mut sender, connection) = hyper::client::conn::http1::handshake(TokioIo::new(client))
            .await
            .map_err(|_| super::unavailable())?;
        let drive = async { connection.await.map_err(|_| super::unavailable()) };
        let send = async move {
            let response = sender
                .send_request(request)
                .await
                .map_err(|_| super::unavailable())?;
            let (parts, body) = response.into_parts();
            Ok(Response::from_parts(parts, read(body, MAX_RESPONSE).await?))
        };
        tokio::try_join!(serve, drive, send).map(|(_, _, response)| response)
    }
}
