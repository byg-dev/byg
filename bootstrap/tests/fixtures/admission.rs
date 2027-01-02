//! Extend the read-only ticket contract for the disposable admission tests.
pub fn contract(tickets: &str) -> String {
    let source = tickets.replace(
        "import \"google/api/resource.proto\";",
        "import \"google/api/field_info.proto\";\nimport \"google/api/resource.proto\";\nimport \"google/protobuf/timestamp.proto\";",
    ).replace("  // Lists available tickets.", r#"  // Admits a ticket once. A duplicate request returns the first receipt.
  rpc AdmitTicket(AdmitTicketRequest) returns (AdmitTicketResponse) {
    option (google.api.http) = {
      post: "/v1/{name=tickets/*}:admit"
      body: "*"
    };
    option (google.api.method_signature) = "name";
  }

  // Lists available tickets."#);
    source
        + r#"
// Request message for AdmitTicket.
message AdmitTicketRequest {
  // Required. The resource name of the ticket.
  // Format: tickets/{ticket}
  string name = 1 [
    (google.api.field_behavior) = REQUIRED,
    (google.api.resource_reference) = {
      type: "tickets.byg.dev/Ticket"
    }
  ];

  // Optional. A UUIDv4 identifying this request within the tenant.
  // Reuse it for retries by the same scanner on the same ticket.
  string request_id = 2 [
    (google.api.field_behavior) = OPTIONAL,
    (google.api.field_info).format = UUID4
  ];

  // Optional. If true, validate the request without admitting the ticket.
  bool validate_only = 3 [(google.api.field_behavior) = OPTIONAL];
}

// Response message for AdmitTicket.
message AdmitTicketResponse {
  // The original admission time. Omitted when validating a new admission.
  google.protobuf.Timestamp admit_time = 1;
}
"#
}
