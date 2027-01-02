//! Run each HTTP request in a separate test process. All sockets, scanner
//! grants and database roles belong exclusively to a disposable cluster.
#[path = "../../../tests/fixtures/admission.rs"]
mod contract;
#[path = "../../../tests/fixtures/postgres.rs"]
mod postgres;

use super::{MAX_REQUEST, Wire, interop::ticket, read};
use crate::api::{Report, admit, inspect};
use crate::failure::Failure;
use crate::{cli, precedence};
use http_body_util::Full;
use hyper::body::{Bytes, Incoming};
use hyper::service::service_fn;
use hyper::{Request, Response};
use hyper_util::rt::TokioIo;
use postgres::{Cluster, success};
use prost_reflect::DynamicMessage;
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};
use tokio::net::UnixListener;

const REST: &str = "/v1/tickets/a:admit";
const RPC: &str = "/byg.tickets.v1.TicketService/AdmitTicket";
const FIRST: &str = "a1000000-0000-4000-8000-000000000001";
const SECOND: &str = "b2000000-0000-4000-8000-000000000002";
const COUNTS: &str = "SELECT (SELECT count(*) FROM gate.admission), (SELECT count(*) FROM gate.admission_audit), (SELECT count(*) FROM gate.admission_outbox)";

fn fresh_plan(path: &str) -> crate::admission::Plan {
    let (program, _) = cli::admission_program(path).expect("policy");
    crate::check::analyze(&program, &crate::cache::Cache::disabled())
        .expect("verify")
        .admission
        .expect("decisions")
}

fn database(input: &DynamicMessage, login: &str, function: &str) -> String {
    // All values are bound by psql as quoted literals. The test process waits
    // for the database session to finish before sending any HTTP success.
    let mut child = Command::new("./psql-bin/psql")
        .args([
            "-XAtqw",
            "-v",
            "ON_ERROR_STOP=1",
            "-h",
            std::env::current_dir()
                .expect("private directory")
                .to_str()
                .expect("path"),
            "-U",
            login,
            "-d",
            "postgres",
        ])
        .arg("-v")
        .arg(format!(
            "operation={}",
            function.strip_prefix("gate.").expect("checked function")
        ))
        .arg("-v")
        .arg(format!("ticket={}", crate::api::string(input, "name")))
        .arg("-v")
        .arg(format!("id={}", crate::api::string(input, "request_id")))
        .arg("-v")
        .arg(format!(
            "validate={}",
            input
                .get_field_by_name("validate_only")
                .expect("field")
                .as_bool()
                .expect("bool")
        ))
        .env("PGAPPNAME", "replica")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("database");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(
            br#"
        SELECT outcome, to_char(admit_time AT TIME ZONE 'UTC','YYYY-MM-DD"T"HH24:MI:SS.US"Z"')
        FROM gate.:"operation"(:'ticket', nullif(:'id',''), :'validate'::boolean);
    "#,
        )
        .expect("query");
    success(child.wait_with_output().expect("query result"))
}

