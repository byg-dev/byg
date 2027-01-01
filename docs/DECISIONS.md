# Design decisions

**January 1, 2027** · These are design commitments. Each requires evidence before it becomes a claim about a working toolchain.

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

Build a dedicated parser, semantic model, checker, typed intermediate representation, runtime and standard library. Lower checked programs to LLVM for native code generation. A bootstrap language is an implementation choice. User programs must never depend on translation through another high-level language.

Ordinary values have one owner. A plain parameter borrows for reading, `change` grants exclusive access for the call, and `take` transfers ownership. Infer lifetimes where safe and explain rejected access at the relevant source locations. Explicit shared ownership and opt-in managed regions come later. They must respect allocation and garbage-collection boundaries.

Effects expose access to storage, clocks, network, randomness, secrets and other capabilities. Every declared failure must be handled or propagated. Scoped tasks finish or cancel before their owner exits. Show which invariants have proofs, which have runtime checks and which remain unverified.

## New projects follow one path

One formatter, resolver, compiler, verifier, build graph and deployment workflow should make a fresh project predictable. Prefer the standard library, then certified packages, then explicitly authorized community dependencies. Pin versions and content, isolate capabilities and keep package updates separate from ordinary builds.

The platform provides auth enforcement, transaction machinery, retries, outbox delivery, validation, caching, telemetry and audit. Authors supply permissions, commercial rules, state invariants, retention and consistency requirements. Missing policy must stop the operation.

Existing systems can adopt one service at a time through Protobuf, ConnectRPC, gRPC, HTTP, events and carefully specified native library boundaries. Preserve the existing wire contract. Prioritize a small, well-defined native interface for reuse across languages before adding language-specific integrations.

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

Provide concise human output and stable machine-readable diagnostics, including source ranges, related locations, suggested fixes and verification scope. Let agents inspect definitions, callers, effects, dependency changes and test selection. Support native debugging, source maps, stack traces and profiling early.

[Generated Markdown and semantic changelogs](DOCUMENTATION.md) must use the same dependency graph. A reviewer should be able to follow a public method from contract to policy, state transition, observed effects and test evidence.

## Keep the ecosystem in scope without delaying the first proof

Plan for typed tensors, shape checking, inference, data processing, embeddings and structured model calls. Reuse established compute kernels. Broader training and accelerator support follow a reliable native core and a working service. The [roadmap](../ROADMAP.md) defines the sequence.
