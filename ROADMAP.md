# Roadmap

**Current stage · Native bootstrap development.** See the [running subset](bootstrap/README.md) and [self-hosted CI](ci/README.md). There is no release date. These milestones describe evidence we need before moving on. The full acceptance cases and measurement plan are in [sections 21–24 of the specification](docs/SPECIFICATION.md#21-end-to-end-example-and-acceptance-checks).

## The full platform is the product

Design every part of Byg together from day one. Build in dependency order. Verify each component as soon as its inputs exist, then repeat the checks across components as they connect. The [original phases](docs/SPECIFICATION.md#23-implementation-roadmap) describe useful checkpoints. Work on one area can begin while another is still being designed.

## Platform architecture

All 15 areas are in scope from day one. The numbers identify related work. Dependencies determine implementation order, and each area produces evidence the others can use.

| Area | Depends on | Acceptance evidence |
| --- | --- | --- |
| 1. Language and grammar | Readability requirements, value and effect semantics | Accepted and rejected examples cover each rule. Readers can predict behavior and a handwritten parser recovers at the next declaration. |
| 2. Compiler and LLVM | Typed definitions, verified lowering and the [bootstrap path](docs/DECISIONS.md#byg-will-compile-itself) | Compare interpreter, debug and optimized output on macOS ARM64, Linux ARM64 and Linux x86-64. Rebuild the compiler from source and verify self-hosting. |
| 3. Runtime and memory | Ownership, layout, effects and task lifetimes | Verify borrowing, deterministic cleanup, cancellation, backpressure and bounded allocation under load. |
| 4. Standard library | Core types, runtime and capability contracts | Exercise collections, time, numeric operations and I/O across targets. Run standalone tools without service dependencies. |
| 5. Incremental build graph and caching | Stable definition identities, observed inputs and content digests | Compare clean and cached results after body, signature, schema, policy, fixture and toolchain edits. Explain every reuse decision. |
| 6. [CLI](docs/CLI.md), formatter, linter and editors | Shared syntax, semantics and diagnostics | Compare terminal and JSON results, including guided project and resource plans; verify formatting preserves behavior and check editor fixes against rejected examples. |
| 7. Testing, verification and contracts | Reference interpreter, effects, simulation and dependency tracking | Replay failures by seed, distinguish proofs from runtime checks and compare affected tests with complete runs. |
| 8. [Protobuf, Google AIPs and ConnectRPC](docs/API_CONFORMANCE.md) | Canonical descriptors, versioned rules and native transports | Reject noncompliance and unknown coverage. Exercise binary and JSON with independent clients. Verify each additional protocol separately. |
| 9. Persistence, concurrency and workflows | Typed queries, task scopes, storage and messaging guarantees | Exercise isolation, migrations, multi-replica races, replay and cache outages against real providers. |
| 10. Observability, security and audit | Auth policies, capability grants, operation identity and durable state | Trace failures across boundaries, test redaction and tenant isolation, and verify that required audit failure aborts the change. |
| 11. Package manager and official integrations | Module identity, version rules, provider contracts and provenance | Reproduce an offline locked build. Reject missing inputs, unauthorized effects or insufficient guarantees. Run provider conformance suites. |
| 12. Documentation and changelogs | Typed declarations, descriptors, revision comparisons and test evidence | Compare incremental Markdown with a clean render. Reject stale pages, unsupported release claims and misleading status badges. |
| 13. CI/CD, containers and Kubernetes | Verified builds, trusted caches, target profiles and environment policy | Measure CI cost, promote a tested OCI digest and exercise readiness, draining, migration compatibility and rollback. |
| 14. Numerical computing and AI/ML | Typed shapes, memory ownership and native interfaces | Test shape and device errors, numerical accuracy, transfer costs and supported kernels. Validate structured model outputs. |
| 15. Website, documentation portal and developer experience | Published references, versioned examples, CLI help and accessible design | Walk through installation, first program, diagnosis and navigation with a clean environment. Match every published example to its toolchain version. |

### Shared engineering work

- [ ] Define syntax, value semantics, ownership, effects, failures, contracts and task lifetimes. Ask unfamiliar readers to predict outcomes.
- [ ] Specify definition identities and how signatures, bodies, schemas, policies and evidence change independently. Include documentation, packages and deployment plans in the graph from the start.
- [ ] Map every applicable AIP clause to enforcement and tests. Specify capability, authorization, transaction, delivery, audit and compatibility guarantees.
- [ ] Define the Byg subset required by the Rust bootstrap and the independent reference interpreter. Set no-op and body-edit measurement targets before implementation.
- [ ] Verify compatibility, migrations, release provenance, security, governance and sustained benchmarks across supported versions and targets.

Develop tooling alongside each phase. Introduce [semantic linting](docs/DECISIONS.md#the-toolchain-must-explain-itself), editor diagnostics and a TextMate grammar with the first frontend. Generate Markdown from the first typed definitions. Add API pages with descriptor support and require `byg docs --check` in CI as each output becomes available. Changes should be visible in the [release review](docs/DOCUMENTATION.md).

Build the [guided project and resource planner](docs/CLI.md#guided-project-and-resource-creation) alongside CLI, canonical schema, provider and verification work. Share a versioned catalog of recommended fields, types and applicable API rules. Verify identical plans for human and JSON input, compatible extensions, safe migrations, no-op regeneration and complete policy and conformance evidence. Measure time to a verified resource, not simply time to write generated files.

Plan [README badges](docs/DOCUMENTATION.md#readme-badges) with project initialization, package metadata and release reporting. Each status must link to the evidence it describes.

## Reference applications validate the platform

The [ticket service, ledger and data pipeline](docs/APPLICATIONS.md) exercise different combinations of platform guarantees. They can evolve alongside the platform. None is a prerequisite for compiler development or a limit on scope. The ticket cases below preserve the detailed acceptance criteria from the original proposal.

### Check in a ticket once

`byg postgres` generates an offline installation script from a checked `admit` declaration. The [PostgreSQL reference tests](examples/admission) cover competing sessions, request replay after a crash, required audit and outbox writes, and duplicate delivery. Separate HTTP test processes exercise REST and Connect against the same database with synthetic scanner grants. The [local CLI test](examples/admission#try-a-real-admission-locally) uses a native PostgreSQL driver. Production authentication and a deployable service runtime remain open.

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
