//! Shared local test contract and pure handler. No published service.
pub(crate) const TICKETS: &str = r#"syntax = "proto3";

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

pub(crate) const HANDLER: &str = r#"function get_ticket(request as GetTicketRequest) returns Ticket
    fails NotFound
    require request.name == "tickets/seat-4" otherwise NotFound
    return Ticket(name = request.name)
"#;

pub(crate) const COLLECTION: &str = r#"function list_tickets() returns Array<Ticket, 3>
    let first = Ticket(name = "tickets/seat-4")
    let second = Ticket(name = "tickets/seat-5")
    let third = Ticket(name = "tickets/seat-6")
    return [first, second, third]

function get_ticket(request as GetTicketRequest) returns Ticket
    fails NotFound
    for ticket in list_tickets()
        if ticket.name == request.name
            return ticket
    fail NotFound
"#;

pub(crate) const LIST: &str = r#"function ticket_count() returns Integer
    return 3

function ticket_at(index as Integer) returns Ticket
    let names = ["tickets/seat-4", "tickets/seat-5", "tickets/seat-6"]
    return Ticket(name = names[index])
"#;
