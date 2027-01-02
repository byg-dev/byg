//! Protobuf fixtures exercise the incomplete-evidence gate. None is a published API.
use super::invoke;
use serde_json::json;
use std::fs;
use std::path::Path;
use tempfile::TempDir;

#[path = "../fixtures/ticket.rs"]
mod ticket;
use ticket::TICKETS;
pub(super) use ticket::{COLLECTION, HANDLER, LIST};

const FILE: &str = "contracts/byg/tickets/v1/tickets.proto";

fn fixture() -> TempDir {
    let dir = tempfile::tempdir().expect("workspace");
    fs::create_dir_all(dir.path().join("contracts/byg/tickets/v1")).expect("contract directory");
    fs::write(dir.path().join(FILE), TICKETS).expect("contract");
    dir
}

#[test]
fn descriptors_preserve_options_and_cannot_authorize_builds() {
    let dir = fixture();
    let d = dir.path();
    let inspect = || invoke(d, &["api", "inspect", "contracts"], 0)["result"].clone();
    let report = inspect();
    assert_eq!(report, inspect());
    assert_eq!(report["findings"], json!([]));
    assert_eq!(report["conformance"], "incomplete");
    assert_eq!(
        report["methods"][0]["http"][0]["path"],
        "/v1/{name=tickets/*}"
    );
    assert_eq!(report["methods"][0]["signatures"], json!(["name"]));
    assert_eq!(
        report["methods"][1]["input"],
        "byg.tickets.v1.ListTicketsRequest"
    );
    assert_eq!(
        report["messages"][0]["fields"][0]["resourceReference"],
        "tickets.byg.dev/Ticket"
    );
    assert_eq!(
        report["messages"][3]["resource"]["patterns"],
        json!(["tickets/{ticket}"])
    );
    assert_eq!(
        invoke(d, &["api", "check", "contracts"], 1)["diagnostics"][0]["id"],
        "BYG5001"
    );

    fs::write(
        d.join("byg.toml"),
        "[project]\nname='tickets'\nversion='1'\n",
    )
    .expect("manifest");
    fs::write(
        d.join("main.byg"),
        "function main() returns Integer\n    return 42",
    )
    .expect("program");
    invoke(d, &["lock"], 0);
    for cmd in ["check", "build", "lint", "test"] {
        assert_eq!(
            invoke(d, &[cmd, "main.byg"], 1)["diagnostics"][0]["id"],
            "BYG5001"
        );
    }
    assert!(!d.join(".byg/bin/main").exists());
    fs::write(d.join(FILE), TICKETS.replace("REQUIRED", "OPTIONAL")).expect("edit");
    assert_eq!(invoke(d, &["check"], 1)["diagnostics"][0]["id"], "BYG5203");
}

#[test]
fn inspect_reports_concrete_violations_at_their_sources() {
    let dir = fixture();
    let d = dir.path();
    for (before, after, code) in [
        ("REQUIRED", "OPTIONAL", "BYG5203"),
        ("IDENTIFIER", "OPTIONAL", "BYG5122"),
        ("tickets/{ticket}", "tickets/{ticket_id}", "BYG5123"),
        (
            "get: \"/v1/{name=tickets/*}\"",
            "post: \"/v1/{name=tickets/*}\"",
            "BYG5131",
        ),
        ("get: \"/v1/tickets\"", "get: \"/v2/tickets\"", "BYG5185"),
        ("int32 page_size", "int64 page_size", "BYG5158"),
        ("string next_page_token", "string next_token", "BYG5158"),
        ("repeated Ticket tickets", "Ticket tickets", "BYG5158"),
        ("get: \"/v1/tickets\"", "get: \"/v1/other\"", "BYG5132"),
        (
            "option (google.api.method_signature)",
            "// option (google.api.method_signature)",
            "BYG5131",
        ),
        (
            "option (google.api.http) = {\n      get: \"/v1/tickets\"\n    };",
            "// option (google.api.http) = { get: \"/v1/tickets\" };",
            "BYG5127",
        ),
    ] {
        let changed = TICKETS.replace(before, after);
        assert_ne!(changed, TICKETS);
        fs::write(d.join(FILE), changed).expect("edit");
        let failure = invoke(d, &["api", "check", "contracts"], 1);
        let all = failure["diagnostics"].as_array().expect("violations");
        let error = all
            .iter()
            .find(|e| e["id"] == code)
            .unwrap_or_else(|| panic!("{before}: {failure}"));
        assert_eq!(error["file"], FILE);
        assert!(error["line"].as_u64().expect("line") > 0);
        assert!(error["column"].as_u64().expect("column") > 0);
        assert!(error["hint"].is_string());
    }
}

#[test]
fn request_matches_protoc_and_validates_resource_paths() {
    let dir = fixture();
    let d = dir.path();
    let run = |path: &str, status| invoke(d, &["api", "request", "contracts", path], status);
    let response = run("/v1/tickets/seat-4", 0);
    let binding = &response["result"]["handler"];
    assert_eq!(
        binding["signature"],
        "function get_ticket(request as GetTicketRequest) returns Ticket"
    );
    assert_eq!(
        binding["records"],
        "record GetTicketRequest\n    name as Text\n\nrecord Ticket\n    name as Text\n"
    );
    let connect = &response["result"]["connect"];
    assert_eq!(connect["path"], "/byg.tickets.v1.TicketService/GetTicket");
    assert_eq!(connect["headers"]["connect-protocol-version"], "1");
    // protoc --encode=byg.tickets.v1.GetTicketRequest, name: "tickets/seat-4"
    assert_eq!(connect["bodyHex"], "0a0e7469636b6574732f736561742d34");
    for invalid in [
        "/v2/tickets/seat-4",
        "/v1/tickets/",
        "/v1/tickets/A",
        "/v1/tickets/a/b",
        "/v1/tickets/a%2Fb",
        "/v1/tickets/seat?x=y",
    ] {
        assert_eq!(run(invalid, 1)["diagnostics"][0]["id"], "BYG5003");
    }
    fs::write(
        d.join(FILE),
        TICKETS.replace("string name = 1 [\n", "string name = 7 [\n"),
    )
    .expect("renumber");
    assert_eq!(
        run("/v1/tickets/seat-4", 0)["result"]["connect"]["bodyHex"],
        "3a0e7469636b6574732f736561742d34"
    );
}

