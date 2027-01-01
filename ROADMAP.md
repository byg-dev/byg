# Roadmap

**Current stage · Design and planning.** There is no release date. These milestones describe evidence we need before moving on. The full acceptance cases and measurement plan are in [sections 21–24 of the specification](docs/SPECIFICATION.md#21-end-to-end-example-and-acceptance-checks).

## First milestone · Agree on the rules

Before starting the compiler, turn the illustrative syntax into a small, testable specification. Each accepted rule needs a valid example, a rejected example and an explanation a human or agent can use.

- [ ] Define the grammar, indentation, identifiers, precedence, formatter behavior and source extension.
- [ ] Specify value layout, checked arithmetic, borrowing, moves, mutation, cleanup and task cancellation.
- [ ] Define effect inference, declared failures, contract enforcement and the boundary between proof and runtime checks.
- [ ] Pin the API profile, shared types, error registry and compatibility rules. Define how schema-derived operations resolve.
- [ ] Define the transactional capability, authorization policy, idempotency scope, audit requirements and outbox semantics for the reference service.
- [ ] Write executable acceptance tests for the two workflows below. Keep the tests independent of the implementation.
- [ ] Specify definition identity, invalidation, dependency evidence and diagnostic formats. Set initial no-op and body-edit measurement targets before implementation.
- [ ] Choose a bootstrap language and confirm the proposed Linux x86-64 target. Document the reference execution model for comparison with LLVM.

## First application · TicketService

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

## Delivery sequence

| Phase | Deliverable | Evidence required |
| --- | --- | --- |
| 0 | Language semantics and reference fixtures | Accepted and rejected examples cover every MVP rule |
| 1 | Parser, formatter, typed IR, CLI and LLVM backend | Useful programs run natively on Linux x86-64. Reference, debug and optimized outcomes agree. |
| 2 | Ownership, effects, contracts, scoped tasks and incremental verification | Invalid programs fail locally. Affected checks agree with full runs. Reuse decisions are explainable. |
| 3 | Canonical Protobuf and unary ConnectRPC | Standard clients interoperate in binary and JSON. Annotations survive round trips. Breaking field changes fail. |
| 4 | PostgreSQL, authorization, workflows, audit, caching, telemetry and Kubernetes | Both workflows survive contention, cancellation, crash and retry on separate replicas. |
| 5 | Reproducible builds and shared CI cache | Clean and cached builds agree. Trusted provenance, locked inputs, CI costs and benchmark budgets are demonstrated. |
| 6 | More transports, providers and targets | Conformance suites cover each supported combination. |
| 7 | Numerical computing and ML | Shape errors are rejected and numerical accuracy, portability and resource use are measured. |
| 8 | Stable platform | Compatibility, migration, security review, governance and sustained benchmark evidence support a release. |

Develop tooling alongside each phase. Function documentation starts with typed definitions. API documentation follows descriptor support. Changes to either should be visible in the [release review](docs/DOCUMENTATION.md).

## How to measure progress

Publish the hardware, versions, inputs, commands and correctness checks for each comparison. Measure cold and warm runs separately. Include no-op, formatting, body, signature, shared schema, policy, fixture and toolchain changes. Report the work performed, reused and left unverified.

Track first-pass agent success on held-out tasks, time to a verified change, P50/P95/P99 feedback latency, CI CPU and cost, peak memory, service tail latency and oversells. A faster run that dropped a required check fails the comparison.

## Decisions still open

The package manifest, distribution trust model, solver, plugin certification process, cache retention, deployment format, benchmark thresholds, contribution governance, security reporting and release process need proposals. The design is open for [feedback](CONTRIBUTING.md).
