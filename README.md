<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="brand/logos/svg/byg-lockup-white.svg">
    <img src="brand/logos/svg/byg-lockup-graphite.svg" width="230" alt="Byg">
  </picture>
</p>

<h1 align="center">For builders.</h1>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/github/license/byg-dev/byg?style=flat&amp;color=005FCC" alt="License from GitHub"></a>
</p>

Byg is an open-source, native programming language designed to make software easy to express, difficult to get wrong, fast to verify and economical to run.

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

**People define the policy. The toolchain enforces the mechanism.** The compiler can check that a hold lasts ten minutes. Only the author can say why ten minutes is right.

## What we want to prove

- **Readability is a requirement.** A reader should be able to predict what an ordinary service does from the source and its declared policies. If that requires studying generated infrastructure, the design needs work.
- **Readable code can run natively.** A dedicated frontend checks types, ownership, effects and contracts before lowering to LLVM. Ordinary values need no tracing garbage collector.
- **Byg should compile itself.** A small compiler written in Rust will build the first compiler written in Byg. That compiler will then rebuild itself using LLVM. The [bootstrap plan](docs/DECISIONS.md#byg-will-compile-itself) keeps the entire path reproducible.
- **A small edit can stay small.** Track dependencies down to individual definitions. Explain every reused result and widen verification whenever the evidence is incomplete.
- **One contract can serve many clients.** Use canonical Protobuf schemas, Google API Improvement Proposals and ConnectRPC. Existing clients should be able to call a Byg service without a rewrite.
- **Documentation can keep up with code.** Generate Markdown and compatibility reports from the same facts the compiler checks. Leave design rationale to people.

## One platform from day one

Byg brings the language, compiler, runtime, CLI, package manager, APIs, persistence, observability, testing, documentation and deployment together. They share a model of what the application declares and what depends on it.

Change a hold from ten minutes to five. Byg should tell you which tests to rerun, update the affected Markdown and flag the question of what happens to existing holds. The author decides how to treat them.

The [roadmap](ROADMAP.md) organizes work by dependency. A [ticket service, financial ledger and event-driven data pipeline](docs/APPLICATIONS.md) exercise the design as it evolves. The platform also serves general-purpose programs, native tools and numerical workloads.

## Explore the design

| Start here | What you'll find |
| --- | --- |
| [Planning index](docs/README.md) | How the original proposal and later decisions fit together |
| [Decisions](docs/DECISIONS.md) | Language, platform, interoperability and open-source direction |
| [Roadmap](ROADMAP.md) | Milestones, acceptance criteria and unresolved questions |
| [Documentation and releases](docs/DOCUMENTATION.md) | Generated Markdown, automatic changelogs and README badges |
| [Brand guide](docs/BRAND.md) | Name, official logos, typography and color |
| [Full specification v0.2](docs/SPECIFICATION.md) | All 25 sections, including the original examples and references |

## Open from the start

The design and development of Byg are public under the [Apache License 2.0](LICENSE). The compiler, runtime, CLI, standard library and official integrations are intended to remain open, including performance features.

[Contribute a design example](CONTRIBUTING.md) or [open an issue](https://github.com/byg-dev/byg/issues). A small program that exposes an ambiguous rule is especially useful right now.