async fn handle(
    report: &Report,
    req: Request<Incoming>,
    grant: &str,
    login: &str,
    lose: bool,
) -> Response<Full<Bytes>> {
    let path = req.uri().to_string();
    let media = req
        .headers()
        .get("content-type")
        .and_then(|h| h.to_str().ok());
    let wire = match (path.as_str(), media) {
        (RPC, Some("application/proto")) => Wire::ConnectProto,
        (RPC, _) => Wire::ConnectJson,
        _ => Wire::Rest,
    };
    let fail = |reason| wire.failure(reason).expect("error body");
    let Some(token) = req.headers().get("authorization") else {
        return fail(Failure::NotAuthenticated);
    };
    if token != grant || req.headers().get_all("authorization").iter().count() != 1 {
        return fail(Failure::NotAuthorized);
    }
    if req.method() != hyper::Method::POST
        || req.headers().contains_key("content-encoding")
        || (wire != Wire::Rest
            && req
                .headers()
                .get("connect-protocol-version")
                .is_none_or(|v| v != "1"))
        || (wire != Wire::ConnectProto && media != Some("application/json"))
    {
        return fail(Failure::InvalidInput);
    }
    let Ok(bytes) = read(req.into_body(), MAX_REQUEST).await else {
        return fail(Failure::InvalidInput);
    };
    let binding = if wire == Wire::Rest {
        admit::bind(report, &path, &bytes)
    } else {
        admit::connect(report, &path, &bytes, wire == Wire::ConnectProto)
    };
    let (rpc, input) = match binding {
        Ok(bound) => bound,
        Err(error) => return wire.diagnostic(&error).expect("typed error"),
    };
    let plan = fresh_plan("policy.byg");
    let function = admit::provider(&plan, rpc).expect("provider");
    let row = database(&input, login, &function);
    let (outcome, time) = row.split_once('|').expect("receipt");
    if outcome != "Admit" {
        return fail(Failure::from_name(outcome).expect("typed rejection"));
    }
    if lose && !time.is_empty() {
        // This is a dedicated child. Terminate after commit, before writing
        // response headers, so a retry must recover from the shared database.
        std::process::exit(42);
    }
    let body = if time.is_empty() {
        json!({})
    } else {
        json!({"admitTime":time})
    };
    let desc = report
        .pool
        .get_message_by_name(&rpc.output)
        .expect("receipt type");
    let receipt = DynamicMessage::deserialize(desc, body).expect("receipt");
    wire.success(&receipt).expect("response")
}

async fn serve(socket: &str) {
    let config: Value = serde_json::from_reader(std::io::stdin()).expect("test grant");
    let grant = config["grant"].as_str().expect("grant");
    let login = config["login"].as_str().expect("login");
    assert!(matches!(login, "east" | "west" | "south"));
    let lose = config["lose"] == true;
    let report = inspect(Path::new("contracts")).expect("contract");
    assert!(report.findings.is_empty());
    let listener = UnixListener::bind(socket).expect("private socket");
    let (stream, _) = listener.accept().await.expect("accept");
    let service = service_fn(|request| async {
        Ok::<_, std::convert::Infallible>(handle(&report, request, grant, login, lose).await)
    });
    hyper::server::conn::http1::Builder::new()
        .keep_alive(false)
        .serve_connection(TokioIo::new(stream), service)
        .await
        .expect("serve");
}

struct Exchange {
    worker: Child,
    client: Child,
}

