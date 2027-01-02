//! Independent HTTP client and fixed protoc vectors for the native adapters.
//! The private Unix socket keeps this test separate from the CLI's TCP client.
#[path = "../../../tests/fixtures/ticket.rs"]
pub(super) mod ticket;

use super::{Case, TIME_LIMIT};
use crate::api::{handler, inspect, request};
use crate::cache::Cache;
use crate::{check, native};
use hyper::service::service_fn;
use hyper_util::rt::TokioIo;
use prost_reflect::ReflectMessage;
use serde_json::{Value, json};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;
use std::time::Instant;
use tokio::net::UnixListener;

const RPC: &str = "/byg.tickets.v1.TicketService/GetTicket";

// With a single string field at tag 1 the request and response bytes coincide.
// Keep these independent of the descriptor-based codec under test.
const SEAT_4: &str = "\x0a\x0etickets/seat-4";
const SEAT_5: &str = "\x0a\x0etickets/seat-5";
const JSON_4: &str = r#"{"name":"tickets/seat-4"}"#;
const JSON_5: &str = r#"{"name":"tickets/seat-5"}"#;

async fn exchange(case: &Case<'_>, socket: &Path, post: Option<(&str, &str)>) -> (String, Vec<u8>) {
    let listener = UnixListener::bind(socket).expect("bind private socket");
    let mut curl = Command::new("curl");
    curl.args([
        "--disable",
        "--noproxy",
        "*",
        "--silent",
        "--show-error",
        "--http1.1",
        "--max-time",
        "8",
        "--write-out",
        "\n%{http_code} %{content_type}",
        "--unix-socket",
    ])
    .arg(socket);
    let path = if let Some((media, payload)) = post {
        curl.args([
            "-H",
            "Connect-Protocol-Version: 1",
            "-H",
            media,
            "--data-binary",
            payload,
        ]);
        if case.rpc.is_list() {
            "/byg.tickets.v1.TicketService/ListTickets"
        } else {
            RPC
        }
    } else {
        case.path
    };
    curl.arg(format!("http://localhost{path}"));
    let client = tokio::task::spawn_blocking(move || curl.output().expect("run curl"));
    let server = async {
        let (socket, _) = listener.accept().await.expect("accept");
        let deadline = Instant::now() + TIME_LIMIT;
        let service = service_fn(|request| async move {
            case.dispatch(request, deadline)
                .await
                .map_err(|e| std::io::Error::other(e.message))
        });
        hyper::server::conn::http1::Builder::new()
            .serve_connection(TokioIo::new(socket), service)
            .await
            .expect("serve native handler");
    };
    tokio::time::timeout(TIME_LIMIT, server)
        .await
        .expect("HTTP deadline");
    let output = client.await.expect("curl process");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    fs::remove_file(socket).expect("unlink");
    let split = output
        .stdout
        .iter()
        .rposition(|b| *b == b'\n')
        .expect("curl write-out");
    let status = std::str::from_utf8(&output.stdout[split + 1..]).expect("status");
    (status.to_owned(), output.stdout[..split].to_owned())
}

fn compile(
    path: &str,
    source_text: &str,
) -> (
    tempfile::TempDir,
    crate::api::Report,
    prost_reflect::MessageDescriptor,
) {
    crate::precedence::initialize_for_tests();
    // Use a short path within sockaddr_un's limit on both Apple and Linux.
    let dir = tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in("/tmp")
        .expect("private workspace");
    let root = dir.path();
    let schema = root.join("contracts/byg/tickets/v1");
    fs::create_dir_all(&schema).expect("contracts");
    fs::write(schema.join("tickets.proto"), ticket::TICKETS).expect("schema");
    let source = root.join("handler.byg");
    fs::write(&source, source_text).expect("handler");

    let report = inspect(&root.join("contracts")).expect("inspect");
    assert!(report.findings.is_empty());
    let (rpc, request) = request::bind(&report, path).expect("bind");
    let output = report
        .pool
        .get_message_by_name(&rpc.output)
        .expect("Ticket");
    let program =
        handler::program(&report, rpc, &source, &request.descriptor(), &output).expect("adapter");
    let cache = Cache::disabled();
    let graph = check::analyze(&program, &cache).expect("check");
    let executable = root.join("read");
    native::build(&program, &graph, &cache, &executable, "-O3").expect("compile");
    (dir, report, output)
}