#[test]
fn imported_types_and_docs_follow_the_same_descriptor() {
    let dir = fixture();
    let d = dir.path();
    let extra = d.join("contracts/extra.proto");
    fs::write(&extra, "syntax = \"proto3\"; package shared.v1; import \"google/type/money.proto\"; message Price { google.type.Money amount = 1; }").expect("shared type");
    let source = TICKETS
        .replace(
            "service TicketService",
            "import \"extra.proto\";\nservice TicketService",
        )
        .replace(
            "message Ticket {",
            "message Ticket {\n  shared.v1.Price price = 2;",
        );
    fs::write(d.join(FILE), source).expect("add price");
    let docs = || invoke(d, &["api", "docs", "contracts"], 0);
    let first = docs();
    let page = Path::new(first["result"]["artifact"].as_str().expect("path"));
    let text = fs::read_to_string(d.join(page)).expect("docs");
    assert!(text.contains("google.type.Money"));
    assert!(text.contains("No bootstrap handler is available"));
    assert!(!text.contains("ticket_count("));
    assert!(text.contains("GET /v1/{name=tickets/*}"));
    assert_eq!(docs()["result"]["changed"], false);
    invoke(d, &["api", "docs", "contracts", "--check"], 0);
    fs::write(
        &extra,
        fs::read_to_string(&extra)
            .expect("read")
            .replace("amount", "cost"),
    )
    .expect("edit");
    invoke(d, &["api", "docs", "contracts", "--check"], 1);
    assert_eq!(fs::read_to_string(d.join(page)).expect("unchanged"), text);
    assert_eq!(docs()["result"]["changed"], true);
    fs::remove_file(extra).expect("remove import");
    assert_eq!(
        invoke(d, &["api", "inspect", "contracts"], 1)["diagnostics"][0]["id"],
        "BYG5002"
    );
}

#[test]
fn resource_library_is_available_to_native_programs() {
    let dir = super::case(
        "use standard.resources\nfunction main(name as Text) returns Bool\n    return matches_resource(name, \"tickets/*\")",
    );
    for mode in ["interpret", "run"] {
        for (name, expected) in [("tickets/seat-4", 1), ("tickets/seat/", 0)] {
            assert_eq!(
                invoke(dir.path(), &[mode, "--", name], 0)["result"]["value"],
                expected
            );
        }
    }
}

#[test]
fn evolution_checks_detect_wire_source_and_http_changes() {
    let dir = fixture();
    let d = dir.path();
    let baseline = d.join("baseline");
    fs::create_dir_all(baseline.join("byg/tickets/v1")).expect("baseline");
    fs::write(baseline.join("byg/tickets/v1/tickets.proto"), TICKETS).expect("old");
    let compare = || invoke(d, &["api", "changes", "baseline", "contracts"], 0)["result"].clone();
    assert_eq!(compare()["changes"], json!([]));
    let changed = TICKETS.replace("name = 1 [","name = 4 [")
        .replace("tickets/{ticket}", "passes/{ticket}")
        .replace("tickets/*","passes/*")
        .replace("string page_token","bytes page_token")
        .replace("message GetTicketRequest {","message GetTicketRequest {\n string actor = 2 [(google.api.field_behavior) = REQUIRED];");
    fs::write(d.join(FILE), changed).expect("edit");
    let result = compare();
    assert_ne!(result["before"], result["after"]);
    let changes = result["changes"].as_array().expect("changes");
    for aspect in ["number", "type", "added", "http", "patterns"] {
        assert!(
            changes
                .iter()
                .any(|change| change["breaking"] == true && change["aspect"] == aspect),
            "{result}"
        );
    }
    let errors = invoke(
        d,
        &["api", "check", "contracts", "--against", "baseline"],
        1,
    );
    assert!(
        errors["diagnostics"]
            .as_array()
            .expect("diagnostics")
            .iter()
            .any(|e| e["id"] == "BYG5180")
    );
    assert_eq!(
        invoke(d, &["api", "check", "contracts", "--against", "missing"], 1)["diagnostics"][0]["id"],
        "BYG5002"
    );
    fs::write(d.join(FILE), TICKETS).expect("restore");
    fs::rename(d.join(FILE), d.join("contracts/moved.proto")).expect("move");
    assert!(
        compare()["changes"]
            .as_array()
            .expect("changes")
            .iter()
            .any(|change| change["aspect"] == "file" && change["breaking"] == true)
    );
}

#[test]
fn unknown_imports_and_duplicate_declarations_cannot_escape_the_contract_root() {
    let dir = fixture();
    let d = dir.path();
    fs::write(d.join("outside.proto"), "syntax = \"proto3\";").expect("unrelated");
    for source in [
        "syntax = \"proto3\"; import \"../outside.proto\";",
        "syntax = \"proto3\"; message Broken {",
        "syntax = \"proto3\"; message A {} message A {}",
    ] {
        fs::write(d.join(FILE), source).expect("edit");
        let failure = invoke(d, &["api", "inspect", "contracts"], 1);
        assert_eq!(failure["diagnostics"][0]["id"], "BYG5002");
    }
}

fn test_get(d: &Path, path: &str, exit: i32) -> serde_json::Value {
    invoke(d, &["api", "test", "contracts", "handler.byg", path], exit)
}

#[test]
fn get_handler_compares_typed_success_and_failure_across_engines() {
    let dir = fixture();
    let d = dir.path();
    fs::write(d.join("handler.byg"), HANDLER).expect("handler");
    let report = test_get(d, "/v1/tickets/seat-4", 0);
    let result = &report["result"];
    assert_eq!(result["conformance"], "incomplete");
    // Encoded independently with protoc --encode=byg.tickets.v1.Ticket.
    assert_eq!(
        result["response"]["bodyHex"],
        "0a0e7469636b6574732f736561742d34"
    );
    assert_eq!(
        result["response"]["message"],
        json!({"name":"tickets/seat-4"})
    );
    assert_eq!(result["native"][0]["profile"], "-O0");
    assert_eq!(result["native"][1]["profile"], "-O3");
    let failure = test_get(d, "/v1/tickets/seat-5", 1);
    let error = &failure["diagnostics"][0];
    assert_eq!(error["id"], "BYG3011");
    assert_eq!(error["status"]["code"], 5);
    assert_eq!(error["status"]["details"][0]["reason"], "NOT_FOUND");
    assert!(!d.join(".byg/bin").exists());
}

