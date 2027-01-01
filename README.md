# Byg. For builders.

Byg is an open-source programming language in design. The goal is to make software easy for people to read, fast for agents to change, and hard to get wrong.

**Status · Planning** — The [design specification](docs/SPECIFICATION.md) is available for review. There is no compiler or installable CLI yet. Examples show proposed syntax.

## What should a builder have to write?

Imagine two people trying to buy the last ticket. The application decides who can buy it and how long a hold lasts. The platform has to make the hold exclusive across every running copy of the service.

```text
reserve Ticket
    exclusively
    for Buyer
    expires after 10 minutes
    otherwise NotAvailable
```

Ten minutes is a policy choice. For this operation to compile, the reservation library must define the verb, the bindings must be unambiguous, and the storage provider must be able to enforce the guarantee. The losing buyer gets a typed business failure. A retry of the winning request gets its original receipt.

That distinction drives the design of Byg. **People define the policy. The toolchain enforces the mechanism.**

## What we want to prove

- **Readable code can run natively.** A dedicated frontend checks types, ownership, effects and contracts before lowering to LLVM. Ordinary values need no tracing garbage collector.
- **A small edit can stay small.** Track dependencies down to individual definitions. Explain every reused result and widen verification whenever the evidence is incomplete.
- **One contract can serve many clients.** Use canonical Protobuf schemas, Google API Improvement Proposals and ConnectRPC. Existing clients should be able to call a Byg service without a rewrite.
- **Documentation can keep up with code.** Generate Markdown and compatibility reports from the same facts the compiler checks. Leave design rationale to people.

The first proving ground is a ticket service. Two scanners race to check in one ticket. One succeeds, its response is lost, and it retries against a different replica. The evidence we want is one durable transition, one audit record and the same result on retry.

## Explore the design

| Start here | What you'll find |
| --- | --- |
| [Planning index](docs/README.md) | How the original proposal and later decisions fit together |
| [Decisions](docs/DECISIONS.md) | Language, platform, interoperability and open-source direction |
| [Roadmap](ROADMAP.md) | Milestones, acceptance criteria and unresolved questions |
| [Documentation and releases](docs/DOCUMENTATION.md) | Generated Markdown, automatic changelogs and review |
| [Brand brief](docs/BRAND.md) | Name, visual direction and planned assets |
| [Full specification v0.2](docs/SPECIFICATION.md) | All 25 sections, including the original examples and references |

## Open from the start

The design and development of Byg are public under the [Apache License 2.0](LICENSE). The compiler, runtime, CLI, standard library and official integrations are intended to remain open, including performance features.

[Contribute a design example](CONTRIBUTING.md) or [open an issue](https://github.com/byg-dev/byg/issues). A small program that exposes an ambiguous rule is especially useful right now.