#[tokio::test(flavor = "current_thread")]
async fn curl_observes_native_get_and_not_found_without_byg_client() {
    let (dir, report, output) = compile("/v1/tickets/seat-4", ticket::HANDLER);
    let executable = dir.path().join("read");
    let socket = dir.path().join("http.sock");

    for (path, json_body, binary, found) in [
        ("/v1/tickets/seat-4", JSON_4, SEAT_4, true),
        ("/v1/tickets/seat-5", JSON_5, SEAT_5, false),
    ] {
        let (rpc, input) = request::bind(&report, path).expect("bind");
        let case = Case {
            report: &report,
            rpc,
            path,
            input: &input,
            output: &output,
            executable: &executable,
        };
        let proto = Some(("Content-Type: application/proto", binary));
        for post in [
            None,
            Some(("Content-Type: application/json", json_body)),
            proto,
        ] {
            let (status, bytes) = exchange(&case, &socket, post).await;
            if found {
                if post == proto {
                    assert_eq!(status, "200 application/proto");
                    assert_eq!(bytes, SEAT_4.as_bytes());
                } else {
                    assert_eq!(status, "200 application/json");
                    assert_eq!(bytes, JSON_4.as_bytes());
                }
                continue;
            }
            assert_eq!(status, "404 application/json");
            let body: Value = serde_json::from_slice(&bytes).expect("JSON error");
            if post.is_some() {
                assert_eq!(body["code"], "not_found");
                assert_eq!(
                    body["details"],
                    json!([{
                        "type":"google.rpc.ErrorInfo",
                        "value":"CglOT1RfRk9VTkQSD3J1bnRpbWUuYnlnLmRldg"
                    }])
                );
            } else {
                let error = &body["error"];
                assert_eq!(error["code"], 404);
                assert_eq!(error["status"], "NOT_FOUND");
                assert_eq!(error["details"][0]["reason"], "NOT_FOUND");
                assert_eq!(error["details"][0]["domain"], "runtime.byg.dev");
            }
        }
    }
}

#[tokio::test(flavor = "current_thread")]
async fn curl_observes_list_pages_across_rest_and_both_connect_encodings() {
    for provider in [ticket::LIST, ticket::COLLECTION] {
        verify_pages(provider).await;
    }
}

async fn verify_pages(provider: &str) {
    let path = "/v1/tickets?pageSize=1";
    let (dir, report, output) = compile(path, provider);
    let executable = dir.path().join("read");
    let socket = dir.path().join("http.sock");
    let (rpc, input) = request::bind(&report, path).expect("first page");
    let first = Case {
        report: &report,
        rpc,
        path,
        input: &input,
        output: &output,
        executable: &executable,
    };
    let (status, bytes) = exchange(&first, &socket, None).await;
    assert_eq!(status, "200 application/json");
    let page: Value = serde_json::from_slice(&bytes).expect("REST page");
    assert_eq!(page["tickets"], json!([{"name":"tickets/seat-4"}]));
    let token = page["nextPageToken"].as_str().expect("next page");
    let next = format!("/v1/tickets?pageSize=2&pageToken={token}");
    let (_, input) = request::bind(&report, &next).expect("second page");
    let last = Case {
        path: &next,
        input: &input,
        ..first
    };
    let body = json!({"pageToken":token,"pageSize":2}).to_string();
    let (status, bytes) = exchange(
        &last,
        &socket,
        Some(("Content-Type: application/json", &body)),
    )
    .await;
    assert_eq!(status, "200 application/json");
    assert_eq!(
        serde_json::from_slice::<Value>(&bytes).expect("Connect page"),
        json!({"tickets":[{"name":"tickets/seat-5"},{"name":"tickets/seat-6"}]})
    );

    // Independent wire vector: field 1 = 2, field 2 = the opaque URL-safe string.
    assert!((1..128).contains(&token.len()));
    let body = format!("\x08\x02\x12{}{token}", char::from(token.len() as u8));
    let (status, bytes) = exchange(
        &last,
        &socket,
        Some(("Content-Type: application/proto", &body)),
    )
    .await;
    assert_eq!(status, "200 application/proto");
    // protoc --encode=byg.tickets.v1.ListTicketsResponse
    assert_eq!(
        bytes,
        b"\x0a\x10\x0a\x0etickets/seat-5\x0a\x10\x0a\x0etickets/seat-6"
    );
}