#[test]
fn handler_checks_the_actual_contract_and_preserves_utf8() {
    let dir = fixture();
    let d = dir.path();
    let contract = TICKETS.replace(
        "IDENTIFIER];",
        r#"IDENTIFIER];
  string display_name = 2 [(google.api.field_behavior) = OPTIONAL];
  bool active = 3 [(google.api.field_behavior) = OUTPUT_ONLY];
  int32 seats = 4 [(google.api.field_behavior) = OUTPUT_ONLY];
  int64 total = 5 [(google.api.field_behavior) = OUTPUT_ONLY];"#,
    );
    fs::write(d.join(FILE), contract).expect("contract");
    let source=HANDLER.replace("name = request.name)",r#"name = request.name, display_name = "Å:1\n", active = true, seats = 4, total = 9007199254740993)"#);
    fs::write(d.join("handler.byg"), source).expect("handler");
    let report = test_get(d, "/v1/tickets/seat-4", 0);
    assert_eq!(
        report["result"]["response"]["message"],
        json!({"name":"tickets/seat-4","displayName":"Å:1\n","active":true,"seats":4,"total":"9007199254740993"})
    );
    let live = invoke(
        d,
        &[
            "api",
            "test",
            "--loopback",
            "contracts",
            "handler.byg",
            "/v1/tickets/seat-4",
        ],
        0,
    );
    assert_eq!(live["result"]["response"], report["result"]["response"]);

    let defaults = HANDLER.replace(
        "name = request.name)",
        r#"name = request.name, display_name = "", active = false, seats = 0, total = 0)"#,
    );
    fs::write(d.join("handler.byg"), defaults).expect("default values");
    let empty = invoke(
        d,
        &[
            "api",
            "test",
            "--loopback",
            "contracts",
            "handler.byg",
            "/v1/tickets/seat-4",
        ],
        0,
    );
    assert_eq!(
        empty["result"]["response"]["message"],
        json!({"name":"tickets/seat-4"})
    );
}

#[test]
fn get_handler_rejects_wrong_resources_and_signatures() {
    let dir = fixture();
    let d = dir.path();
    for handler in [
        HANDLER.replace("name = request.name", "name = \"tickets/seat-5\""),
        HANDLER.replace("returns Ticket", "returns Integer"),
    ] {
        fs::write(d.join("handler.byg"), handler).expect("handler");
        assert_eq!(
            test_get(d, "/v1/tickets/seat-4", 1)["diagnostics"][0]["id"],
            "BYG5004"
        );
    }
    fs::write(
        d.join("contracts/alias.proto"),
        "syntax = \"proto3\"; package google.api; message Alias {}",
    )
    .expect("alias");
    assert_eq!(
        invoke(d, &["api", "inspect", "contracts"], 1)["diagnostics"][0]["id"],
        "BYG5002"
    );
}

#[test]
fn native_handler_reuses_code_without_reusing_wire_results() {
    let dir = fixture();
    let d = dir.path();
    fs::write(
        d.join("handler.byg"),
        HANDLER.replace("request.name == \"tickets/seat-4\"", "request.name != \"\""),
    )
    .expect("handler");
    let before = test_get(d, "/v1/tickets/seat-4", 0);
    fs::write(d.join(FILE), TICKETS.replace("name = 1 [", "name = 7 ["))
        .expect("new field numbers");
    let after = test_get(d, "/v1/tickets/seat-5", 0);
    let result = &after["result"];
    assert_ne!(
        before["result"]["descriptorSha256"],
        result["descriptorSha256"]
    );
    assert_eq!(result["requestBodyHex"], "3a0e7469636b6574732f736561742d35");
    assert_eq!(
        result["response"]["bodyHex"],
        "3a0e7469636b6574732f736561742d35"
    );
    for build in result["native"].as_array().expect("native builds") {
        assert_eq!(build["codegen"]["compiled"], json!([]));
        assert!(
            build["codegen"]["reused"]
                .as_array()
                .expect("reused")
                .contains(&json!("main"))
        );
    }
}

#[cfg(unix)]
#[test]
fn docs_reject_symlinked_outputs_even_when_content_matches() {
    let dir = fixture();
    let d = dir.path();
    invoke(d, &["api", "docs", "contracts"], 0);
    let page = d.join("contracts/.byg/docs/api.md");
    let target = d.join("copy.md");
    fs::rename(&page, &target).expect("move");
    std::os::unix::fs::symlink(&target, &page).expect("link");
    assert_eq!(
        invoke(d, &["api", "docs", "contracts", "--check"], 1)["diagnostics"][0]["id"],
        "BYG4004"
    );
}

#[test]
fn offline_help_and_terminal_output_explain_the_verification_scope() {
    let dir = fixture();
    let d = dir.path();
    let help = invoke(d, &["api", "--help"], 0);
    assert!(
        help["result"]["text"]
            .as_str()
            .expect("help")
            .contains("api check always rejects")
    );
    let terminal = |args: &[&str]| {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_byg"))
            .args(args)
            .current_dir(d)
            .output()
            .expect("run byg");
        assert!(out.status.success());
        assert!(out.stderr.is_empty());
        let text = String::from_utf8(out.stdout).expect("text");
        assert!(text.contains("Offline · API conformance incomplete"));
        text
    };
    let inspect = terminal(&["api", "inspect", "contracts"]);
    assert!(inspect.contains("GET  /v1/{name=tickets/*}"));
    let preview = terminal(&["api", "request", "contracts", "/v1/tickets/seat-4"]);
    assert!(preview.contains("function get_ticket(request as GetTicketRequest) returns Ticket"));
    assert!(preview.contains("0a0e7469636b6574732f736561742d34"));
    assert!(terminal(&["api", "docs", "contracts"]).contains("Wrote"));
    assert!(
        terminal(&["api", "changes", "contracts", "contracts"]).contains("Contract changes · 0")
    );
}

#[test]
fn loopback_exercises_one_native_get_through_three_http_encodings() {
    let dir = fixture();
    let d = dir.path();
    fs::write(d.join("handler.byg"), HANDLER).expect("handler");
    let run = |path: &str, exit| {
        invoke(
            d,
            &[
                "api",
                "test",
                "contracts",
                "handler.byg",
                path,
                "--loopback",
            ],
            exit,
        )
    };
    let response = run("/v1/tickets/seat-4", 0);
    let result = &response["result"];
    assert_eq!(result["conformance"], "incomplete");
    assert_eq!(
        result["response"]["message"],
        json!({"name":"tickets/seat-4"})
    );
    assert_eq!(
        result["transport"],
        json!({
            "mode":"loopback","version":"HTTP/1.1","exchanges":[
                {"protocol":"rest","httpStatus":200,"contentType":"application/json"},
                {"protocol":"connect-json","httpStatus":200,"contentType":"application/json"},
                {"protocol":"connect-proto","httpStatus":200,"contentType":"application/proto"}
            ]
        })
    );
    let missing = run("/v1/tickets/seat-5", 1);
    let error = &missing["diagnostics"][0];
    assert_eq!(error["id"], "BYG3011");
    assert_eq!(error["status"]["code"], 5);
    let calls = error["transport"]["exchanges"]
        .as_array()
        .expect("transport exchanges");
    assert_eq!(calls.len(), 3);
    for call in calls {
        assert_eq!(call["httpStatus"], 404);
        assert_eq!(call["contentType"], "application/json");
    }
    let rest = &calls[0]["body"]["error"];
    assert_eq!(rest["code"], 404);
    assert_eq!(rest["status"], "NOT_FOUND");
    assert_eq!(rest["details"], error["status"]["details"]);
    // protoc --encode=google.rpc.ErrorInfo and unpadded standard base64.
    for call in &calls[1..] {
        assert_eq!(call["body"]["code"], "not_found");
        assert_eq!(
            call["body"]["details"],
            json!([{
                "type":"google.rpc.ErrorInfo",
                "value":"CglOT1RfRk9VTkQSD3J1bnRpbWUuYnlnLmRldg"
            }])
        );
    }
    assert!(
        test_get(d, "/v1/tickets/seat-4", 0)["result"]
            .get("transport")
            .is_none()
    );
    assert_eq!(
        run("/v1/tickets/INVALID", 1)["diagnostics"][0]["id"],
        "BYG5003"
    );
    assert_eq!(
        invoke(d, &["api", "check", "contracts"], 1)["diagnostics"][0]["id"],
        "BYG5001"
    );
    assert!(!d.join(".byg/bin").exists());
}

#[test]
fn loopback_rejects_bad_options_and_unsupported_handler_shapes_before_execution() {
    let dir = fixture();
    let d = dir.path();
    let args = [
        "api",
        "test",
        "--loopback",
        "contracts",
        "handler.byg",
        "/v1/tickets/seat-4",
    ];
    fs::write(d.join("handler.byg"), HANDLER).expect("handler");
    let mut bad = args.to_vec();
    bad.push("--loopback");
    invoke(d, &bad, 2);
    invoke(
        d,
        &[
            "api",
            "request",
            "contracts",
            "/v1/tickets/seat-4",
            "--loopback",
        ],
        2,
    );
    fs::write(
        d.join(FILE),
        TICKETS.replace(
            "IDENTIFIER];",
            "IDENTIFIER];\n  repeated string notes = 2 [(google.api.field_behavior) = OPTIONAL];",
        ),
    )
    .expect("unsupported field");
    let rejection = invoke(d, &args, 1);
    assert_eq!(rejection["diagnostics"][0]["id"], "BYG5004");
    assert!(rejection["diagnostics"][0].get("transport").is_none());
}

fn live_list(d: &Path, path: &str, exit: i32) -> serde_json::Value {
    invoke(
        d,
        &["api", "test", "contracts", "list.byg", path, "--loopback"],
        exit,
    )
}

fn assert_invalid_page(report: &serde_json::Value) {
    let error = &report["diagnostics"][0];
    assert_eq!(error["id"], "BYG3011");
    assert_eq!(error["status"]["code"], 3);
    let exchanges = error["transport"]["exchanges"].as_array().expect("HTTP");
    assert_eq!(exchanges.len(), 3);
    for exchange in exchanges {
        assert_eq!(exchange["httpStatus"], 400);
    }
    assert_eq!(exchanges[0]["body"]["error"]["status"], "INVALID_ARGUMENT");
    assert_eq!(exchanges[1]["body"]["code"], "invalid_argument");
    assert_eq!(exchanges[2]["body"]["code"], "invalid_argument");
}

#[test]
fn list_checks_query_names_types_and_the_wire_request() {
    let dir = fixture();
    let preview =
        |path: &str, exit| invoke(dir.path(), &["api", "request", "contracts", path], exit);
    let p = preview("/v1/tickets?pageToken=abc&pageSize=2", 0);
    let result = &p["result"];
    assert_eq!(result["message"], json!({"pageSize":2,"pageToken":"abc"}));
    assert_eq!(
        result["connect"]["path"],
        "/byg.tickets.v1.TicketService/ListTickets"
    );
    // protoc --encode=byg.tickets.v1.ListTicketsRequest
    assert_eq!(result["connect"]["bodyHex"], "08021203616263");
    assert_eq!(
        result["handler"]["signature"],
        "function ticket_count() returns Integer\nfunction ticket_at(index as Integer) returns Ticket"
    );
    for path in ["/v1/tickets", "/v1/tickets?pageSize=0&pageToken="] {
        assert_eq!(preview(path, 0)["result"]["connect"]["bodyHex"], "");
    }
    for query in [
        "pageSize=1&pageSize=2",
        "pageToken=a&pageToken=b",
        "page_size=2",
        "pageSize=2147483648",
        "pageSize=3.0",
        "pageToken=a/b",
        "other=x",
        "pageSize=1&",
    ] {
        let r = preview(&format!("/v1/tickets?{query}"), 1);
        assert_eq!(r["diagnostics"][0]["id"], "BYG5003");
    }
}

#[test]
fn list_follows_tokens_across_processes_with_new_page_sizes_and_invalidates_edits() {
    let dir = fixture();
    let d = dir.path();
    let source = d.join("list.byg");
    fs::write(&source, LIST).expect("provider");
    let first = live_list(d, "/v1/tickets?pageSize=1", 0);
    let result = &first["result"];
    assert_eq!(result["conformance"], "incomplete");
    assert_eq!(result["requestBodyHex"], "0801");
    let page = &result["response"]["message"];
    assert_eq!(page["tickets"], json!([{"name":"tickets/seat-4"}]));
    let token = page["nextPageToken"].as_str().expect("next page");
    assert!(
        !token.is_empty()
            && token
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
    );
    let next = format!("/v1/tickets?pageToken={token}&pageSize=2");
    let last = live_list(d, &next, 0);
    assert_eq!(
        last["result"]["response"]["message"],
        json!({"tickets":[{"name":"tickets/seat-5"},{"name":"tickets/seat-6"}]})
    );
    for profile in last["result"]["native"].as_array().expect("builds") {
        assert_eq!(profile["codegen"]["compiled"], json!([]));
    }
    assert_invalid_page(&live_list(d, "/v1/tickets?pageSize=-1", 1));
    assert_invalid_page(&live_list(d, "/v1/tickets?pageToken=unknown", 1));
    fs::write(&source, LIST.replace("seat-6", "seat-9")).expect("change");
    assert_invalid_page(&live_list(d, &next, 1));
    let updated = live_list(d, "/v1/tickets", 0);
    assert_eq!(
        updated["result"]["response"]["message"]["tickets"][2]["name"],
        "tickets/seat-9"
    );
    assert_eq!(
        invoke(d, &["api", "check", "contracts"], 1)["diagnostics"][0]["id"],
        "BYG5001"
    );
}

#[test]
fn list_enforces_default_limit_and_end_of_collection() {
    let dir = fixture();
    let d = dir.path();
    let source = d.join("list.byg");
    let items = r#"function ticket_count() returns Integer
    return 1024

function ticket_at(index as Integer) returns Ticket
    return Ticket(name = join(["tickets/seat-", decimal(index)]))
"#;
    fs::write(&source, items).expect("large collection");
    let run = |path: &str| {
        invoke(d,&["api","test","contracts","list.byg",path],0)["result"]["response"]["message"].clone()
    };
    let first = run("/v1/tickets");
    assert_eq!(first["tickets"].as_array().expect("page").len(), 50);
    assert_eq!(run("/v1/tickets?pageSize=0"), first);
    let large = run("/v1/tickets?pageSize=2147483647");
    assert_eq!(large["tickets"].as_array().expect("page").len(), 1000);
    let tail = run(&format!(
        "/v1/tickets?pageToken={}",
        large["nextPageToken"].as_str().expect("token")
    ));
    assert_eq!(tail["tickets"].as_array().expect("tail").len(), 24);
    assert_eq!(tail["tickets"][0]["name"], "tickets/seat-1000");
    assert!(tail.get("nextPageToken").is_none());
    fs::write(&source, items.replace("return 1024", "return 0")).expect("empty");
    let empty = live_list(d, "/v1/tickets", 0);
    assert_eq!(empty["result"]["response"]["message"], json!({}));
    assert_eq!(empty["result"]["response"]["bodyHex"], "");
}

#[test]
fn list_array_shares_get_and_keeps_tokens_across_equivalent_providers() {
    let dir = fixture();
    let d = dir.path();
    let file = d.join("list.byg");
    fs::write(&file, COLLECTION).expect("fixed collection");
    let first = live_list(d, "/v1/tickets?pageSize=1", 0);
    let page = &first["result"]["response"]["message"];
    assert_eq!(page["tickets"], json!([{"name":"tickets/seat-4"}]));
    let token = page["nextPageToken"].as_str().expect("next page");
    let route = format!("/v1/tickets?pageToken={token}");
    let next = live_list(d, &route, 0);
    let rest = &next["result"]["response"]["message"];
    assert_eq!(
        rest,
        &json!({"tickets":[{"name":"tickets/seat-5"},{"name":"tickets/seat-6"}]})
    );
    let get = live_list(d, "/v1/tickets/seat-5", 0);
    assert_eq!(get["result"]["response"]["message"], rest["tickets"][0]);
    assert_invalid_page(&live_list(d, "/v1/tickets?pageSize=-1", 1));
    fs::write(&file, LIST).expect("indexed collection");
    assert_eq!(
        live_list(d, &route, 0)["result"]["response"]["message"],
        *rest
    );
    fs::write(
        &file,
        format!("{LIST}\n{}", COLLECTION.replace("seat-4", "seat-9")),
    )
    .expect("existing helper");
    assert_eq!(
        live_list(d, &route, 0)["result"]["response"]["message"],
        *rest
    );
}

#[test]
fn list_rejects_bad_provider_signatures_duplicates_and_unrelated_resources() {
    let dir = fixture();
    let d = dir.path();
    for bad in [
        COLLECTION.replace("Array<Ticket, 3>", "Array<Text, 3>"),
        COLLECTION.replacen("list_tickets()", "list_tickets(parent as Text)", 1),
        COLLECTION.replace("seat-5", "seat-4"),
        COLLECTION.replace("tickets/seat-6", "venues/seat-6"),
        LIST.replace("index as Integer", "index as Text"),
        LIST.replace("seat-6", "seat-4"),
        LIST.replace("tickets/seat-6", "venues/seat-6"),
        LIST.replace("seat-6", "bad-id-"),
    ] {
        fs::write(d.join("list.byg"), bad).expect("invalid provider");
        let failure = live_list(d, "/v1/tickets?pageSize=1", 1);
        assert_eq!(failure["diagnostics"][0]["id"], "BYG5004");
        assert!(failure["diagnostics"][0].get("transport").is_none());
    }
}

#[test]
fn list_binds_a_parent_and_rejects_tokens_from_other_collections() {
    let dir = fixture();
    let d = dir.path();
    let nested = TICKETS
        .replace("tickets/{ticket}", "venues/{venue}/tickets/{ticket}")
        .replace("{name=tickets/*}", "{name=venues/*/tickets/*}")
        .replace("get: \"/v1/tickets\"\n    };","get: \"/v1/{parent=venues/*}/tickets\"\n    };\n    option (google.api.method_signature) = \"parent\";")
        .replace("message ListTicketsRequest {",r#"message ListTicketsRequest {
  // Required. The venue that owns the tickets.
  // Format: venues/{venue}
  string parent = 3 [
    (google.api.field_behavior) = REQUIRED,
    (google.api.resource_reference) = { child_type: "tickets.byg.dev/Ticket" }
  ];
"#);
    fs::write(d.join(FILE), nested).expect("parent schema");
    fs::write(
        d.join("list.byg"),
        r#"function ticket_count(parent as Text) returns Integer
    return 2

function ticket_at(parent as Text, index as Integer) returns Ticket
    return Ticket(name = join([parent, "/tickets/seat-", decimal(index)]))
"#,
    )
    .expect("nested provider");
    let first = live_list(d, "/v1/venues/aarhus/tickets?pageSize=1", 0);
    let page = &first["result"]["response"]["message"];
    assert_eq!(page["tickets"][0]["name"], "venues/aarhus/tickets/seat-0");
    let token = page["nextPageToken"].as_str().expect("token");
    let other = format!("/v1/venues/odense/tickets?pageToken={token}");
    assert_invalid_page(&live_list(d, &other, 1));
    fs::write(
        d.join("list.byg"),
        r#"function list_tickets(parent as Text) returns Array<Ticket, 2>
    let first = Ticket(name = join([parent, "/tickets/seat-0"]))
    let second = Ticket(name = join([parent, "/tickets/seat-1"]))
    return [first, second]
"#,
    )
    .expect("fixed child collection");
    let next = live_list(
        d,
        &format!("/v1/venues/aarhus/tickets?pageToken={token}"),
        0,
    );
    assert_eq!(
        next["result"]["response"]["message"],
        json!({"tickets":[{"name":"venues/aarhus/tickets/seat-1"}]})
    );
    assert_invalid_page(&live_list(d, &other, 1));
}

#[test]
fn list_and_get_can_share_resource_logic_and_propagate_declared_failures() {
    let dir = fixture();
    let d = dir.path();
    let file = d.join("list.byg");
    let source = format!(
        r#"{LIST}
function get_ticket(request as GetTicketRequest) returns Ticket
    fails NotFound
    variable index = 0
    while index < ticket_count()
        let ticket = ticket_at(index)
        if ticket.name == request.name
            return ticket
        set index = index + 1
    fail NotFound
"#
    );
    fs::write(&file, &source).expect("combined provider");
    let page = live_list(d, "/v1/tickets", 0);
    let get = live_list(d, "/v1/tickets/seat-5", 0);
    assert_eq!(
        get["result"]["response"]["message"],
        page["result"]["response"]["message"]["tickets"][1]
    );

    let rejected = LIST.replace(
        "    return 3",
        "    fails NotAuthorized\n    require false otherwise NotAuthorized\n    return 3",
    );
    fs::write(&file, rejected).expect("provider with declared failure");
    let result = live_list(d, "/v1/tickets", 1);
    assert_eq!(result["diagnostics"][0]["status"]["code"], 7);
    assert_eq!(
        result["diagnostics"][0]["transport"]["exchanges"][0]["httpStatus"],
        403
    );
}

#[test]
fn api_reference_matches_the_checked_binding_preview_and_omits_untrusted_comments() {
    let dir = fixture();
    let d = dir.path();
    let source = TICKETS.replace(
        "Lists available tickets.",
        "Private rationale. [link](https://example.invalid)",
    );
    fs::write(d.join(FILE), &source).expect("contract");
    let path = d.join("contracts/.byg/docs/api.md");
    let generate = || invoke(d, &["api", "docs", "contracts"], 0);
    generate();
    let text = fs::read_to_string(&path).expect("generated reference");
    assert!(!text.contains("Private rationale"));
    for route in ["/v1/tickets/seat-4", "/v1/tickets"] {
        let response = invoke(d, &["api", "request", "contracts", route], 0);
        let binding = &response["result"]["handler"];
        assert!(text.contains(binding["signature"].as_str().expect("signature")));
        if route == "/v1/tickets" {
            let example = binding["arraySignatureExample"]
                .as_str()
                .expect("array signature");
            assert_eq!(
                example,
                "function list_tickets() returns Array of Ticket length 1"
            );
            assert!(text.contains(example));
            assert_eq!(
                binding["pagination"],
                json!({"defaultPageSize":50,"maxPageSize":1000,"maxSnapshotSize":1024})
            );
        } else {
            assert!(binding.get("arraySignatureExample").is_none());
            assert!(binding.get("pagination").is_none());
        }
    }
    assert!(text.contains("50 results per page"));
    assert!(text.contains("INVALID_ARGUMENT"));
    let stale = text.replace("50 results per page", "5 results per page");
    fs::write(&path, &stale).expect("simulate drift");
    invoke(d, &["api", "docs", "contracts", "--check"], 1);
    assert_eq!(fs::read_to_string(&path).expect("unchanged"), stale);
    assert_eq!(generate()["result"]["changed"], true);
    assert_eq!(fs::read_to_string(&path).expect("regenerated"), text);
    fs::write(
        d.join(FILE),
        source.replace("int32 page_size", "int64 page_size"),
    )
    .expect("invalid");
    generate();
    let blocked = fs::read_to_string(&path).expect("blocked reference");
    assert!(blocked.contains("Resolve the contract findings"));
    assert!(!blocked.contains("ticket_count("));
}

#[path = "../fixtures/admission.rs"]
mod admission_contract;

#[test]
fn admission_reuses_native_policy_but_rebinds_every_request() {
    let dir = fixture();
    let d = dir.path();
    let schema = admission_contract::contract(TICKETS);
    let policy = super::admission::POLICY
        .replace(
            "AlreadyCompleted, Conflict",
            "AlreadyCompleted, Conflict, NotAvailable",
        )
        .replace(
            "return Admission.Admit",
            "require gate_open() otherwise NotAvailable\n            return Admission.Admit",
        )
        + "\nfunction gate_open() returns Bool\n    return true\n";
    fs::write(d.join(FILE), &schema).expect("contract");
    fs::write(d.join("policy.byg"), &policy).expect("policy");
    let verify = |path: &str| {
        invoke(
            d,
            &[
                "api",
                "test",
                "contracts",
                "policy.byg",
                path,
                "--body",
                r#"{"validateOnly":true}"#,
            ],
            0,
        )["result"]
            .clone()
    };
    let cold = verify("/v1/tickets/a:admit");
    assert_eq!(cold["admission"]["reused"], false);
    assert_eq!(cold["connect"]["bodyHex"], "0a097469636b6574732f611801");
    // Unpublished candidate descriptor. A changed wire tag affects the
    // transport, never the pure Byg policy or its compiled objects.
    fs::write(
        d.join(FILE),
        schema.replace("validate_only = 3", "validate_only = 13"),
    )
    .expect("tag");
    fs::write(
        d.join("policy.byg"),
        format!("{policy}\nfunction unrelated() returns Integer\n    return 42\n"),
    )
    .expect("unrelated");
    let warm = verify("/v1/tickets/b:admit");
    assert_ne!(cold["descriptorSha256"], warm["descriptorSha256"]);
    assert_eq!(warm["connect"]["bodyHex"], "0a097469636b6574732f626801");
    assert_eq!(warm["admission"]["reused"], true);
    assert_eq!(
        warm["admission"]["decisions"],
        cold["admission"]["decisions"]
    );
    for build in warm["builds"].as_array().expect("builds") {
        assert_eq!(build["codegen"]["compiled"], json!([]));
        assert!(
            build["codegen"]["reused"]
                .as_array()
                .expect("reused")
                .contains(&json!("decide"))
        );
    }
    // Keep the signature and change the rejection policy. Debug can retain
    // callers. Release must rebuild the whole reachable program.
    fs::write(
        d.join("policy.byg"),
        policy.replace("return true", "return false"),
    )
    .expect("policy edit");
    let changed = verify("/v1/tickets/b:admit");
    assert_eq!(changed["admission"]["reused"], false);
    assert_eq!(
        changed["admission"]["decisions"][0]["action"],
        "NotAvailable"
    );
    assert_eq!(
        changed["builds"][0]["codegen"]["compiled"],
        json!(["gate_open"])
    );
    assert_eq!(changed["builds"][0]["profile"], "-O0");
    assert_eq!(changed["builds"][1]["profile"], "-O3");
    assert_eq!(changed["builds"][1]["codegen"]["reused"], json!([]));
    assert_eq!(changed["databaseExecuted"], false);
}

#[test]
fn admit_request_binds_only_the_resource_path_and_declared_body() {
    let dir = fixture();
    let d = dir.path();
    let source = admission_contract::contract(TICKETS);
    fs::write(d.join(FILE), &source).expect("contract");
    let inspect = invoke(d, &["api", "inspect", "contracts"], 0);
    assert_eq!(inspect["result"]["findings"], json!([]));
    let path = "/v1/tickets/a:admit";
    let test = [
        "api",
        "test",
        "contracts",
        "policy.byg",
        path,
        "--body",
        "{}",
    ];
    let policy = super::admission::POLICY;
    fs::write(d.join("policy.byg"), policy).expect("policy");
    let verified = invoke(d, &test, 0);
    assert_eq!(verified["result"]["postgresFunction"], "gate.admit_ticket");
    assert_eq!(verified["result"]["databaseExecuted"], false);
    assert_eq!(
        verified["result"]["builds"]
            .as_array()
            .expect("profiles")
            .len(),
        2
    );
    assert_eq!(
        verified["result"]["admission"]["decisions"][4]["action"],
        "Replay"
    );
    fs::write(
        d.join("policy.byg"),
        policy.replace("Ticket from tickets", "Pass from passes"),
    )
    .expect("mismatch");
    assert_eq!(invoke(d, &test, 1)["diagnostics"][0]["id"], "BYG6004");
    fs::write(
        d.join("policy.byg"),
        policy.replace("require used equals false", "require true"),
    )
    .expect("unsafe");
    assert_eq!(invoke(d, &test, 1)["diagnostics"][0]["id"], "BYG6003");
    let args = |body: &str, code| {
        invoke(
            d,
            &["api", "request", "contracts", path, "--body", body],
            code,
        )
    };
    let response = args(r#"{"validateOnly":true}"#, 0);
    let plan = &response["result"];
    assert_eq!(
        plan["http"],
        json!({"method":"POST","path":path,"body":{"validateOnly":true}})
    );
    assert_eq!(
        plan["connect"]["path"],
        "/byg.tickets.v1.TicketService/AdmitTicket"
    );
    assert_eq!(plan["connect"]["bodyHex"], "0a097469636b6574732f611801");
    assert_eq!(
        plan["message"],
        json!({"name":"tickets/a","validateOnly":true})
    );
    assert_eq!(
        args("{}", 0)["result"]["connect"]["bodyHex"],
        "0a097469636b6574732f61"
    );
    let id = "a1000000-0000-4000-8000-000000000001";
    let request = args(&json!({"requestId":id}).to_string(), 0);
    assert_eq!(request["result"]["message"]["requestId"], id);
    for bad in [
        "[]",
        "false",
        "{",
        r#"{"name":"tickets/b"}"#,
        r#"{"tenant":"other"}"#,
        r#"{"scanner":"east"}"#,
        r#"{"validateOnly":"true"}"#,
        r#"{"validateOnly":true,"validate_only":false}"#,
        r#"{"requestId":"invalid"}"#,
        r#"{"requestId":"a1000000-0000-1000-8000-000000000001"}"#,
    ] {
        assert_eq!(args(bad, 1)["diagnostics"][0]["id"], "BYG5006");
    }
    for bad in [
        "/v1/tickets/a",
        "/v1/tickets/A:admit",
        "/v1/tickets/a:admit?x=1",
        "/v1/passes/a:admit",
    ] {
        invoke(d, &["api", "request", "contracts", bad, "--body", "{}"], 1);
    }
    assert_eq!(
        invoke(d, &["api", "check", "contracts"], 1)["diagnostics"][0]["id"],
        "BYG5001"
    );
    invoke(d, &["api", "docs", "contracts"], 0);
    let page = fs::read_to_string(d.join("contracts/.byg/docs/api.md")).expect("docs");
    assert!(page.contains("UUID4") && page.contains("POST /v1/{name=tickets/*}:admit"));
    for (from, to, code) in [
        ("post:", "get:", "BYG5136"),
        (":admit", ":scan", "BYG5136"),
        ("body: \"*\"", "body: \"name\"", "BYG5136"),
        ("bool validate_only", "string validate_only", "BYG5163"),
        (
            "google.protobuf.Timestamp admit_time",
            "string admit_time",
            "BYG5136",
        ),
        ("UUID4", "IPV4", "BYG5155"),
    ] {
        fs::write(d.join(FILE), source.replacen(from, to, 1)).expect("bad contract");
        assert_eq!(args("{}", 1)["diagnostics"][0]["id"], code);
    }
    let baseline = d.join("baseline/byg/tickets/v1");
    fs::create_dir_all(&baseline).expect("baseline");
    fs::write(baseline.join("tickets.proto"), &source).expect("original");
    fs::write(d.join(FILE), source.replace("UUID4", "IPV4")).expect("format");
    let diff = invoke(d, &["api", "changes", "baseline", "contracts"], 0);
    assert!(
        diff["result"]["changes"]
            .as_array()
            .expect("changes")
            .iter()
            .any(|c| c["aspect"] == "format" && c["breaking"] == true)
    );
}

#[test]
fn admission_loopback_requires_explicit_opt_in_and_checked_inputs() {
    let dir = fixture();
    let d = dir.path();
    fs::write(d.join(FILE), admission_contract::contract(TICKETS)).expect("contract");
    fs::write(d.join("policy.byg"), super::admission::POLICY).expect("policy");
    let run = |body: &str, extra: &[&str], expected: i32| {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_byg"))
            .current_dir(d)
            .env("HOME", d)
            .env("BYG_PG_BIN", d.join("missing"))
            .args([
                "api",
                "test",
                "contracts",
                "policy.byg",
                "/v1/tickets/a:admit",
                "--body",
                body,
                "--json",
            ])
            .args(extra)
            .output()
            .expect("run byg");
        assert!(output.stderr.is_empty());
        assert_eq!(output.status.code(), Some(expected));
        serde_json::from_slice::<serde_json::Value>(&output.stdout).expect("one structured result")
    };
    assert_eq!(run("{}", &[], 0)["result"]["databaseExecuted"], false);
    assert_eq!(
        run("{}", &["--loopback"], 3)["diagnostics"][0]["id"],
        "BYG9012"
    );
    assert_eq!(
        run("{}", &["--loopback", "--loopback"], 2)["diagnostics"][0]["id"],
        "BYG0001"
    );
    assert_eq!(
        run(r#"{"scanner":"admin"}"#, &["--loopback"], 1)["diagnostics"][0]["id"],
        "BYG5006"
    );
    fs::write(
        d.join("policy.byg"),
        super::admission::POLICY.replace("require used equals false", "require true"),
    )
    .expect("bad policy");
    assert_eq!(
        run("{}", &["--loopback"], 1)["diagnostics"][0]["id"],
        "BYG6003"
    );
}

#[cfg(unix)]
#[test]
#[ignore = "requires local PostgreSQL server tools and an unprivileged user"]
fn postgres_admission_cli_checks_writes_replays_validation_and_rejections() {
    let dir = fixture();
    let d = dir.path();
    fs::write(d.join(FILE), admission_contract::contract(TICKETS)).expect("contract");
    fs::write(d.join("policy.byg"), super::admission::POLICY).expect("policy");
    let run = |body: &str, exit: i32| {
        invoke(
            d,
            &[
                "api",
                "test",
                "contracts",
                "policy.byg",
                "/v1/tickets/door-4:admit",
                "--body",
                body,
                "--loopback",
            ],
            exit,
        )
    };
    for (body, expected, count) in [
        (
            r#"{"requestId":"A1000000-0000-4000-8000-000000000001"}"#,
            ["Admit", "Replay", "Replay"],
            1,
        ),
        (r#"{"validateOnly":true}"#, ["Validate"; 3], 0),
        ("{}", ["Admit", "AlreadyCompleted", "AlreadyCompleted"], 1),
    ] {
        let evidence = run(body, 0);
        let result = &evidence["result"];
        assert_eq!(result["databaseExecuted"], true);
        assert_eq!(result["conformance"], "incomplete");
        assert_eq!(
            result["transport"]["postgres"],
            json!({
                "disposable":true,"receipts":count,"auditRecords":count,"outboxEvents":count
            })
        );
        for (index, action) in expected.iter().enumerate() {
            let exchange = &result["transport"]["exchanges"][index];
            assert_eq!(exchange["action"], *action);
            assert_eq!(
                exchange["httpStatus"],
                if *action == "AlreadyCompleted" {
                    400
                } else {
                    200
                }
            );
            assert_eq!(
                exchange["protocol"],
                ["rest", "connect-json", "connect-proto"][index]
            );
        }
        assert!(!evidence.to_string().contains("Bearer "));
    }
    let closed = super::admission::POLICY
        .replace("AlreadyCompleted", "NotAvailable")
        .replace("require used equals false", "require false");
    fs::write(d.join("policy.byg"), closed).expect("closed policy");
    let rejected = run("{}", 1);
    let error = &rejected["diagnostics"][0];
    assert_eq!(error["status"]["details"][0]["reason"], "NOT_AVAILABLE");
    assert_eq!(error["transport"]["postgres"]["receipts"], 0);
    for exchange in error["transport"]["exchanges"]
        .as_array()
        .expect("transport")
    {
        assert_eq!(exchange["action"], "NotAvailable");
        assert_eq!(exchange["httpStatus"], 400);
    }
}
