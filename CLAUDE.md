# Byg project context

Byg has an experimental native bootstrap compiler. Start with README.md,
bootstrap/README.md and ROADMAP.md. Run cargo test --locked and
cargo clippy --locked --all-targets -- -D warnings.

Preserve docs/SPECIFICATION.md as the original v0.2 design snapshot. Record later
decisions separately in docs/DECISIONS.md. The project is public under Apache 2.0.
Use Byg for the language, .byg for source and byg for the command.

Design the whole platform together. Build in dependency order and verify each
component continuously. Reference applications validate the design without
limiting scope. Require readable source and never infer business intent.

Plan for self-hosting from day one. Rust bootstraps the compiler written in
Byg. Keep LLVM as the native backend and preserve a clean source rebuild path.

Follow docs/CLI.md and docs/API_CONFORMANCE.md. Human and JSON output share
one result. Every applicable AIP rule needs evidence. Unknown coverage blocks
success. The current policy supersedes the exception language in v0.2.

Keep illustrative syntax distinct from supported behavior. Include a positive
case and a rejection case with proposed language rules. Never claim a benchmark,
proof or integration without evidence. Keep private operational details out of
public documents. Use ci/README.md for runner trust boundaries.
