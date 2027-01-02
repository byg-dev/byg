#[path = "ticket_schema.rs"]
mod schema;
pub(crate) use schema::TICKETS;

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
