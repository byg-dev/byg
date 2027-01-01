# Roadmap

**Current stage · Design and planning.** There is no release date. These milestones describe evidence we need before moving on. The full acceptance cases and measurement plan are in [sections 21–24 of the specification](docs/SPECIFICATION.md#21-end-to-end-example-and-acceptance-checks).

## The full platform is the product

Design every part of Byg together from day one. Build in dependency order. Verify each component as soon as its inputs exist, then repeat the checks across components as they connect. The [original phases](docs/SPECIFICATION.md#23-implementation-roadmap) describe useful checkpoints. Work on one area can begin while another is still being designed.

### Shared decisions

- [ ] Define readable syntax, value semantics, ownership, effects, failures, contracts and task lifetimes. Include accepted and rejected examples and ask unfamiliar readers to predict outcomes.
- [ ] Agree on stable definition identities and how signatures, bodies, schemas, policies and evidence change independently. Include documentation, packages and deployment plans in the graph from the start.
- [ ] Specify the versioned API profile, capabilities, authorization boundaries, transaction and delivery guarantees, audit requirements and compatibility rules.
- [ ] Define the Byg subset and dependencies needed to compile the production compiler with the Rust bootstrap. Identify the first compiler modules to exercise it.
- [ ] Confirm initial targets, source extension and reference execution model. Set no-op and body-edit measurement targets before implementation.

### Dependencies and evidence

| Area | Builds on | How we verify it |
| --- | --- | --- |
| Language and native compiler | Grammar, types, ownership and intermediate representation | Compare a reference interpreter with debug and optimized LLVM output. Check ABI, source locations and allocation budgets. Linux x86-64 is the proposed first target. |
| [Self-hosting](docs/DECISIONS.md#byg-will-compile-itself) | Rust bootstrap, compiler source in Byg, runtime, standard library and LLVM interface | Build from a clean checkout, compare Stage 1 and Stage 2 behavior and verify repeatable self-compilation. Benchmark edits to Byg's own compiler. |
| Runtime and standard library | Value layout, effects and task lifetimes | Exercise cancellation, backpressure, deterministic cleanup and bounded resource use. Run standalone programs without service infrastructure. |
| CLI, editor, formatting and lint | Shared syntax tree, type information and diagnostics | Compare human and machine output, check formatting preserves behavior and review proposed fixes against rejected examples. |
| Package manager and plugins | Module identity, capability grants and version rules | Reproduce an offline locked build and reject missing inputs, unauthorized effects or providers with insufficient guarantees. |
| APIs and clients | Canonical Protobuf descriptors, Google AIPs and runtime transports | Exercise Connect binary and JSON with independent clients. Check field evolution, annotations, errors and each additional protocol separately. |
| Persistence, caching and messaging | Provider contracts, typed queries and transactions | Test isolation, schema migrations, duplicate delivery, replay, tenant separation and cache outages against real providers. |
| Observability and audit | Shared operation identity, error taxonomy and committed state | Trace failures across boundaries, test redaction and verify that required audit failure aborts the associated change. |
| Testing and incremental CI | Definition graph, effect tracking and immutable inputs | Compare clean and cached results. Vary a fixture, policy, seed, compiler or target and check that all affected cases rerun. |
| Documentation and releases | Typed declarations, descriptors and verified results | Compare incremental Markdown with a clean render. Reject stale pages, unsupported release claims and misleading status badges. |
| Packaging and deployment | Verified artifacts, runtime capabilities and environment policy | Promote a tested OCI digest. Exercise Kubernetes readiness, draining, migration compatibility and rollback. |
| Numerical computing and ML | Typed shapes, memory ownership and native interfaces | Test shape and device errors, numerical accuracy, transfer costs and supported kernels. |
| Stability and maintenance | Conformance evidence across supported versions and targets | Review compatibility, migrations, release provenance, security, governance and long-running benchmark results. |

Develop tooling alongside each phase. Introduce [semantic linting](docs/DECISIONS.md#the-toolchain-must-explain-itself), editor diagnostics and a TextMate grammar with the first frontend. Generate Markdown from the first typed definitions. Add API pages with descriptor support and require `byg docs --check` in CI as each output becomes available. Changes should be visible in the [release review](docs/DOCUMENTATION.md).

Plan [README badges](docs/DOCUMENTATION.md#readme-badges) with project initialization, package metadata and release reporting. Each status must link to the evidence it describes.

## Reference applications validate the platform

The [ticket service, ledger and data pipeline](docs/APPLICATIONS.md) exercise different combinations of platform guarantees. They can evolve alongside the platform. None is a prerequisite for compiler development or a limit on scope. The ticket cases below preserve the detailed acceptance criteria from the original proposal.

### Check in a ticket once

Two scanners present different requests for one unused ticket. Run them first in a single process, then across replicas against the same transactional database. Kill the winner after commit and before response. Retry its request on another replica.

| Test | Required observation |
| --- | --- |
| Valid authorized request | One persisted transition with a timestamp and an audit receipt |
| Missing identity or permission | Canonical failure and no mutation or unauthorized disclosure |
| Malformed name from an authorized caller | Structured field violation |
| Concurrent distinct requests | One winner and one state-dependent failure |
| Same key, same intent | Original durable result, even after response loss |
| Same key, changed intent | Rejection without another mutation |
| Required audit write fails | No state change, success receipt or published event |
| Duplicate event delivery | One durable consumer effect |

### Reserve the last ticket

Start with one unit of inventory and two eligible buyers. Give them different request IDs. Run both against separate replicas, then race payment confirmation with expiry.

- Only one buyer can hold the last unit. Insufficient quantity returns `NotAvailable`. Unrelated inventory can progress concurrently.
- Retrying the same request or payment callback cannot create another hold or charge. A timed-out payment leaves recoverable workflow state.
- A stale expiry worker cannot release a confirmed purchase. The application chooses hold duration and compensation policy.
- Simulate delayed, missing and duplicate invalidations, stale reads and tenant changes. A cached balance cannot authorize a sale.
- Demonstrate a durable audit receipt, redacted telemetry and idempotent delivery after restart.

## GitHub language recognition follows adoption

Make syntax highlighting useful locally from the start. Once independent projects use Byg, review [Linguist's submission guide](https://github.com/github-linguist/linguist/blob/main/CONTRIBUTING.md#adding-a-language) and its [usage criteria](https://github.com/github-linguist/linguist/blob/main/CONTRIBUTING.md#language-extension-and-filename-usage-requirements). Prepare a compatible grammar, licensed real-world samples and evidence of adoption. Propose `#007AFF` for Byg. GitHub recognition is a separate upstream decision.

## How to measure progress

Publish the hardware, versions, inputs, commands and correctness checks for each comparison. Measure cold and warm runs separately. Include no-op, formatting, body, signature, shared schema, policy, fixture and toolchain changes. Report the work performed, reused and left unverified.

Track first-pass agent success on held-out tasks, time to a verified change, P50/P95/P99 feedback latency, CI CPU and cost, peak memory, service tail latency and oversells. A faster run that dropped a required check fails the comparison.

## Decisions still open

The package manifest, distribution trust model, solver, plugin certification process, cache retention, deployment format, benchmark thresholds, contribution governance, security reporting and release process need proposals. The design is open for [feedback](CONTRIBUTING.md).