impl Exchange {
    fn start(db: &Cluster, login: &str, wire: Wire, path: &str, body: &[u8], lose: bool) -> Self {
        let home = db.home.path();
        let nonce = db.sql("admin", "SELECT gen_random_uuid()");
        let socket = format!("{nonce}.sock");
        // Grants are issued by the parent over a private pipe. No identity,
        // tenant, or database login is accepted from a request field.
        let grant = format!("Bearer {}", db.sql("admin", "SELECT gen_random_uuid()"));
        let mut worker = Command::new(std::env::current_exe().expect("test executable"))
            .args([
                "--ignored",
                "--nocapture",
                "--exact",
                "api::loopback::replica::postgres_admission_replicas",
            ])
            .current_dir(home)
            .env_clear()
            .env("HOME", home)
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("BYG_TEST_SOCKET", &socket)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .expect("replica");
        let role = if matches!(login, "missing" | "denied") {
            "east"
        } else {
            login
        };
        serde_json::to_writer(
            worker.stdin.take().expect("control pipe"),
            &json!({"login":role,"grant":grant,"lose":lose}),
        )
        .expect("grant");
        let end = Instant::now() + Duration::from_secs(8);
        while !home.join(&socket).exists() {
            assert!(
                worker.try_wait().expect("worker status").is_none() && Instant::now() < end,
                "replica startup"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        let mut client = Command::new("curl");
        client.current_dir(home).args([
            "--disable",
            "--noproxy",
            "*",
            "--silent",
            "--max-time",
            "15",
            "--http1.1",
            "--unix-socket",
            &socket,
            "-w",
            "\n%{http_code}",
            "--data-binary",
            "@-",
            "-H",
            if wire == Wire::ConnectProto {
                "Content-Type: application/proto"
            } else {
                "Content-Type: application/json"
            },
        ]);
        if wire != Wire::Rest {
            client.args(["-H", "Connect-Protocol-Version: 1"]);
        }
        if login != "missing" {
            let value = if login == "denied" {
                "Bearer rejected"
            } else {
                &grant
            };
            client.arg("-H").arg(format!("Authorization: {value}"));
        }
        let mut client = client
            .arg(format!("http://localhost{path}"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("curl");
        client
            .stdin
            .take()
            .expect("body")
            .write_all(body)
            .expect("request");
        Self { worker, client }
    }

    fn finish(mut self) -> Option<(u16, Vec<u8>)> {
        let Output { status, stdout, .. } = self.client.wait_with_output().expect("client");
        let worker = self.worker.wait().expect("worker");
        if worker.code() == Some(42) {
            assert!(!status.success());
            assert_eq!(stdout, b"\n000");
            return None;
        }
        assert!(worker.success() && status.success(), "{worker} {status}");
        let at = stdout.len() - 4;
        let code = std::str::from_utf8(&stdout[at + 1..])
            .expect("code")
            .parse()
            .expect("HTTP");
        Some((code, stdout[..at].to_vec()))
    }
}

fn post(db: &Cluster, login: &str, wire: Wire, path: &str, body: &[u8], expected: u16) -> Value {
    let (code, bytes) = Exchange::start(db, login, wire, path, body, false)
        .finish()
        .expect("response");
    assert_eq!(code, expected, "{}", String::from_utf8_lossy(&bytes));
    serde_json::from_slice(&bytes).expect("JSON")
}

#[test]
#[ignore = "requires local PostgreSQL tools, curl and an unprivileged user"]
fn postgres_admission_replicas() {
    precedence::initialize_for_tests();
    if let Ok(socket) = std::env::var("BYG_TEST_SOCKET") {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        runtime.block_on(async {
            tokio::time::timeout(Duration::from_secs(20), serve(&socket))
                .await
                .expect("deadline")
        });
        return;
    }
    let db = Cluster::start();
    let home = db.home.path();
    std::os::unix::fs::symlink(&db.bin, home.join("psql-bin")).expect("tools");
    let contracts = home.join("contracts/byg/tickets/v1");
    fs::create_dir_all(&contracts).expect("contract");
    fs::write(
        contracts.join("tickets.proto"),
        contract::contract(ticket::TICKETS),
    )
    .expect("schema");
    let policy = home.join("policy.byg");
    fs::write(
        &policy,
        include_str!("../../../../examples/admission/policy.byg"),
    )
    .expect("policy");
    let plan = fresh_plan(policy.to_str().expect("path"));
    assert_eq!(plan.binding.resource, "Ticket");
    db.sql("admin", &plan.sql());
    db.sql(
        "admin",
        include_str!("../../../../examples/admission/fixture.sql"),
    );

    assert_eq!(
        post(&db, "missing", Wire::Rest, REST, b"{", 401)["error"]["status"],
        "UNAUTHENTICATED"
    );
    assert_eq!(
        post(&db, "denied", Wire::ConnectJson, RPC, b"{", 403)["code"],
        "permission_denied"
    );
    assert_eq!(
        post(
            &db,
            "east",
            Wire::Rest,
            REST,
            br#"{"validateOnly":true}"#,
            200
        ),
        json!({})
    );
    assert_eq!(
        post(&db, "east", Wire::Rest, REST, br#"{"scanner":"west"}"#, 400)["error"]["details"][0]["reason"],
        "INVALID_INPUT"
    );
    assert_eq!(db.sql("admin", COUNTS), "0|0|0");
    let invalid = post(
        &db,
        "east",
        Wire::Rest,
        "/v1/tickets/INVALID:admit",
        b"{}",
        400,
    );
    assert_eq!(
        invalid["error"]["details"][1]["fieldViolations"][0]["field"],
        "name"
    );
    let invalid = post(
        &db,
        "west",
        Wire::ConnectJson,
        RPC,
        br#"{"name":"tickets/a","requestId":"invalid"}"#,
        400,
    );
    assert_eq!(invalid["details"][1]["type"], "google.rpc.BadRequest");
    for bad in [
        br#"{"name":"tickets/a","validateOnly":true,"validate_only":false}"#.as_slice(),
        br#"{"name":"tickets/b","name":"tickets/a"}"#,
        br#"{"name":"tickets/a","scanner":"east"}"#,
    ] {
        assert_eq!(
            post(&db, "west", Wire::ConnectJson, RPC, bad, 400)["code"],
            "invalid_argument"
        );
    }
    let duplicate = b"\x0a\x09tickets/a\x18\x01\x18\x00";
    assert_eq!(
        post(&db, "west", Wire::ConnectProto, RPC, duplicate, 400)["code"],
        "invalid_argument"
    );
    assert_eq!(db.sql("admin", COUNTS), "0|0|0");

    // Hold the row until both independent requests have reached PostgreSQL.
    let mut blocker = db.session("admin", "blocker").spawn().expect("blocker");
    writeln!(
        blocker.stdin.as_mut().expect("lock"),
        "BEGIN; SELECT uid FROM gate.ticket WHERE ticket_id='a' FOR UPDATE;"
    )
    .expect("lock");
    db.wait_for("application_name='blocker' AND state='idle in transaction'");
    let first = json!({"requestId":FIRST}).to_string();
    let second = json!({"name":"tickets/a","requestId":SECOND}).to_string();
    let a = Exchange::start(&db, "east", Wire::Rest, REST, first.as_bytes(), true);
    let b = Exchange::start(&db, "west", Wire::ConnectJson, RPC, second.as_bytes(), true);
    db.wait_for("application_name='replica' AND wait_event_type='Lock' GROUP BY application_name HAVING count(*)=2");
    writeln!(blocker.stdin.take().expect("release"), "ROLLBACK;").expect("unlock");
    success(blocker.wait_with_output().expect("unlock"));
    let (login, id, other, (code, bytes)) = match (a.finish(), b.finish()) {
        (None, Some(loser)) => ("east", FIRST, "west", loser),
        (Some(loser), None) => ("west", SECOND, "east", loser),
        _ => panic!("one commit and one rejection required"),
    };
    assert_eq!(code, 400);
    let failure: Value = serde_json::from_slice(&bytes).expect("failure");
    if login == "east" {
        assert_eq!(failure["code"], "failed_precondition");
    } else {
        assert_eq!(failure["error"]["status"], "FAILED_PRECONDITION");
    }
    let saved = db.sql("admin","SELECT to_char(admit_time AT TIME ZONE 'UTC','YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"') FROM gate.admission");
    let mut binary = b"\x0a\x09tickets/a\x12\x24".to_vec();
    binary.extend_from_slice(id.to_ascii_uppercase().as_bytes());
    let (status, response) = Exchange::start(&db, login, Wire::ConnectProto, RPC, &binary, false)
        .finish()
        .expect("replay");
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&response));
    let report = inspect(&home.join("contracts")).expect("inspect");
    let output = report
        .pool
        .get_message_by_name("byg.tickets.v1.AdmitTicketResponse")
        .expect("response");
    let message = DynamicMessage::decode(output.clone(), &response[..]).expect("decode");
    let receipt =
        DynamicMessage::deserialize(output, json!({"admitTime":saved})).expect("expected time");
    assert_eq!(message, receipt);
    let retry = json!({"requestId":id}).to_string();
    assert_eq!(
        post(&db, login, Wire::Rest, REST, retry.as_bytes(), 200),
        serde_json::to_value(receipt).expect("receipt")
    );
    assert_eq!(
        post(&db, other, Wire::Rest, REST, retry.as_bytes(), 400)["error"]["status"],
        "INVALID_ARGUMENT"
    );
    assert_eq!(db.sql("admin", COUNTS), "1|1|1");
}
