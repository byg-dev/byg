//! Print the same unpublished ticket contract used by the local HTTP tests.
#[path = "../tests/fixtures/admission.rs"]
mod admission;
#[path = "../tests/fixtures/ticket_schema.rs"]
mod schema;

fn main() {
    print!("{}", admission::contract(schema::TICKETS));
}
