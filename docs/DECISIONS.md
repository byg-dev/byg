# Design decisions

**January 1, 2027** · These are design commitments. Each requires evidence before it becomes a claim about a working toolchain.

## What the compiler can know

The [project's north star](../README.md) applies to every feature. The compiler is the authoritative source of engineering knowledge about the application. It tracks declared rules, dependencies, effects and the evidence behind each guarantee. It must distinguish what it proved, what needs a runtime check, what was tested and what remains unknown.

Business intent belongs to the author. A balanced entry can still credit the wrong account. Byg must never infer who deserves the credit, grant missing permissions or invent an explanation for a decision. A missing required policy is an error. A missing rationale stays unspecified.

Readability is a condition for accepting syntax. Ask a reader unfamiliar with Byg to predict an ordinary operation's outcome from the source and its policies. If that requires reconstructing borrow lifetimes, scheduler internals or generated handlers, revise the design.

## Readable collections and comparisons

Write `List of Integer` for the type and `empty list of Integer` for a new value. Use `add value to kept` to update a named mutable list. The operation has the same ownership and snapshot rules as assigning the result of `append`. A saved copy keeps its previous elements. An immutable target or the wrong element type fails checking.

Word comparisons use the existing precedence and type rules. For example, `if price is at least 10` accepts 10 and `if price is above 10` excludes it. The compiler recognizes these phrases only where the grammar permits them. Identifiers such as `above` and `empty` remain available.

Old collection syntax remains readable by both compilers. The formatter migrates it after verifying that the program has the same syntax tree. The [bootstrap guide](../bootstrap/README.md#build-a-list-at-runtime) shows the supported forms.

## Make each change of state visible

`remaining is held minus 1` introduces a new fixed value. `decrease held by 1` changes the existing count. Byg infers types, checks access and lowers both forms to checked native arithmetic. The distinction between calculating and changing a value stays visible in the source.

An adjustment resolves the target once, checks every index and evaluates the amount before committing the new integer. `decrease seats[row].held by count` is valid for a mutable integer field. `decrease held by true` fails type checking. Nothing in the spelling implies a lock or a particular inventory policy.

## Design and build the full platform together

The product includes the compiler, runtime, CLI, package manager, API and storage layers, observability, testing, documentation and deployment from the outset. Define their shared contracts together, implement in dependency order and continuously verify the interactions. A change to an effect declaration, for instance, can change package grants, lint findings, test eligibility, generated Markdown and deployment requirements.

The [reference applications](APPLICATIONS.md) exercise those interactions throughout development. They neither determine the scope of Byg nor block work on the compiler. A capability outside all three examples still belongs on the roadmap and needs independent tests.

## Engineering baseline

| Decision | Commitment |
| --- | --- |
| Project | One public monorepo for all [15 platform areas](../ROADMAP.md#platform-architecture), under Apache 2.0 |
| Source and command | `.byg` source files and one [`byg` CLI](CLI.md) for people, agents and CI |
| Compiler | Minimal Rust bootstrap, then a self-hosted production compiler written in Byg. Use Byg for the standard library and tooling wherever practical. |
| Native backend | LLVM throughout, with direct native code generation |
| Initial targets | macOS ARM64, Linux ARM64 and Linux x86-64. Verify each target independently before advertising support. |
| Frontend | Handwritten parser with precise source spans and recovery. After a malformed declaration, diagnose independent errors in later definitions without generating executable code from broken input. |
| Incremental compilation | Track dependencies at definition level from the first compiler. Separate signatures, effects, layout, bodies and behavior. |
| Correctness | Run the same programs through a reference interpreter and native debug and optimized builds. Compare results and failures with independently specified expectations. |
| Public APIs | Canonical Protobuf, mandatory [Google AIP conformance](API_CONFORMANCE.md) and ConnectRPC |

## Byg will be developed in public

The language, specification, roadmap, benchmarks and engineering discussion belong in the open. Apache 2.0 is the project license. The compiler, runtime, CLI, standard library and official integrations should all be available on the same terms. A faster proprietary compiler tier would undermine the ability to reproduce results.

Optional hosted builds, shared caching, managed services and support are possible ways to sustain the project. Local builds, verification and deployment must remain useful without a hosted account. Commercial plans, governance and release authority are still open.

## Code should read like a precise instruction

Use indentation, a small vocabulary and one canonical spelling. Infer routine information when there is exactly one valid answer. Show the inferred operation on request. Ambiguous phrases fail with a diagnostic that points to the competing definitions.

- A standard operation such as `get Venue` takes its identity and result from the canonical resource schema.
- `require available tickets` is meaningful only when a Boolean predicate defines it. A count has no implicit truth value.
- A library can define `reserve` with typed inputs, effects, failures and concurrency guarantees. A new domain verb needs a definition.
- The compiler never consults a language model to guess the program's meaning.

## Byg owns its semantics

Build a dedicated parser, semantic model, checker, typed intermediate representation, runtime and standard library. Lower checked programs directly to LLVM for native code generation. The language used to implement the compiler does not change the meaning of a Byg program.

Ordinary values have one owner. A plain parameter borrows for reading, `change` grants exclusive access for the call, and `take` transfers ownership. Infer lifetimes where safe and explain rejected access at the relevant source locations. Explicit shared ownership and opt-in managed regions come later. They must respect allocation and garbage-collection boundaries.

Effects expose access to storage, clocks, network, randomness, secrets and other capabilities. Every declared failure must be handled or propagated. Scoped tasks finish or cancel before their owner exits. Show which invariants have proofs, which have runtime checks and which remain unverified.

## Byg will compile itself

Self-hosting is an architectural requirement from day one. The production compiler will be written in Byg. Rust provides the starting point. LLVM remains the native backend throughout. These stages describe how to build a compiler, independently of the platform delivery schedule.

| Stage | What runs | What it builds |
| --- | --- | --- |
| 0 | A pinned Rust toolchain | A small native Byg compiler written in Rust that emits LLVM IR |
| 1 | The Stage 0 compiler | The first native build of the production compiler from its Byg source |
| 2 | The Stage 1 compiler | A fresh build of the same production compiler from the same Byg source |

Keep Stage 0 small by specifying the subset of Byg needed to build the compiler and its dependencies. Include the required runtime, standard library and LLVM interface in the build plan. Every feature used by the compiler must be available to the compiler building it. Exercise this rule early with real compiler modules. Stage 0 must diagnose unsupported constructs explicitly.

### How to verify the handoff

1. **Start clean.** Build from a checkout with no installed Byg compiler or existing build cache. Pin the source revision, Rust toolchain, LLVM, linker, dependencies, target and build options. Record commands and artifact digests.
2. **Compare behavior.** Give Stages 1 and 2 the same independently maintained valid and invalid programs. Check acceptance, diagnostic codes and spans, observable program output and failures against expected results. Include the compiler's own source. A discrepancy blocks the handoff.
3. **Check reproducibility separately.** Have Stage 2 rebuild the same source with identical inputs. Compare that artifact with Stage 2 byte for byte on the reproducible target. Repeat the clean bootstrap in a separate checkout. Record and investigate any difference. Matching binaries alone cannot rule out a compiler bug shared by both builds.
4. **Measure everyday work.** Edit one compiler function, then a shared type. Compare warm checks, affected tests and generated documentation with clean runs. Track latency, memory, rechecked definitions and reuse reasons. Review whether compiler engineers can express ordinary operations clearly in Byg.

After the handoff, develop the production compiler in Byg. Keep the Rust bootstrap source and the pinned path to each release available. When the compiler starts using a newer language feature, preserve a reproducible route from Stage 0 through any required intermediate compiler versions. A new checkout must never depend on an unexplained prebuilt Byg binary.

## New projects follow one path

One formatter, resolver, compiler, verifier, build graph and deployment workflow should make a fresh project predictable. Prefer the standard library, then certified packages, then explicitly authorized community dependencies. Pin versions and content, isolate capabilities and keep package updates separate from ordinary builds.

The platform provides auth enforcement, transaction machinery, retries, outbox delivery, validation, caching, telemetry and audit. Authors supply permissions, commercial rules, state invariants, retention and consistency requirements. Missing policy must stop the operation.

Existing systems can adopt one service at a time through Protobuf, ConnectRPC, gRPC, HTTP, events and carefully specified native library boundaries. Preserve the existing wire contract. Prioritize a small, well-defined native interface for reuse across languages before adding language-specific integrations.

## Professional defaults are built into creation

The [guided CLI builder](CLI.md#guided-project-and-resource-creation) is part of the platform, not an optional template library. Project, resource, service, field and relationship creation should offer the recommended configuration first. It derives standard types, fields, methods and infrastructure from checked rules, explains each choice and allows compatible extensions. People answer guided questions; agents provide the same decisions through versioned JSON.

The compiler and planner share one semantic model and mandatory AIP rule catalog. Byg supplies repeatable engineering mechanics and refuses incomplete or incompatible contracts. The author supplies permissions, privacy, lifecycle and business policy. Preview the complete change, including compatibility and migration impact, before applying it. Generation must not overwrite authored behavior, authorize an operation or silently change live data.

## The schema is authoritative

Apply Google AIPs, standard Google types, Protobuf and ConnectRPC together. For a new resource, generate a reviewable canonical schema once. For an existing service, consume its schema directly. Preserve imported options, field behavior, HTTP bindings and resource annotations through analysis and generation.

Use one typed failure vocabulary and permanent reason numbers. Separate the reason from the canonical transport code, and include only authorized context. A sold-out resource yields `NotAvailable` with `FAILED_PRECONDITION`. A temporary service outage yields `ServiceUnavailable` with `UNAVAILABLE`. Retry policy depends on the operation, idempotency and deadline. Expose useful structured diagnostics without leaking secrets.

## Correctness must survive more than one process

A database constraint or conditional transition protects the resource across replicas. State, required audit receipt, idempotency result and outbox entry commit together. Separate durable event identity from delivery attempts. Consumers deduplicate after a crash. Never hold a database transaction open across a payment call.

Adapters declare isolation, durability, limits, cancellation and delivery guarantees. Reject a provider that cannot meet the requested contract. PostgreSQL is the first proposed transactional provider. Kafka, ClickHouse, Prometheus, Grafana and Sentry illustrate separate integration roles. OpenTelemetry provides common signals. An operational log cannot stand in for a durable audit receipt.

## Speed includes the cost of verification

Measure native runtime, memory use, edit latency and CI cost independently. Compare equivalent workloads against Rust, Blood, C++ and Go where applicable. Publish baseline inputs and regressions. Performance parity is a target.

| Layer | Reuse rule |
| --- | --- |
| Compiler | Track signatures, bodies, effects, layout, generated output and dependencies independently. A body edit can affect an inlined caller even when its type check stays valid. |
| Tests | Reuse a passing verdict only with complete matching inputs, including transitive behavior, fixtures, target, toolchain, policy and seed. Rerun tests with uncontrolled state. |
| CI | Share verified immutable artifacts across workspaces. Isolate untrusted writers and periodically compare clean and cached results. Promote the tested artifact by digest. |
| Runtime | Prefer safe layout, borrowing and bounded allocation. Measure the benefit before memoizing pure computations. |
| Service | Bind cache entries to authorization, tenant, policy, freshness and invalidation. An inventory decision always uses authoritative transactional state. |

## The toolchain must explain itself

Every command follows the [CLI contract](CLI.md). Render human and versioned `--json` output from one structured result. Support native debugging, source maps, stack traces and profiling early.

[Generated Markdown and semantic changelogs](DOCUMENTATION.md) must use the same dependency graph. A reviewer should be able to follow a public method from contract to policy, state transition, observed effects and test evidence.

The planned formatter, linter, editor and documentation generator share the compiler's understanding of a program. Each has a distinct job.

| Tool | Responsibility |
| --- | --- |
| `byg format` | Apply one canonical layout while preserving meaning. |
| `byg lint` | Enforce the official style, API conventions and architecture rules. Identify avoidable work such as a separate database query per item. Show the evidence and offer a precise correction when safe. |
| `byg check` | Reject invalid types, ownership, effects, contracts and capability combinations. Mandatory checks remain active even if someone skips lint. |
| `byg docs` and `byg docs --check` | Generate Markdown from typed definitions and Protobuf contracts, then detect drift in CI without rewriting files. |

Editors and agents should see the same rule IDs, source ranges and corrections as the CLI. A safe fix can change formatting. It cannot pick an account, change a retention policy or decide which events to discard.

## Numerical computing belongs in the platform

Typed tensors, shape checking, inference, data processing, embeddings and structured model calls share the same ownership, capability and deployment rules. Reuse established compute kernels. Verify device transfers, numerical accuracy and resource budgets independently of the service examples.
