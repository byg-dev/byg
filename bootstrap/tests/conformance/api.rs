//! Protobuf fixtures exercise the incomplete-evidence gate. None is a published API.
use super::invoke;
use serde_json::json;
use std::fs;
use std::path::Path;
use tempfile::TempDir;

const TICKETS: &str = r#"syntax = "proto3";

package byg.tickets.v1;

import "google/api/annotations.proto";
import "google/api/client.proto";
import "google/api/field_behavior.proto";
import "google/api/resource.proto";

option go_package = "byg.dev/tickets/apiv1/ticketspb;ticketspb";
option java_multiple_files = true;
option java_outer_classname = "TicketsProto";
option java_package = "dev.byg.tickets.v1";

// Provides access to tickets.
service TicketService {
  option (google.api.default_host) = "tickets.byg.dev";

  // Lists available tickets.
  rpc ListTickets(ListTicketsRequest) returns (ListTicketsResponse) {
    option (google.api.http) = {
      get: "/v1/tickets"
    };
  }

  // Gets a ticket.
  rpc GetTicket(GetTicketRequest) returns (Ticket) {
    option (google.api.http) = {
      get: "/v1/{name=tickets/*}"
    };
    option (google.api.method_signature) = "name";
  }
}

// A ticket for admission to an event.
message Ticket {
  option (google.api.resource) = {
    type: "tickets.byg.dev/Ticket"
    pattern: "tickets/{ticket}"
    singular: "ticket"
    plural: "tickets"
  };

  // Identifier. The resource name of the ticket.
  // Format: tickets/{ticket}
  string name = 1 [(google.api.field_behavior) = IDENTIFIER];
}

// Request message for ListTickets.
message ListTicketsRequest {
  // Optional. The maximum number of tickets to return. The default is 50.
  // The maximum is 1000. Larger values are reduced to 1000.
  int32 page_size = 1 [(google.api.field_behavior) = OPTIONAL];

  // Optional. The page token returned by the previous ListTickets call.
  string page_token = 2 [(google.api.field_behavior) = OPTIONAL];
}

// Response message for ListTickets.
message ListTicketsResponse {
  // The tickets on this page.
  repeated Ticket tickets = 1;

  // The token for the next page. Empty when there are no more pages.
  string next_page_token = 2;
}

// Request message for GetTicket.
message GetTicketRequest {
  // Required. The resource name of the ticket.
  // Format: tickets/{ticket}
  string name = 1 [
    (google.api.field_behavior) = REQUIRED,
    (google.api.resource_reference) = {
      type: "tickets.byg.dev/Ticket"
    }
  ];
}
"#;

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

pub(super) const HANDLER: &str = r#"function get_ticket(request as GetTicketRequest) returns Ticket
    fails NotFound
    require request.name == "tickets/seat-4" otherwise NotFound
    return Ticket(name = request.name)
"#;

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
