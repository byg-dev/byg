# Google AIP conformance

**Design requirement · Mandatory for every Byg public business API.** The compiler, build and CI must reject a violation or any gap in required evidence. This policy supersedes the exception language in sections 10.2 and 24 of the [original specification](SPECIFICATION.md). The bootstrap enforces a subset of the rules and blocks all service builds pending complete evidence.

## What works today

The [offline API commands](../bootstrap/README.md#test-a-get-handler-offline) compile local schemas and [pinned Google imports](../bootstrap/google/README.md) into descriptors. `byg api inspect` reports the descriptor digest, rule revision, messages, resources, methods, routes and known violations. The bootstrap checks selected Get and List declarations, field behavior, version prefixes, resource patterns, HTTP bindings and pagination. It currently expects both methods on the same service for ordinary collections. The supported patterns alternate collections and IDs. Unsupported forms still need review.

`byg api request` builds a binary Connect request from a supported GET path. `byg api test` exercises a typed Get or List handler and compares three execution modes before serializing its response. The [integration tests](../bootstrap/tests/conformance/api.rs) include independent wire expectations, typed failures and invalid inputs.

[Loopback tests](../bootstrap/README.md#verify-a-get-handler-over-local-http) send a resource-oriented GET and unary Connect JSON and Protobuf POSTs over HTTP/1.1 to the same compiled handler. They compare the typed result and verify both error formats for a missing resource or invalid page. Separate [curl tests](../bootstrap/src/api/loopback/interop.rs) check Get and List over a private Unix socket using fixed HTTP requests and Protobuf bytes. A token obtained through REST must also work with both Connect encodings.

The [bounded List provider](../bootstrap/README.md#page-through-a-collection) exercises top-level and parent-scoped collections, changed page sizes, the last page, duplicate names, stale tokens and the ticket fixture's size policy. It rebuilds the ordered snapshot on each invocation. List can read an array of typed records or use the indexed provider. Both must produce identical wire results and accept the same continuation token for identical snapshots. Generated client interoperability, deployed transports, authorization, filtering, persistence and pagination under concurrent writes remain unverified.

The [admission profile](../examples/admission#check-the-api-binding-offline) checks a root resource's unary custom POST, name reference, request ID format, validation flag and timestamp receipt. These checks cover selected conditions in AIP-127, 136, 142, 155, 163, 202 and 203. Byg round-trips the request through Connect JSON and binary Protobuf. The isolated HTTP test covers grant checks before body validation, structured errors, concurrent writes and retry after losing a response. The CLI and multi-process tests share a native PostgreSQL adapter. A private observer checks committed state independently of the scanner. These workers use test grants and cannot be deployed.

`byg api changes` compares descriptor snapshots. It flags removals, renumbering, field format changes, type changes, new required inputs on existing messages and changes to existing routes or signatures. It cannot infer behavioral compatibility. Reports and generated Markdown retain an incomplete status. `byg api check` always returns a nonzero exit, including BYG5001 when the available checks find no violations.

The external tool checks below remain necessary. On the ticket fixture, Buf's default `RPC_RESPONSE_STANDARD_NAME` rule expects `GetTicketResponse`. [AIP-131](https://google.aip.dev/131) requires `Ticket` directly. The fixture keeps the AIP shape. The tool conflict remains unresolved and no rule has been disabled.

## What a passing result means

For the exact contract, implementation, target, provider and policy under review, every applicable requirement in the pinned Google API Improvement Proposals must have current, passing evidence. Byg enforces both **must** and **should**, including their negative forms. A conditional rule applies when its stated conditions hold. If applicability is uncertain, verification remains incomplete.

Start the design inventory from [the reviewed upstream snapshot](https://github.com/aip-dev/google.aip.dev/tree/b78e92a9bfdaa03013e32325ba84068ebc570cd8). Pin the upstream revision, rule inventory, validation tools and generated runtime together in the project lock. Upgrade explicitly, publish the rule changes and invalidate affected evidence. A pin identifies the rules being enforced. It cannot remove a rule that applies.

Each inventory entry must identify the AIP and clause, scope, applicability test, enforcement mechanism, positive and negative examples and required evidence. Account for every clause. A missing entry, unsupported construct, unresolved import or unknown applicability blocks success. Only conditions defined by the AIP can establish that a rule is outside scope. Record the reason.

No project waivers, warning-only modes, inline suppressions or disabled rules. A local configuration change cannot weaken CI. The same requirements apply to generated, imported and handwritten contracts.

## How Byg must enforce it

1. **Generate compliant contracts.** For a new API, derive the standard resource and operation shapes and commit the canonical Protobuf schema. For an existing API, load its canonical schema with all imports and annotations. Generate service interfaces, clients, validation, ConnectRPC bindings and documentation from those descriptors.
2. **Check the declarations.** Resolve resources, methods, types, field behavior, error mappings and capabilities. Run Google API Linter with every rule enabled and `--ignore-comment-disables --set-exit-status`, plus `buf lint` and `check_foundation.py` in strict mode. Verify the descriptors and generated outputs independently of source spelling.
3. **Check evolution.** Run `buf breaking` against the trusted published baseline. Also compare source and behavioral commitments such as names, defaults, required inputs and error meanings. For a first publication, record the initial baseline explicitly. Missing history for an existing API is an error. Preserve published interfaces under AIP-180. If conformance requires a breaking change, block the incompatible release and require a compatible migration or new major version.
4. **Verify behavior.** Generate runtime guards and run contract tests against the actual handler, transport and relevant provider. Validate authorization order, pagination, retries, field masks and standard error details with independent clients. Use isolated test artifacts to exercise the runtime before any build is accepted.
5. **Require the same verdict everywhere.** `byg check`, `byg build` and CI must obtain every required result, even if `byg lint` was never invoked. Reuse trusted passing evidence only when all relevant inputs match. Run missing checks automatically. If evidence cannot be obtained, fail and prevent promotion.

## Examples of evidence

These examples illustrate the required inventory. A complete clause inventory is still engineering work.

| Rule | Evidence required | Reject or block |
| --- | --- | --- |
| [AIP-121](https://google.aip.dev/121), [122](https://google.aip.dev/122), [123](https://google.aip.dev/123) | Resolve resource types, patterns, identifiers, references and required methods consistently. | A method refers to a different resource type than its name pattern identifies. |
| [AIP-127](https://google.aip.dev/127), [130](https://google.aip.dev/130), [131](https://google.aip.dev/131)–[136](https://google.aip.dev/136), [203](https://google.aip.dev/203) | Validate each method's request and response, HTTP binding and field behavior against its operation category. | A Get returns an invented wrapper, or a request field lacks required behavior annotations. |
| [AIP-132](https://google.aip.dev/132), [158](https://google.aip.dev/158), [160](https://google.aip.dev/160) | Inspect pagination and filter descriptors. Exercise page boundaries, opaque tokens, changed arguments and invalid filters. | A List declares paging but ignores the page size, or accepts an invalid field in a typed filter. |
| [AIP-134](https://google.aip.dev/134), [161](https://google.aip.dev/161) | Check the optional `google.protobuf.FieldMask update_mask` and exercise partial writes against stored values. | Updating one selected field overwrites an unrelated field. |
| [AIP-151](https://google.aip.dev/151) | Verify operation type, response and metadata annotations, Operations service and terminal behavior. | A long-running method uses a private operation wrapper or loses its terminal failure. |
| [AIP-155](https://google.aip.dev/155), [193](https://google.aip.dev/193), [211](https://google.aip.dev/211) | Replay a request after response loss. Exercise access checks before validation and round-trip canonical codes and typed error details. | A duplicate applies the mutation twice, a denied caller learns validation details, or an error lacks `ErrorInfo`. |
| [AIP-180](https://google.aip.dev/180), [185](https://google.aip.dev/185) | Compare a published contract and run old clients against the candidate. | A field is renumbered, a default changes meaning or a new required input breaks an old client. |

## A schema can pass lint while a service fails

Suppose `ListTickets` defines every pagination field correctly. An authorized client requests a page size of two from five tickets. The handler returns all five. The static checks pass. The runtime case violates the requested maximum, so the overall verdict must fail. If the test provider is unavailable and there is no valid evidence, the verdict is incomplete and also blocks the build.

Both [terminal and JSON output](CLI.md) must identify the operation, AIP clause, source location when available, expected and observed behavior, evidence source and correction. Distinguish a known violation from an unverified obligation. A passing test establishes evidence for the exercised conditions. Report those limits with the result.
