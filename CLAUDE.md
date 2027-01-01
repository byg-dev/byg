# Byg project context

Byg is a native programming language in the planning phase. Start with README.md,
docs/README.md and ROADMAP.md. There is no compiler, build command or test suite yet.

Preserve docs/SPECIFICATION.md as the original v0.2 design snapshot. Record later
decisions separately in docs/DECISIONS.md. The project is public under Apache 2.0.
Use Byg for the language and byg for the proposed command.

Design the whole platform together. Build in dependency order and verify each
component continuously. Reference applications validate the design without
limiting scope. Require readable source and never infer business intent.

Plan for self-hosting from day one. Rust bootstraps the compiler written in
Byg. Keep LLVM as the native backend and preserve a clean source rebuild path.

Keep illustrative syntax distinct from supported behavior. Include a positive
case and a rejection case with proposed language rules. Never claim a benchmark,
proof or integration without evidence. Keep private operational details out of
public documents. Implementation awaits a separate decision to start.
