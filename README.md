<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="brand/logos/svg/byg-lockup-white.svg">
    <img src="brand/logos/svg/byg-lockup-graphite.svg" width="230" alt="Byg">
  </picture>
</p>

<h1 align="center">For builders.</h1>

<p align="center">
  <a href="https://github.com/byg-dev/byg/actions/workflows/bootstrap.yml"><img src="https://github.com/byg-dev/byg/actions/workflows/bootstrap.yml/badge.svg?branch=main" alt="Bootstrap build and conformance tests on main"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/byg-dev/byg?style=flat&amp;color=005FCC" alt="License from GitHub"></a>
</p>

Byg is an open-source, native programming language designed to make software easy to express, difficult to get wrong, fast to verify and economical to run.

*Byg* means “build” in Danish. It’s the imperative of *bygge*, a verb you can use for a house, a company or a piece of software.

**Our guiding principles** are readability, human judgment and verifiable behavior. People should be able to read the code and predict what it does. Authors decide the business rules. Byg checks what they declare and shows what remains unverified.

**Status · Experimental bootstrap** — Byg can compile multi-file programs with records, variants, pattern matching, fixed arrays, [growable lists](bootstrap/README.md#build-a-list-at-runtime), typed failures, runtime contracts and UTF-8 inputs to native executables. The [bootstrap guide](bootstrap/README.md) lists the supported syntax and current limits. Test [Get](bootstrap/README.md#test-a-get-handler-offline) and [paginated List](bootstrap/README.md#page-through-a-collection) handlers offline or [over local HTTP](bootstrap/README.md#verify-a-get-handler-over-local-http) with REST and Connect. The [ticket admission example](examples/admission#try-a-real-admission-locally) runs a checked policy over REST and Connect against disposable PostgreSQL. Separate workers test racing scans and recovery after a lost response. Deployable services and distributed reservations are still proposed.

## Try Byg

The [VS Code extension](editors/vscode/README.md) provides syntax highlighting and indentation for `.byg` files.

With rustup and Clang installed, run these commands from the repository root.

```sh
cargo install --path bootstrap --locked
byg doctor
byg run examples/hello.byg
byg run examples/decision.byg --release
byg test examples/inventory --native
byg inspect affected hold examples/inventory --json
byg cache status examples/inventory
```

[The inventory example](examples/inventory/inventory.byg) keeps the total number of seats constant when a buyer places a hold.

```byg
function hold(stock as Inventory, quantity as Integer) returns Inventory
    require quantity is above 0
    require stock.available is at least quantity
    ensure total(result) equals total(stock)
    variable updated is stock
    decrease updated.available by quantity
    increase updated.held by quantity
    return updated
```

`byg inspect affected` traces the tests that depend on `hold`. After an edit, `byg cache status` explains which tests would run again. For a [multi-package example](bootstrap/README.md#shared-code-in-a-monorepo), trace a price change from a shared package through checkout.

## Two buyers. One ticket.

*Proposed service syntax*

Two buyers reach checkout at the same time. Even if their requests reach different servers, only one can hold the last ticket.

<picture>
  <source media="(max-width: 500px)" srcset="docs/assets/reservation-compact.svg">
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/reservation-dark.svg">
  <img src="docs/assets/reservation-light.svg" width="100%" alt="Reserve Ticket exclusively for Buyer. The hold expires after 10 minutes. Otherwise return NotAvailable.">
</picture>

<details>
<summary>Copy the proposed Byg example</summary>

```text
reserve Ticket
    exclusively
    for Buyer
    expires after 10 minutes
    otherwise NotAvailable
```

</details>

**You choose the hold time.** Byg must reject the operation if the storage provider can't guarantee exclusivity. The second buyer gets `NotAvailable`. If the winner retries the same request, they get their original receipt.

## What we want to prove

- **Readability is a requirement.** A reader should be able to predict what an ordinary service does from the source and its declared policies. If that requires studying generated infrastructure, the design needs work.
- **Readable code can run natively.** A dedicated frontend checks types, ownership, effects and contracts before lowering to LLVM. Ordinary values need no tracing garbage collector.
- **Byg should compile itself.** The [LLVM emitter can rebuild itself](bootstrap/README.md#rebuild-the-llvm-emitter-with-byg). We compare the LLVM output of two successive builds byte for byte and run programs with the rebuilt compiler. Rust still provides the seed compiler, CLI and workspace tooling. The [bootstrap plan](docs/DECISIONS.md#byg-will-compile-itself) keeps the entire path reproducible.
- **A small edit can stay small.** Track dependencies down to individual definitions. Explain every reused result and widen verification whenever the evidence is incomplete.
- **API compliance is mandatory.** Generate ConnectRPC services and clients from canonical Protobuf schemas. [Every applicable Google AIP rule](docs/API_CONFORMANCE.md) needs verification. A violation or missing evidence must block the build.
- **People and agents get the same answer.** Every [`byg` command](docs/CLI.md) should present one structured result as readable terminal output or versioned JSON.
- **Professional defaults should be automatic.** The [guided CLI builder](docs/CLI.md#guided-project-and-resource-creation) should design resources, relationships and services with standard types, fields and applicable API rules, leaving the author to decide the business logic. People can accept recommended choices; agents use the same planner as JSON.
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
| [Roadmap](ROADMAP.md) | All 15 platform areas, their dependencies and acceptance criteria |
| [CLI](docs/CLI.md) | Command discovery, structured output, diagnostics and incremental checks |
| [API conformance](docs/API_CONFORMANCE.md) | Mandatory Google AIP checks, compatibility and runtime evidence |
| [Documentation and releases](docs/DOCUMENTATION.md) | Generated Markdown, automatic changelogs and README badges |
| [Brand guide](docs/BRAND.md) | Name, official logos, typography and color |
| [Full specification v0.2](docs/SPECIFICATION.md) | All 25 sections, including the original examples and references |

## Open from the start

The design and development of Byg are public under the [Apache License 2.0](LICENSE). The compiler, runtime, CLI, standard library and official integrations are intended to remain open, including performance features.

[Contribute a design example](CONTRIBUTING.md) or [open an issue](https://github.com/byg-dev/byg/issues). A small program that exposes an ambiguous rule is especially useful right now.
