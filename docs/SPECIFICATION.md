**Version:** 0.2 design specification\
**Status:** Agreed design direction; proposed architecture, not an implemented language\
**Date:** 1 January 2027\
**Working name:** Undecided; `lang` is a placeholder for the CLI and examples.

# 1. Vision

Build a new, general-purpose, natively compiled programming language and coherent developer platform designed for a future in which agents write most software and humans remain responsible for its intent.

The language must make correct systems the path of least resistance. Human-readable source, strict semantics, native performance, a single canonical API architecture, and incremental verification are all core requirements. Developers and agents should write domain models, business rules and explicitly stated invariants, not spend their time selecting frameworks, designing inconsistent APIs, implementing infrastructure plumbing, or repairing predictable CI failures.

**Product thesis:** freedom in business logic, almost no freedom in infrastructure. The compiler and standard toolchain make routine engineering decisions once. The result should read naturally to humans, be predictable for agents and produce binaries competitive with Rust, Blood and C++ on representative workloads.

**Standardize mechanisms; let developers define policies.** The compiler and first-party platform provide the machinery; the author specifies the business intent. Human readability, compile-time feedback, runtime efficiency, caching and auditability are product features, not optional conventions.

There is an important boundary: a compiler cannot infer the intended business rules or prove every arbitrary program correct. This system must eliminate errors by construction where possible, reject violations of declared contracts, and expose unproved obligations instead of pretending that a passing build proves all correctness.

# 2. Binding design principles

The following are requirements for the platform. MUST denotes a mandatory decision; SHOULD denotes the preferred default; MAY denotes an explicitly supported extension. Syntax examples in this specification are proposals for the new language, not existing executable syntax.

- **R1 — Own language.** Build a dedicated parser, semantic model, checker, compiler, runtime and standard library. Generate native machine code through LLVM; do not transpile the language into Go, Rust or C++. A temporary implementation language for the bootstrap compiler is allowed, but not a dependency of user application semantics.

- **R2 — Readable and precise.** Use a controlled English-like syntax with a small canonical vocabulary, indentation-defined blocks, minimal punctuation and safe inference. Omit redundant types, parameters and plumbing whenever meaning can be determined uniquely from the schema, context and type system. Reject ambiguity rather than guessing; source is never interpreted by an LLM at compile time.

- **R3 — Strict by default.** Nullability, mutation, sharing, failures, effects, security, transaction boundaries and concurrency must be explicit or safely inferred. Omitted information must not create an unsafe default.

- **R4 — Native performance by default.** No obligatory garbage collection, dynamic dispatch or heap allocation for ordinary value types. Prefer optimized compiler/runtime defaults, automatic safe optimization, bounded resource use and enforced regression budgets. Performance parity with Rust, Blood and C++ is an engineering target, not a feature claim.

- **R5 — API-first.** All public business APIs follow a versioned Google AIP profile, Protobuf contracts, canonical error codes and the Connect RPC protocol. Generated code is not hand-edited.

- **R6 — One sanctioned workflow.** One formatter, one package manager, one compiler, one test/verification runner, one dependency/build graph and one deployment workflow. The platform is configurable where deployments genuinely differ, not in how each team implements basic plumbing.

- **R7 — Verifiable infrastructure.** Plugins implement typed capability contracts. They cannot silently weaken isolation, transactions, error handling or delivery guarantees.

- **R8 — Agent first, human accountable.** Structured diagnostics, incremental analysis, reproducible tests, minimal boilerplate, generated documentation, and clear human-reviewable contracts.

- **R9 — Secure and economical by design.** Capability-limited dependencies; immutable build inputs; no default secrets in source or logs; selective CI with evidence, not blindly skipped tests.

- **R10 — Compatibility.** Stable source, binary and wire contracts must be versioned separately. Breaking changes require an explicit migration or major version.

- **R11 — Incremental by construction.** The unit of semantic verification and test dependency tracking is the definition and its observed inputs, not merely a file or Git diff. Valid previous results are reused; uncertain impact expands verification.

- **R12 — Batteries included, policy supplied.** Provide standard resource operations, transactions, scheduling, persistence, caching, errors, audit, telemetry, transport and deployments once. Provide reusable domain capabilities in official libraries. Developers supply authorization, commercial rules, state invariants, consistency and retention requirements; the compiler cannot invent them.

- **R13 — One error language and first-class audit.** All failures use a standard typed taxonomy and canonical protocol mapping. Generate structured logs, traces and metrics; for audit-required changes, persist a reliable audit record with business state, with safe redaction and access/retention policies.

# 3. What we take from existing languages

| System | Strength to preserve | Pain to address |
| - | - | - |
| Go | Straightforward services, pragmatic concurrency, fast builds and mature protobuf ecosystem | Repetitive error plumbing; unconstrained goroutines; GC overhead; weakly enforced domain and API invariants |
| Rust | Native performance, ownership, exhaustive matching, memory and thread safety | Lifetime and borrow-checking complexity, many competing abstractions, build cost in large projects |
| Blood | Fast, fine-grained incremental checks; explicit effects; structured concurrency and built-in verification | New ecosystem and changing APIs; ownership/effect learning curve; incomplete production API integrations |
| Rattle | Contracts and machine-checked proof obligations | Proof burden, incomplete ecosystem, limited platform support and research-preview status |
| C++ | Predictable data layout, SIMD, low-level hardware access and optimised libraries | Complexity, undefined behaviour and safety pitfalls |

We deliberately do not invent a new system simply to make the syntax prettier. The strongest advantage is combining understandable source, restricted choices, a strong compiler, a full service platform and economical execution.

Reference designs: [Go GC guide](https://go.dev/doc/gc-guide), [Rust compiler guide](https://rustc-dev-guide.rust-lang.org/backend/codegen.html), [Blood](https://github.com/anomalyco/blood), [Rattle](https://github.com/anthropics/rattle). These are influences, not dependencies or performance claims.

# 4. Language surface and grammar

The surface must be legible to a software engineer who is not familiar with the language. Prefer descriptive keywords, indentation and inferred structure to punctuation-heavy declarations. A human should be able to read a service and describe exactly what it does, without inspecting its generated infrastructure.

## 4.1 Illustrative syntax

```text
module commerce.support

record Account
    name as ResourceName<Account>
    balance as Money<DKK>

function total(first as Account, second as Account) returns Money<DKK>
    return first.balance + second.balance

function can_transfer(account as Account, amount as Money<DKK>) returns Bool
    return amount > 0 and account.balance >= amount

function credit(change account as Account, amount as Money<DKK>)
    require amount > 0
    add amount to account.balance
```

This example demonstrates the proposed language vocabulary. It is not production-ready financial logic: persistence, authorization, idempotency, external settlement and atomicity are specified separately.

## 4.1.1 Resource-oriented shorthand

The ordinary service interface should be considerably simpler than a handwritten function signature. A canonical resource schema provides the identity type, fields, cardinality, relationships and protocol contract; the compiler infers standard input/output types and generates the AIP request/response messages and resource-name validation. For greenfield resources, the schema generator emits canonical .proto once; committed descriptors are thereafter the source of truth. No second competing schema.

```text
resource Venue
    display_name as Text
    capacity as Integer

get Venue
    cache for 5 minutes
    invalidate when VenueUpdated

list Venues
    select Venues where capacity > 100
```

This is proposed syntax, not a complete schema or executable program. In context, get Venue means the generated GetVenue operation over one canonical resource name, not a selector from VenueId, a data type. The list filter is illustrative; real AIP List filtering, ordering, page tokens and authorization are generated and validated against its contract. A custom query is typed against actual resource fields and bindings. No implicit unbounded fetch, hidden full-table scan or invented identifier. The compiler must show the exact inferred signature, schema and generated plan when asked.

**Canonical vocabulary.** `create`, `get`, `list`, `update`, `delete`, `save`, `select`, `require`, `publish`, `transaction`, and `return` have language/platform-defined semantics in their allowed contexts. A public Create is not a persistence Save: both have different contracts and transaction boundaries. Operations such as reserve, refund, approve or price are typed domain functions or certified capability operations, never freely guessed verbs. The compiler resolves each use to a unique implementation and reports its effects, cost-relevant behavior and failure set. A domain library can implement reservation mechanisms; each application declares its own policies.

Use named typed predicates for readability. For example, `require enough tickets for quantity` is meaningful only if the inventory library defines that predicate and quantity is in lexical scope. `require available tickets` is permitted only as a defined Boolean predicate meaning at least one exists. Arbitrary numeric comparisons remain available when needed; no implicit nonzero truthiness. A read-before-write requirement alone is not a concurrency guarantee.

## 4.2 Lexical and structural rules

- UTF-8 source, LF normalization, case-sensitive identifiers, decimal and explicitly typed numeric literals; a specified Unicode normalization and identifier policy.

- Indentation defines blocks; the formatter emits four spaces and rejects ambiguous or mixed indentation. Newlines separate statements. Standalone declaration and control-flow headers introduce their indented blocks without trailing punctuation. Parentheses are reserved for invocation and grouping; explicit type bindings use `as` where needed. Use a single agreed spelling for annotations and contracts.

- Keywords are a fixed reserved set. Plain English synonyms are not interchangeable. This is a formal language, not natural-language prompting.

- Naming conventions: PascalCase types, lower_snake_case functions and fields, versioned lower_snake_case module/package components; exceptions for generated protocol names follow their specification.

- Module names and directories have a deterministic relationship. Imports are explicit, resolved using a locked dependency graph; no hidden ambient includes.

- A canonical AST and formatting rules preserve source-level meaning. Formatting never changes semantics.

## 4.3 Initial grammar sketch

```text
module      := "module" qualified_name NEWLINE declaration*
declaration := record | variant | function | resource | service | capability
record      := "record" TypeName NEWLINE INDENT field+ DEDENT
field       := identifier "as" type [ "=" expression ] NEWLINE
function    := "function" name "(" parameters ")"
               [ "returns" type ] effect_clause* NEWLINE INDENT function_block DEDENT
parameters  := [ parameter { "," parameter } ]
parameter   := [ "read" | "change" | "take" ] name "as" type
contract    := "require" boolean_expression NEWLINE
             | "ensure" boolean_expression NEWLINE
statement   := binding | assignment | conditional | loop | return
             | failure | transaction | task_scope | resource_operation
             | typed_domain_call | expression_statement
type        := qualified_name [ "<" type_arguments ">" ]
```

A complete, conflict-free grammar, operator precedence table, lexical specification and parser conformance suite are required before the language surface is declared stable. Do not add a construct until it has defined static and runtime semantics.

# 5. Type system and data model

The language is statically typed and strongly checked. Routine type inference is mandatory; complex ownership annotations, casts and conversions must not leak into everyday code.

| Area | Required behaviour |
| - | - |
| Values | Fixed-width signed and unsigned integers, Boolean, floating point, Unicode strings, bytes, enums, records, tuples, vectors, arrays and maps |
| Domain types | Validated identifiers, resource names, currency-specific money, dates, instants/durations and constrained values |
| Optionality | Explicit Option\<T>; no implicit null or unchecked optional dereference |
| Variants | Tagged unions with exhaustive matching; no silent fallthrough |
| Generics | Static polymorphism and explicit constraints, with deterministic inference and predictable code generation |
| Arithmetic | Checked integer arithmetic by default; wrapping, saturating or unchecked operations require explicit spelling |
| Money | Fixed-point or exact decimal/integer-minor-unit representation; currency and rounding policy are explicit. Floating point is not silently accepted as a monetary value. |
| Equality | Defined per type; values with security-sensitive comparisons must use audited constant-time primitives where needed |
| Serialization | Canonical Protobuf types at API boundaries, deterministic formats where required, no reliance on language object layout for external wire data |

Implicit narrowing, unsafe pointer conversion, unspecified floating-point behaviour and ambiguity in signed/unsigned arithmetic must be rejected or handled through a named checked conversion. An agent should receive a local diagnostic, not discover a production crash.

The language MAY expose refinements such as Positive\<Int>, NonEmpty\<Text> and bounded arrays. A proven refinement is checked statically; values from external services or users are validated at a defined boundary. Contracts are not a replacement for input validation.

# 6. Memory, ownership and performance

Default to compile-time ownership with inferred borrows. No mandatory tracing garbage collector; destruction and resource release are deterministic for ordinary owned values.

## 6.1 Memory modes

| Mode | Meaning | Trade-off |
| - | - | - |
| Owned (default) | One owner; values can be borrowed or transferred | Predictable destruction, explicit ownership boundaries |
| Shared | Explicit shared ownership, initially reference-counted or another specified safe mechanism | Atomic/reference-count overhead where needed; cycles must be prevented or dealt with explicitly |
| Managed (optional, later) | Opt-in garbage-collected regions or heaps | Easier cyclic object graphs, variable collection cost and weaker latency predictability |

A plain read parameter borrows immutably. A change parameter grants exclusive access for the call. A take parameter consumes the value, so the caller cannot subsequently use it unless it is reassigned. Mutable access and cross-task ownership transfer are checked.

The compiler MUST ensure that a borrowed value cannot outlive its owner, that aliases cannot violate exclusive mutation, and that data shared across concurrent tasks satisfies appropriate transfer/sharing constraints. Borrow inference is a convenience, not permission to insert hidden copies. Diagnostics should explain the origin and last use of a borrow.

Opt-in managed objects may not leak into GC-free code by accident. Crossing between ownership modes requires a well-defined conversion with visible allocation and lifetime effects. An allocation-free or GC-free function cannot call a function whose effects violate that contract. The initial prototype implements owned values and scoped arenas first; reference counting and tracing GC follow only after sound interoperability semantics are defined.

## 6.2 Native code generation

- Explicit value/reference layout, predictable FFI and C ABI at supported boundaries, with safe wrappers around native pointers.

- Stack allocation, escape analysis, zero-copy views and reuse of owned buffers when safe; no silent allocation in hot paths.

- Compiler support for generics, inlining, SIMD/vectorisation, static dispatch and profile-guided optimisations where justified.

- Runtime small enough for standalone CLI tools and deployable native services. Provide dynamic linking where necessary; do not claim every program is fully statically linked.

- Unsafe or native interoperability is isolated in capability-declared modules, reviewable and never implicit in domain services.

Keep native performance independent of source spelling. English-like keywords cost nothing after lowering into the compiler's internal representation. Actual performance depends on algorithms, layout, allocation and generated instructions; identical LLVM usage alone does not ensure parity.

## 6.3 Runtime performance and caching by design

The toolchain MUST make ordinary idiomatic code the fast path. Default to compact, predictable memory layout, cache-friendly contiguous data, safe inferred borrowing and stack/arena allocation where lifetime analysis permits it, buffer reuse and allocation-free operations when feasible. Optimize common collection operations through safe fusion, constant folding, common-subexpression elimination, profitable inlining, devirtualization and vectorization. Native kernels, codecs, I/O and data access adapters are first-party optimized implementations rather than ad hoc per-service code. Use safe resource limits and secure string/hash implementations appropriate to untrusted input; never optimize by removing checks without proof.

Three runtime layers are distinct from the compiler/CI cache:

- **CPU and memory locality:** the compiler selects effective layouts and access patterns where it can preserve ABI, ownership and semantics. Profile cache misses, allocation rates, copies, CPU utilization and memory pressure.

- **Deterministic functions:** perform safe local reuse and elimination of redundant work automatically. Expensive pure functions are eligible for bounded memoization where a declared policy or cost analysis justifies it; keys include canonical arguments and implementation/dependency version, and cache scope, memory budget and eviction are explicit. Do not retain arbitrary inputs or cache everything simply because it is pure.

- **Queries and services:** generate typed local/distributed caches, request coalescing for identical safe reads, TTLs and event/version invalidation for explicitly permitted data. Never cache mutation calls as ordinary reads; idempotency receipts are durable scoped results with different semantics. See §12 for consistency.

Performance is enforced, not promised by syntax. Reject statically detectable violations of declared allocation, copy, blocking, bounded concurrency and resource contracts. Report avoidable allocations, repeated serialization, and detectable N+1 query patterns with a precise improvement; if static certainty is unavailable, use instrumentation, profiling, load tests and a versioned performance budget. A budget violation fails the corresponding verification gate, with a regression trace and measurements rather than a silent optimization or unbounded retry.

Provide first-party benchmarks, flamegraphs, allocation and copy counters, memory/CPU/cache profiling, p50/p95/p99 latency, and comparisons to a pinned baseline. Runtime budgets (for example maximum allocations or copy volume per operation) are observed checks unless proven statically; production enforcement must preserve safe outcomes. The compiler cannot automatically select the best algorithm, query plan, or cache policy for every program. Do not remove authorization, validation, consistency, bounds checks or error handling to reach a benchmark.

Blood demonstrates explicit allocation/copy/step budgets, profiling and fast owned values; our platform integrates these ideas as measurable default policies with adapter-level budgets. [Blood runtime defaults and budgets](https://github.com/anomalyco/blood/blob/v0.0.30/docs/blood-defaults.md).

# 7. Effects, failures and resources

The language MUST make effectful work visible to the compiler. Effects describe what a function can do, not merely its return type.

```text
function find_ticket(name as ResourceName<Ticket>) returns Ticket
    needs database.Tickets
    fails NotFound, ServiceUnavailable

    return get Ticket by name
```

- Pure computation cannot perform I/O, access wall-clock time, make network calls, mutate ambient state or fetch secrets.

- Functions declare or infer finite sets of effects. Internal effects can be inferred and shown by tooling; externally visible contracts must declare their allowed capabilities and failures.

- Resource acquisition has a deterministic scope, with cleanup on normal return, declared failure and cancellation. Cleanup semantics under fatal process traps are documented, not guaranteed.

- Typed, exhaustive failures replace repetitive error boilerplate. Propagation is concise, but failure cannot be discarded implicitly or converted into success. Business failures use the shared vocabulary in §10.3, with automatically derived, typed resource/operation context and protocol mapping, never a new error enum for every resource.

- Cancellation and deadlines are distinct from domain errors. A cancellation signal does not assert that a previously committed transaction was rolled back.

- Test environments can substitute clocks, random sources, files, databases, event brokers and network clients using capability implementations without changing business logic.

Compiler-reported errors have stable IDs, source spans, expected/observed types or effects, related locations, suggested code edits and machine-readable output. Human-readable diagnostic messages must be understandable without consulting implementation internals.

# 8. Concurrency and distributed correctness

Concurrency is a language feature, not a library convention. All tasks must have an explicit lifetime and a stated coordination model.

## 8.1 In-process execution

- Parallel blocks create scoped child tasks. Exiting a scope waits for children or cancels them and waits for cleanup. Detached work is rejected unless declared as a managed background worker.

- Deadlines and cancellation propagate within task scopes by default.

- Immutable value sharing is allowed when safe; mutation requires exclusive ownership, an explicit synchronisation primitive or an actor-owned state.

- Bounded queues, backpressure, resource limits and retry budgets are mandatory for unbounded workloads. No silent creation of an unlimited number of tasks.

- The scheduler presents one consistent async model for network, disk, timer and parallel compute. Cancellation points and blocking operations are specified.

```text
parallel within 2 seconds
    customer = load_customer(customer_name)
    tickets = list_tickets(order_name)

on failure
    cancel remaining tasks
    return failure
```

## 8.2 Distributed operations

A local lock is not a distributed guarantee. The compiler distinguishes in-memory synchronisation, a single-store transaction, cross-process resource coordination and eventually consistent workflows.

```text
transaction on database.Tickets
    ticket = get Ticket by name for update

    if ticket.checked_in
        fail AlreadyCompleted

    set ticket.checked_in_time to request_time
    save ticket
    publish TicketCheckedIn
```

The generated transaction is executed against a provider that advertises the required isolation and atomicity. A uniqueness constraint or conditional update must protect concurrent transitions across replicas. State writes and outbox insertion commit together. The publisher retries independently, consumers deduplicate using a durable event ID, and delivery is described honestly; do not claim universal exactly-once processing.

Distributed rules:

- Write operations that are safely repeatable declare idempotency semantics; use request IDs when appropriate. Persist a scoped request fingerprint and result where needed; reuse of the same key with different intent is rejected.

- Retries are allowed only for declared safe operations under a time/attempt budget. No non-idempotent outbound effects inside a retried transaction.

- External calls crossing multiple systems require explicitly modelled state transitions, compensation or a saga; a compiler cannot silently turn them into a single atomic transaction.

- Separate at-least-once delivery from exactly-once state transition within the specified store. Clock skew, crashes, network partition, duplicate and reordered messages are part of the test model.

- Prove or test invariants under the stated isolation/transaction assumptions. Reject unsupported capability combinations before deployment.

## 8.3 Exclusive reservations and resource-scoped atomicity

Use readable, typed coordination operations instead of making every agent invent locks or database-specific retry code. Here the certified reservation library exposes an operation over a uniquely identified Ticket and Buyer:

```text
reserve Ticket
    exclusively
    for Buyer
    expires after 10 minutes
    otherwise NotAvailable
```

For a quantity-based inventory pool:

```text
reserve quantity tickets
    atomically
    require enough tickets for quantity
    otherwise NotAvailable
```

The first operation maintains at most one active reservation for a unique ticket; the second atomically checks and decrements available inventory by the requested positive quantity. These forms lower to a declared provider contract: transactional conditional state transitions, row-level or equivalent scoped coordination, required constraints, explicit isolation and idempotency. Validate the resource identity, buyer, quantity and permissions before the state transition. A general read followed by a write without protecting the invariant is rejected in a reservation workflow. The compiler cannot invent atomicity for an unsupported datastore.

Independent tickets or inventory partitions remain concurrent. If multiple buyers request the last ticket, exactly one transaction may claim it; the others receive NotAvailable with canonical FAILED_PRECONDITION. Concurrent attempts for the same idempotency key return the same durable outcome, not a second reservation. Do not globally lock service instances or use a local mutex to coordinate Kubernetes replicas.

A reservation is a state machine with explicit availability, held, confirmed and expired/released states. Confirm, expire and cancel are competing conditional transitions using trusted time and a durable reservation identifier. Expiry is policy-selected (ten minutes is illustrative), idempotent and recoverable after restart. An expiry worker must not release a confirmed purchase. Payment is an external effect: link provider idempotency and compensating workflows/outbox; never hold a database transaction across a network payment call or claim cross-provider atomic settlement.

The standard library implements this mechanism once; business code chooses eligible buyer, capacity, pricing, expiry, authorization, refund and compensation policies. Add deterministic and actual multi-replica tests for concurrent buys, expiry/confirmation races, process crash, duplicated messages, payment timeout and independent-resource throughput.

# 9. Contracts, testing and verification

Functions, resources and state machines may declare preconditions, postconditions and invariants. The compiler must distinguish what it proves, what it validates at runtime and what is merely tested.

```text
function apply_credit(change account as Account, amount as Money<DKK>)
    require amount > 0
    ensure account.balance == old(account.balance) + amount

    add amount to account.balance
```

Verification has four layers:

1. **Static safety (mandatory):** parsing, typing, ownership, definite initialization, exhaustive cases, effect/capability checks, API conformance, result/failure handling.

2. **Contract checking:** discharge easy obligations using type/refinement reasoning and static analysis, and emit precise proof obligations for stronger properties. Unproved obligations required by a strict profile block its build; never silently treat an assertion as a proof.

3. **Runtime validation:** external inputs, authorization, resource existence, database constraints, bounded values, deadlines and configuration are checked at defined trust boundaries.

4. **Behavioural verification:** generated edge cases, deterministic scheduling, property-based tests that shrink failures, finite model checking for state transitions, integration tests and differential comparisons against reference implementations.

A verification report labels properties as proved, runtime-checked, tested, out of scope or failed. Proofs establish only the stated property under their assumptions; a finite model result is not automatically a proof for arbitrary production input.

Testing is integrated into the language, not a separate framework. Built-in deterministic clock, RNG, network, database and queue simulators should make timestamp, cancellation, retry and crash tests reproducible. Integration and real provider tests remain mandatory before an adapter is certified. Strict profiles forbid bypassing failed tests or proofs by editing policy locally.

Verification is definition-aware. The test runner records a conservative transitive dependency cone for each case, including typed behaviors, test fixtures, effects, generator output, runtime, configuration, target and seed. Reuse a passing verdict only when all relevant inputs and execution policy match; integration tests against mutable external systems run again unless exact isolation and freshness are established. Failed, unknown, timed-out or incomplete runs never become cached success. Property tests record seeds, minimize failures and emit replay tokens; finite models distinguish proved, bounded, sampled, violated and unknown. Report which tests executed, reused previous evidence or are outside the selected scope, with reasons and reproducible traces. See §18 for verification completeness.

# 10. API specification: Google AIP, Protobuf and ConnectRPC

## 10.1 Canonical contracts

The public wire contract MUST be Protobuf, with an immutable versioned schema history. For existing APIs, the existing .proto files are authoritative and the language implements them directly. For a greenfield API, a sanctioned resource/service generator creates the canonical .proto once; the developer commits and versions that schema. Implementation declarations refer to the schema rather than maintaining a second incompatible public contract.

The compiler validates complete imports, proto annotations, descriptor sets, reserved field numbers/names, JSON representation, unknown fields, oneofs, enums, maps, presence and supported well-known types. Per-service generation produces typed server interfaces, clients, codecs, documentation, validation hooks and route descriptors. Target SDK generation for Go, TypeScript, Dart and other languages uses compatible standard plugins; do not require consumers to learn this language.

The compiler accepts Google's custom options and imported descriptors as actual semantic metadata, including annotations, resource definitions/references, field behaviour, HTTP bindings and method signatures. It must not drop or silently ignore them.

Canonical input inference is mandatory for standard resources. The language derives typed identity, request, resource and operation semantics from the schema; for standard Get/List/Create/Update/Delete the author does not repeat request fields or implement codecs, field masks, pagination, status conversion or route registration. Custom methods declare only information not present in the authoritative schema. All generated infrastructure is inspectable and reproducible. Authorization policy and domain validation must still be supplied; no silent open endpoint. The actual contract is always reviewable as canonical .proto and an AIP compatibility report.

## 10.2 Mandatory AIP profile

Use a versioned, maintained profile of applicable public AIPs. The CLI runs the Google API Linter, Protobuf checks and wire compatibility checks in CI. The compiler enforces profile-specific semantic rules where lint alone cannot. Not every AIP is applicable to every API; pin the profile version rather than automatically changing policy when guidance changes. Any exception is an explicit centrally reviewed policy exception, not an inline bypass by an agent.

| Area | Default rule |
| - | - |
| Resources | Resource-oriented design; canonical string names and patterns per AIP-121/122/123 |
| Methods | AIP-131–135 Get, List, Create, Update, Delete semantics; AIP-136 for meaningful custom methods |
| Fields | Standard field names/behaviour, timestamps and durations; explicit optionality; field masks for partial updates |
| Listings | AIP-158 pagination, opaque bounded tokens, deterministic ordering, authorization on every page; support filtering/order_by when appropriate |
| Updates | AIP-compliant resource update and field-mask handling; etags where concurrent updates require them |
| Versions | Versioned API packages, measurable compatibility checks, no reuse of removed protobuf field numbers |
| Errors | AIP-193 and canonical google.rpc codes with stable machine-readable details |
| HTTP | AIP-127 HTTP mapping and canonical protobuf JSON for resource-oriented REST endpoints |
| Long-running work | AIP-151 operation resource and error/result semantics where applicable |
| Retry safety | AIP-155 request IDs when applicable, explicit idempotency and separate retry policy |

Sources: [Google AIPs](https://google.aip.dev/general), [AIP-121](https://google.aip.dev/121), [AIP-127](https://google.aip.dev/127), [AIP-134](https://google.aip.dev/134), [AIP-158](https://google.aip.dev/158), [AIP-193](https://google.aip.dev/193), [Google API Linter](https://linter.aip.dev/), [Buf breaking checks](https://buf.build/docs/breaking/).

## 10.3 Canonical error model

The internal error type maps to google.rpc.Status semantics: one canonical code, safe actionable message, structured typed details. AIP-193 ErrorInfo reason/domain are machine readable; add relevant standard details (BadRequest, PreconditionFailure, ResourceInfo, RetryInfo, RequestInfo) when appropriate. No raw database errors, credentials, implementation stack traces or arbitrary numerical status codes are returned to clients. A closed first-party reason taxonomy is shared across services: the same condition has the same typed reason regardless of resource, with specific context generated separately.

- INVALID_ARGUMENT: malformed or intrinsically invalid request.

- UNAUTHENTICATED: credentials absent or invalid; PERMISSION_DENIED: authenticated caller lacks required access.

- NOT_FOUND: resource not found according to the agreed existence-disclosure policy.

- ALREADY_EXISTS: conflicting creation; FAILED_PRECONDITION: current state does not permit the requested operation.

- ABORTED: concurrency conflict that may require restarting a higher-level operation.

- RESOURCE_EXHAUSTED: quota/capacity; UNAVAILABLE: temporary service failure; DEADLINE_EXCEEDED: deadline.

- INTERNAL: unexpected server error with safe message and correlation metadata.

Adapters MUST serialize this common model correctly for each protocol. Connect's JSON error format is not identical to Google's REST JSON envelope or gRPC trailers. Mapping and detail round-trips are conformance-tested; downstream errors are translated rather than transparently exposing internal details.

### Unified typed error vocabulary

Keep canonical Google RPC codes and common language-level reasons separate. The standard library provides an exhaustive enum for protocol status and a versioned, stable reason vocabulary with typed details. Example initial mappings (final registry must be reviewed against AIP-193 and service semantics):

- InvalidInput → INVALID_ARGUMENT; NotFound → NOT_FOUND, subject to existence disclosure; AlreadyExists → ALREADY_EXISTS; NotAuthorized → PERMISSION_DENIED; NotAuthenticated → UNAUTHENTICATED.

- NotAvailable → FAILED_PRECONDITION when a business resource cannot currently be used (such as sold-out inventory). Do not invent TicketUnavailable, SeatUnavailable or RoomUnavailable for equivalent conditions. ServiceUnavailable → UNAVAILABLE for temporary transport/service outage. QuotaExceeded → RESOURCE_EXHAUSTED; Conflict → ABORTED for concurrency conflicts requiring a higher-level retry; AlreadyCompleted → FAILED_PRECONDITION for an invalid repeated transition unless an idempotency receipt applies.

- Cancelled, DeadlineExceeded, Unimplemented, Internal, DataLoss and the remaining canonical statuses are represented in the shared model as appropriate, including UNKNOWN at external boundary. The mapping must remain deterministic, not inferred from arbitrary error messages. Unknown external enum values have a safe explicit handling path; evolution cannot discard wire values or make exhaustive matching unsafe.

```text
reserve Ticket exclusively
    otherwise NotAvailable
```

The compiler attaches resource/operation metadata, trace or request ID, safe reason and domain, applicable typed details and the retry class. Error reasons are stable, messages human-readable and localizable; resource identifying data and details are included only as authorized. The transport maps to Google RPC/Connect/REST consistently. Retry policy is based on status, operation idempotency, deadline and explicit provider semantics, not status alone. Permit domain-specific extensions only for genuinely distinct business conditions where the common taxonomy is insufficient, through a centrally governed, versioned registry rather than generated per-resource synonyms. Compile-time diagnostics use a separate stable enum with actionable location, evidence and suggested fix. All failure paths must be exhaustively handled or propagated. [AIP-193](https://google.aip.dev/193).

# 11. ConnectRPC, routing and service implementation

Implement a native Connect-protocol server and client runtime, not a Go wrapper. The transport layer MUST support Protobuf codecs, message limits, negotiation, cancellation, deadlines, streaming semantics, metadata and canonical errors according to the [Connect Protocol Reference](https://connectrpc.com/docs/protocol/). Add gRPC and gRPC-Web interoperability using the same schema; support AIP REST transcoding as a separately generated mapping, not by confusing Connect method paths with REST resource paths.

Development order: unary Connect binary/JSON first, then HTTP/2 gRPC and streaming, gRPC-Web, full AIP-127 transcoding and further protocol conformance. Unsupported transport profiles cannot be advertised as implemented. Production TLS relies on audited implementations and a correctly configured trust store; build a safe wrapper rather than inventing cryptography.

Generated middleware includes request validation; authenticated principal/context; typed authorization policy hooks; deadline propagation; concurrency/rate and input limits; structured error mapping; traces, metrics and logs; health and readiness endpoints; graceful shutdown. Authorization policy is business-specific and must be explicitly supplied; the compiler cannot invent who is allowed to perform a business action.

A service declares its dependencies and policies. Framework conventions determine its files, route registration, codecs and deployment metadata.

```text
service TicketService implements commerce.v1.TicketService
    store tickets uses sql.transactional
    events ticket_events uses event.outbox
    authorization policy TicketPolicy

    method CheckInTicket
        authorize request.name using TicketPolicy.check_in
        transaction on tickets
            ticket = get Ticket by request.name for update

            if ticket.checked_in_time is present
                fail AlreadyCompleted

            set ticket.checked_in_time to context.request_time
            save ticket
            publish TicketCheckedIn
            return ticket
```

This is an illustrative method body. A real AIP schema specifies its resource pattern, custom HTTP binding, field behaviour and request/response semantics. The authoritative check-in time comes from the trusted request clock/context rather than an arbitrary client timestamp. Authorization, idempotency, transaction commit and event delivery are handled according to the declared policies. End-to-end tests must simulate duplicate requests, simultaneous requests on distinct replicas, crash after commit and authorization failures.

# 12. Storage, messaging and workflows

Provide typed data access through standard capability interfaces. The language does not enforce a single database for all problems; it enforces a single way to declare the actual guarantees needed.

| Capability | Default provider or integration | Required contract |
| - | - | - |
| Transactional storage | PostgreSQL | Transactions, declared isolation, constraints, query cancellation and durable state |
| Analytics | ClickHouse | Explicitly analytical semantics, bounded queries, schema migration and typed results; not interchangeable with transactional storage |
| Event stream | Kafka | Durable event schema, partition/order scope, producer/consumer semantics, offsets, backpressure, retry and dead-letter policy |
| Key-value/cache | Redis or compatible | TTL, consistency scope, conditional operations, invalidation; not assumed durable unless configured |
| Object storage | S3-compatible | Typed metadata, streaming, bounded retries, checksum/version semantics |
| Workflow/job scheduler | First-party interface | Durable state, bounded retry, cancellation, idempotency and explicit compensation |

SQL is a first-class capability with parameterized typed queries, compile-time validation where schema information is available and generated migrations that remain reviewable. Do not invent a universal ORM that obscures queries or database guarantees. Destructive migrations require explicit reviewed approval, compatible rollout sequencing and a recovery plan. Multi-environment credentials are injected securely at runtime, never generated into source.

Schema changes and event compatibility are part of the same dependency graph as API schema checks. A migration or dependency policy change invalidates all necessary affected checks.

## 12.1 Service caching as a first-class capability

Cacheable reads use a declarative, typed policy; for example:

```text
get Venue
    cache for 5 minutes
    invalidate when VenueUpdated
```

The compiler derives resource identity and key structure from the canonical contract, normalizes request inputs and includes tenant, authorization-relevant scope, schema/data version and relevant query parameters. Authorization executes on every access before serving a result. A policy declares local or distributed storage, freshness/consistency, TTL, bounded size, eviction, stale behavior, invalidation dependencies, data sensitivity and failure behavior; no unbounded global cache, no accidental cross-user sharing. Invalidate or version data on committed writes using durable, replayable state events or a provider-specific consistency mechanism. Event-based invalidation alone is eventual and must not be advertised as strong consistency. Handle lost/delayed events, duplicate invalidations, rollback, cold starts, cache stampede and provider outages. Coalesce only equivalent safe reads with bounded wait/cancellation; prevent stale cache fills racing an invalidation using appropriate versioning/conditional writes.

Inventory availability, reservation claims, money, ledger balances and authorization decisions requiring strong freshness use an authoritative transactional read/write by default. A fresh-looking cache does not make a check-then-write atomic. Cache only safe projections, never the source of truth for such invariants. Persistent idempotency receipts and workflow state are explicitly separate from disposable TTL caches. Application-owned caching is not assumed to be safe merely because a provider is Redis.

Required metrics: hit/miss/eviction rates, memory/size, age and staleness, invalidation lag/failures, cache fill and downstream latency, avoided work and cost. Generated dashboards report behavior without sensitive cache keys or unbounded labels. Inspectable compiler policy and conformance tests show which inputs are used, what invalidates a key, and how the service behaves when the cache is absent.

# 13. Plugin architecture and capability boundaries

Official and approved third-party adapters implement typed capability interfaces with a versioned contract and deterministic manifests. The compiler resolves implementations at build time or through an explicitly typed configuration boundary. Plugging in an implementation must not change the business logic or silently weaken guarantees.

A plugin declaration includes:

- interface and ABI/wire compatibility version;

- supported consistency, durability, transaction and delivery semantics;

- required OS and network capabilities;

- configuration and secret schema;

- resource limits, cancellation and timeout contract;

- error mapping, observability, test harness and provider compatibility;

- license, integrity digest, provenance and security status.

The compile-time capability checker rejects network, filesystem, native FFI, process launch, clock, randomness, secret or privileged operations without an allowed manifest grant. Runtime isolation must enforce relevant grants where native code or external processes could bypass a static check. Source-trust and native-code trust are separate; an unaudited native library is not automatically safe just because the language wrapper is type-checked.

Plugins receive a standard conformance suite: normal operation, limits, timeout, cancellation, malformed input, conflicting writes, partition/outage, recovery, error details and metrics redaction. Certified adapters pass the suite against a real supported provider version. Configuration is declarative; no unreviewed deployment or destructive operations are triggered merely by importing a dependency.

# 14. Observability, security and operations

All services expose one standard observability interface, following [OpenTelemetry](https://opentelemetry.io/docs/), with structured traces, metrics and logs. Prometheus receives metrics; Grafana dashboards consume the standard signals; Sentry or compatible providers receive errors and traces as configured. Teams declare instance/environment settings rather than writing bespoke instrumentation.

- Stable service/method identifiers, request correlation, trace propagation across RPCs and messaging, typed events, bounded-cardinality metric labels and sampling/retention budgets.

- Redact secrets and personal information by default. Allowlist sensitive logging fields; never log raw authentication tokens, full payment details, chat content or credentials merely because a request failed.

- Rate limits, payload limits, concurrency limits, bounded retries and resource budgets are part of the generated service profile.

- Authentication and authorization remain explicitly specified; policies default to denying undeclared access. Multi-tenant operations require a declared tenant scope and verified provider behaviour.

- Use audited TLS, cryptographic and identity libraries; generated configs require correct key handling and verification rather than disabling safeguards.

- No production credentials in tests. Synthetic default fixtures, capability substitution, isolated execution and explicit consent/configuration for live integrations.

- Standard error handling distinguishes what operators need from safe client-visible information. Audit state-changing operations under the mandatory audit profile; state and audit evidence must remain consistent under concurrent writes and failure.

Telemetry, secrets and deployment settings are independently configurable for each environment without changing the domain-level source.

## 14.1 Automatic structured observability and reliable audit

Generate instrumentation for all RPCs, resource operations, database queries, cache fills/invalidation, events, jobs and scoped tasks. Record stable code/status/reason, retry class, request or trace correlation, timing, outcome, error counts, resource usage and appropriate dependency metrics. Propagate trace/request correlation across service, database and Kafka boundaries. First-party dashboards and exporters for OpenTelemetry, Prometheus, Grafana and Sentry share semantic conventions. Logs are typed structured records, not arbitrary formatted strings; application-authored diagnostics may add compliant fields. Trace sampling, metrics label cardinality, log/audit retention and telemetry cost are explicit budgets.

Audit is distinct from best-effort operational logging. For required security, sensitive or financial changes, persist an allowlisted audit event with stable event ID, resource identity, action/transition, authorized actor and tenant, server timestamp, outcome, correlation/idempotency metadata and an approved minimal change description. State transition and audit/outbox receipt commit atomically in the authoritative store where required; publish reliably after commit. A failed state transition does not produce a success record; denied or failed attempts are recorded through the appropriate protected audit mechanism. Handle duplicates, crashes, delays and delivery failures, alert operators, and reconcile. An application cannot claim mandatory audit success if evidence has not been durably recorded according to policy.

Use protected append-oriented storage, access controls, retention/privacy and deletion policies, integrity verification and tamper-evident checkpoints where required; do not claim cryptographic protection against a compromised trust anchor. Audit context is server-derived, not blindly taken from request fields. Do not automatically record full before/after objects, secrets, payment credentials, or personal data merely because tracing is enabled. Debug logging cannot bypass those constraints. Audit records are not subject to ordinary trace sampling and are exported only to authorized destinations.

# 15. Standard library and packages

The default philosophy is batteries included: standardize mechanisms, let developers define policies. The compiler and platform provide one approved route to routine capabilities, while applications supply their business logic. Keep the essential compiler core small and well reviewed; ship broader first-party modules independently so fast builds need not load irrelevant code.

## 15.1 Core and certified libraries

Core: values, collections, memory, algorithms, strings/Unicode, time, JSON, Protobuf, networking, scheduling, concurrency, error/status types, testing, numeric primitives, logging, cryptographic abstractions and file I/O.

Official modules: Connect/gRPC transports, Google AIP annotations and validators, HTTP transcoding, SQL, database drivers, events, caching, object storage, compression, auth/OIDC hooks, observability and audit, CLI utilities, configuration, migration framework, Arrow/Parquet, machine learning and model inference. Include reusable domain mechanisms for money and currencies, payment idempotency and settlement interfaces, inventory/reservation state machines, document processing, search and integrations. These are typed, certified libraries, not infinitely expanding reserved language keywords.

The program chooses external providers by declaring capabilities, not installing competing frameworks for the same basic function.

### Platform ownership boundary

- **Language core:** types, ownership, errors, effects, scoped concurrency, contracts, collections, deterministic operations, checking, testing and compiler-managed safe optimizations.

- **Application platform:** resource-oriented APIs, protobuf and Connect RPC, generated validation and authorization enforcement, typed queries, transactions, idempotency, event/outbox, cache policies, retries, audit, telemetry, deployment, migration and operations.

- **Official domain libraries:** composable, tested mechanisms for money, time, payments, reservations, document/search, AI/ML and other common domains. Use audited libraries and verified provider adapters for real financial or security operations.

The author determines who may buy, price, capacity, eligibility, workflow approval, refunds, expiry, regulatory handling, consistency and data policy. Native service generation supplies plumbing, not invented permissions or commercial decisions. A missing policy is a compiler/configuration error, not a liberal default. Domain libraries must expose clear typed contracts, inspectable implementations and repeatable fixtures; agents look them up before introducing new abstractions.

## 15.2 Package manager

One resolver and toolchain. Initial distribution can use pinned Git sources and an official curated catalog. A registry is a later product, not a prerequisite for the prototype.

- Every workspace has a compiler/toolchain pin, a package manifest and a deterministic lockfile with exact dependency versions, source digests and transitive capability grants.

- A named compatibility profile identifies the compiler, standard library and official package set. Changing it is an explicit update with compatibility and security review.

- Prefer one resolved version per package within a workspace. Reject conflicting incompatible versions by default; avoid hidden multiple-version trees. Future supported isolation must be explicit.

- Dependency resolution or updates are separate from builds. A normal locked build never fetches floating versions, auto-updates the compiler or executes arbitrary post-install scripts.

- Source archives and prebuilt artifacts have checked digests, signatures/provenance where applicable and licenses. Downloaded code is treated as untrusted until authorized, checked and built within the package capability sandbox.

- Offline/frozen builds fail on missing inputs rather than guessing. Allow an authorized fetch stage, then hermetic build.

- The compiler checks available standard/certified functionality before recommending a dependency; use curated documentation and API indexes for agents.

- Reusable compiler/build/test artifacts are content-addressed. Only trusted, verified cache results may cross workspace/CI boundaries. Cache keys include all inputs and relevant policies, not secret values.

- Maintain security advisories, dependency inventory (SBOM) and controlled upgrade/rollback procedures. Package compatibility is not inferred solely from popularity.

No hidden scripts, no unbounded dependencies, no duplicate libraries for basic framework responsibilities.

# 16. Machine learning and numerical computing

ML must fit the language's capability, type and deployment model rather than becoming an unrelated ecosystem. The long-term goal is ready-to-use first-party APIs for common AI/ML tasks, while reusing mature compute kernels and model runtimes.

- Tensor API with dtype, dimension/shape, layout and device information. Static shapes are checked when known; dynamic shapes are checked at boundaries. Invalid reshape, dtype conversion or device mismatch produce precise diagnostics.

- CPU SIMD, BLAS and accelerator interfaces for CUDA, Metal and supported backends. Use established, audited vendor kernels and well-defined native FFI; do not rebuild GPU drivers or every kernel.

- Inference runtime: ONNX interoperable model loading where supported, explicit model format/version, streaming/batching, embeddings and resource budgets. Local and hosted providers are capability adapters.

- LLM APIs: typed structured output from Protobuf/schema models, streaming, function interfaces, token accounting, evaluation and observed model/provider metadata. Invalid model output must fail validation or enter a bounded repair flow, never become a valid domain object by assumption.

- Data processing: columnar tables, Arrow/Parquet, typed dataset pipelines, vector operations and analytics integration.

- Training roadmap: automatic differentiation, optimizers, dataset pipelines, checkpointing, device selection, distributed workload orchestration and deterministic experiments where practical.

- Explicit tensor ownership and device-transfer effects, no silent host-to-device copies in hot paths; report allocation and execution costs where available.

Initial milestone is a small reliable tensor and inference layer, not a replacement for all mature ML frameworks. Full native training and automatic differentiation are expansion milestones. Models, training data and private prompts are separate user-owned artifacts; no automatic upload of sensitive data.

# 17. Compiler architecture

The language will have its own formal grammar, typed intermediate representation and native compiler. LLVM is a backend, not the language.

```mermaid
flowchart TD
    A["Readable source and canonical .proto"] --> B["Incremental parser and schema loader"]
    B --> C["Typed semantic IR"]
    C --> D["Ownership, effects, AIP and contract verifier"]
    D --> E["Fine-grained dependency graph"]
    E --> F["Fast development code generation"]
    E --> G["LLVM IR and optimised native code"]
    F --> H["Tests and simulation"]
    G --> I["Native executable / OCI image"]
    D --> J["Generated SDKs, configuration and deployment"]
```

## 17.1 Frontend

Lexer, parser, formatter, name resolution, module and schema resolution, canonical AST, type system, ownership/lifetime inference, effects, capabilities, concurrency and contract analysis. Generate source maps and useful diagnostics early. Structural identity and semantic fingerprints enable fine-grained invalidation.

## 17.2 Intermediate representation

A high-level typed IR retains domain, schema, ownership, effect, concurrency and failure semantics. A lower representation makes control flow, layout, allocation and calls explicit. Only proven facts may be lowered into LLVM assumptions or optimization flags; incorrect assumptions are correctness bugs.

The compiler owns the dependency graph between source entities, types, function signatures/bodies, schema descriptors, generated artifacts, runtime libraries, tests and deployable components. Body-only changes should reuse unaffected signature/type analysis; changes in behaviour that inlined callers depend on must invalidate those callers appropriately. Maintain separate semantic facets for identity, signature, effects, ABI/layout, typed body, behavior, derived artifacts and test reachability. An edit that leaves a public signature unchanged must not invalidate caller type checking merely because the implementation body changed. Actual behavioral dependency changes still invalidate codegen and test evidence where required.

### Definition-level query architecture

Design the first compiler around deterministic tracked queries, rather than retrofit incremental analysis after building a monolithic compiler. Per-file parsing yields stable definition identities; finer-grained tracked queries expose specific semantic facets. Every query reads inputs and outputs through a controlled dependency interface, recording even relevant missing values and uncertain/dynamic dependencies; no hidden ambient filesystem, time, environment or cache input may affect a reusable result. Canonical content digests and complete fingerprints identify inputs. Compare newly produced facet digests to avoid propagating unchanged results. Handle recursive/cyclic dependency groups coherently rather than treating an arbitrary call graph as necessarily acyclic.

A definition change is different from a file change. Editing one line in a function typically requires parsing its file, rechecking that definition, and invalidating only affected semantic facets, transitive behavioral dependents and test cones. A shared type, effect signature, generated schema, runtime or provider change may invalidate many consumers. Changes that cannot be analyzed conservatively broaden scope rather than skip required work.

Blood's released compiler implements tracked per-product and per-facet queries with canonical cache keys; its developers report a roughly 0.2-second warm check after a one-line edit to their 3.6-million-line codebase. This is a maintainer-reported incremental check, not an independent measurement, full build, runtime result or guarantee for every edit. Adopt the architectural insight, benchmark our own workloads and validate cached vs clean output. [Blood v0.0.30 tracked query source](https://github.com/anomalyco/blood/blob/v0.0.30/pkg/core/query.blood); [Rust incremental queries](https://rustc-dev-guide.rust-lang.org/queries/incremental-compilation.html).

## 17.3 Backends

- Phase 1: LLVM native backend with a quick development optimisation profile and an optimised release profile. Target Linux x86-64 first, then Linux ARM64 and macOS ARM64 for developer workflow. Port other targets after the conformance suite works.

- Phase 2: evaluate a fast custom/native or incremental backend to minimise edit-to-test latency; only invest when profiling shows LLVM/code generation dominates. The backend must faithfully implement the shared lower IR.

- Longer term: WASM for bounded workloads and portability, optional accelerator integration, separate target/OS ABI profiles.

Use a bootstrap compiler written in an established implementation language if necessary for project velocity, with a plan to self-host once the language supports compiler development. The application's source is not translated into another high-level language. The first bootstrap implementation language is an open engineering decision; choose it based on maintainability, safety and tooling, not runtime marketing.

## 17.4 Correctness and performance gates

Parser and semantic conformance suites, golden tests, fuzzing of untrusted input in an isolated environment, the same programs run against reference and optimised backends, debug/release differential checks, ABI tests, LLVM IR validation and reproducible build testing. Never claim fully verified compiler correctness without establishing the relevant proofs and trusted assumptions.

Reference: [LLVM IR Language Reference](https://llvm.org/docs/LangRef.html).

# 18. Incremental build graph and low-cost CI/CD

Cost and latency in CI are first-class language acceptance criteria. The compiler, test runner, schema checker and packaging/deployment tools all use one shared dependency graph. Each action's inputs, dependencies, toolchain, policy, environment target and output hashes are recorded.

## 18.1 Build model

- Fine-grained caching of parsed source, checked signatures and bodies, ownership/effect analyses, verification results, generated code, native object files and individual test verdicts; split reusable semantic facets so a single function edit does not force an unnecessary whole-file or whole-package recheck.

- Stable semantic hashes ignore formatting-only changes where semantics and source-sensitive inputs permit it. Changes that affect emitted diagnostics/source maps still update the relevant artifacts.

- A function-body edit invalidates its code plus necessary transitive dependents. Changes to signature, layout, schema, policy, compiler, runtime or dependency versions invalidate broader affected work.

- Separate quick check, development test, release build and scheduled full or sampled verification. Fast checks prioritize immediate useful feedback; required gates cannot be skipped by an agent.

- Hermetic actions with declared inputs and reproducible dependencies; integration tests have explicit external environment fingerprints or are always rerun when their state cannot be safely cached. Test verdict keys include the complete transitive behavioral cone, fixtures, relevant runtime/target/compiler versions, test mode, policy and seed; changed configuration, unknown dependency reachability and uncontrolled effects invalidate reuse. Cache only established valid passes, not failures, skips, timeouts or unknown results.

- A local-first shared content-addressed store reuses verified analysis, objects, artifacts and deterministic test results across agent worktrees, branches and CI machines. Keep mutable checkout heads, diagnostics and source observations isolated; use content digests of complete relevant inputs, not Git SHA, arbitrary checkout path or filename alone. Share immutable verified results with provenance and trust separation; untrusted PRs cannot publish usable artifacts into trusted caches. Verify retrieved artifact hashes and compatibility; publish atomically. Controlled remote execution is optional; the local path remains available.

- Resource-aware remote workers, deduplicated jobs and concurrency limits. Disk retention, cache bandwidth, remote worker cost and storage cost are measured rather than moved out of sight.

- Release optimization (including LLVM LTO or PGO when measured beneficial) runs only for affected deployables that need it. Promotion reuses the already tested artifact digest instead of rebuilding a different binary.

The planner should default to the full required affected closure, not just tests in an edited file or immediate callers. It may show a deliberately narrowed interactive selection, but must label it partial and never treat it as a complete merge gate. Distinguish tests that actually ran, cached verified passes, excluded tests and unknown/unverified scope. Expose why a cache hit/miss occurred, the dependency chain, actual wall/CPU time and saved work. An agent should be able to ask which tests reach a function and whether all required checks are satisfied.

Blood's real implementation caches successful deterministic test outcomes using the transitive reached-unit digest and exact toolchain, policy and environment-related inputs. It refuses reuse for certain effects and execution modes, and scoped file selection is not inherently exhaustive. We adopt this principle with conservative full-closure selection as a required gate. [Blood v0.0.30 test verdict source](https://github.com/anomalyco/blood/blob/v0.0.30/compiler/drive/test_run/verdicts.blood), [testing guide](https://github.com/anomalyco/blood/blob/v0.0.30/docs/guide/testing.md). [Go test caching](https://pkg.go.dev/cmd/go) and [Bazel remote caching](https://bazel.build/remote/caching) demonstrate complementary approaches. Our shared cross-worktree/CI cache is a design requirement, not an assertion that Blood already provides that exact feature.

## 18.2 Pipeline

| Stage | Required checks |
| - | - |
| On edit | Incremental parse, format, type/ownership/effect and local contract checks |
| On commit | Lockfile/policy verification, affected unit and property tests, generated artifact consistency |
| Pull request | AIP and wire compatibility, affected integration tests, security/dependency checks, native build as required |
| Merge | Required release profiles, affected deployable artifacts, provenance and SBOM |
| Deployment | Promote immutable digest; validate manifest, rollout policy and environment capabilities; observe readiness and rollback on failure |
| Periodic confidence | Full clean builds, cross-target and backend differential testing, broader integration suites and test-selection audits |

Selective tests are permitted only when dependency analysis can justify exclusion. If effects, generated code, fixtures, transitive runtime behaviour or dependency impact are uncertain, broaden the check. Compare against full-run results on a periodic schedule. A 100 ms edit loop obtained by silently skipping a test is a regression, not a win.

# 19. Cloud-native runtime and Kubernetes deployment

A declared service produces a native executable plus a declarative, validated deployment package. The toolchain generates OCI image metadata and Kubernetes resources from a single service definition, while deployment environment and approval remain explicit.

```text
deployment TicketService
    target kubernetes
    instances 3
    requests cpu 250m and memory 128Mi
    limits cpu 1 and memory 512Mi
    readiness standard
    shutdown drain within 30 seconds
    telemetry standard
```

These amounts are illustrative, not production defaults. Real CPU/memory requests, limits, autoscaling policies and shutdown budgets come from load tests and operating requirements.

- Minimal non-root container, read-only root filesystem when compatible, no unnecessary shell or package manager, architecture-specific image manifests and immutable tag/digest promotion.

- Standard health, readiness and startup checks. Readiness reflects the ability to serve; liveness detects irrecoverable failure without restarting healthy processes because a downstream dependency momentarily fails. Follow [Kubernetes probe semantics](https://kubernetes.io/docs/concepts/workloads/pods/probes/).

- On termination, stop accepting new requests, drain in-flight tasks and consumers within a defined deadline, flush required telemetry/outbox state and release resources. Commit and acknowledgement semantics must survive cancellation.

- Generated Deployment/Service, optional autoscaler, PodDisruptionBudget and network policy; node/zone placement and workload identity are declared rather than implied. Use StatefulSets only for stateful workloads that require them.

- Config and secrets via the platform's approved mechanisms; no secrets included inside generated images, source or manifests.

- Multi-stage image build and promotion of one verified artifact. Support open-source CI, GitOps and hosted CI through standard generation targets, not vendor-specific logic in domain code.

- Migrations are separately planned, validated and approved; rolling deployment compatibility between old/new APIs, data and events is tested.

- Progressive rollout, readiness gates, health/error/latency thresholds, rollback to a prior known artifact, and operator-visible diagnostics. Do not perform live cluster actions simply by running the compiler.

Kubernetes is the primary service deployment profile, but ordinary local native executables and standalone workers must also be supported. The deployment layer does not define the semantics of the language.

# 20. Developer and agent tooling

One state-of-the-art CLI owns the day-to-day workflow. The name is deliberately undecided; `lang` is a placeholder. Aim for an internationally pronounceable, compact executable, matching the eventual language identity. Prefer a single distributable toolchain, consistent verbs, concise helpful output, beautiful terminal presentation, good completion and discoverability, and one workflow for humans and agents.

```text
lang new service
lang dev
lang format
lang check
lang test
lang verify
lang fix --dry-run
lang explain ERR_CODE
lang inspect affected
lang inspect callers Ticket
lang schema lint
lang schema breaking
lang package search
lang package lock
lang bench --compare baseline
lang profile --allocations
lang cache status
lang doctor
lang build --target linux-x86_64 --release
lang ci plan
lang deploy plan --environment staging
```

Each operation offers human-readable and versioned structured output. Build diagnostics are concise, stable, actionable and machine-readable. Affected reports explain why a target was invalidated. Commands fail with deterministic exit codes and do not quietly change or install dependencies. A check operation does not mutate source or infrastructure. Tools distinguish a proposed plan from applying it.

## 20.1 CLI product requirements

Each command is consistent and versioned, with fast completion, helpful examples, shell completion, color/TTY detection, compact progress, optional interactive diagnostics and a plain-text fallback. Agent mode is non-interactive, deterministic, machine-readable and capability-limited. Use versioned JSON/JSONL diagnostics and events, stable enums/exit codes, explicit partial/complete verification status and actionable source locations; never depend on scraping colored terminal output. Provide concise output by default, expandable details and direct document references. A check, inspect, dry-run or plan is read-only except for disposable cache artifacts. Mutating fixes, dependency changes and infrastructure applies require their explicit commands, appropriate scope and approval; `lang deploy plan` is not a deployment.

A unified check/test runner displays affected work, verified reuse, and invalidation explanations. Example illustrative output (not a benchmark):

```text
lang check
  1,482 functions reused                 3 rechecked
  216 valid test verdicts reused         7 affected tests to run
  0 errors
  Scope: local semantic checks complete; tests pending
```

`lang test` then runs all required affected cases, reports cached passes and explicitly notes the remaining merge/release gates. `lang ci` computes and executes the required policy graph rather than asking agents to write bespoke pipelines. A cache miss or unsupported proof is not a pass. `lang doctor` verifies compiler, provider and project compatibility without exposing credentials. `lang inspect` queries symbols, generated schemas/code, callers, effects, tests and cache reasons. `lang fix` previews deterministic supported edits and executes only opt-in safe fixes; `lang explain` gives the error taxonomy, rule, source and direct correction. `lang bench/profile` measure runtime and resource regressions; `lang cache` reports local/remote usage, savings, provenance and retention. Development hot reload must respect state/schema compatibility and never silently reinitialize durable state.

Agent-facing capabilities:

- Version-matched language reference, searchable library signatures and examples, canonical project skeletons, API/architecture policies and compiler diagnostics.

- Static query interface for symbols, types, references, effects, dependencies, impacted tests, available official capabilities and proof obligations.

- Fix suggestions with exact source ranges, alternatives only when necessary and a check command that verifies the correction. Never use an opaque AI-generated change as a substitute for compiler validation.

- Integrated editor/language server for rename, definitions, completions, diagnostics and formatting; no bespoke editor required.

- Reproducible sandbox for executing tests, simulations and trusted packages with restricted capabilities and no production credentials.

- Generated service documentation and contracts as review surfaces. A reviewer can understand the business invariants without scanning generated handlers, YAML or middleware.

The agent optimises for passing the **correct** constraints, not just making a build green. The compiler never allows the agent to silence a required verification by editing a policy or marking a failing module unverified.

# 21. End-to-end example and acceptance checks

A check-in service is the first reference application. It is small enough to isolate bugs, but rich enough to exercise real server concurrency, Protobuf, AIP-style resource names, ConnectRPC and transactional state.

## Reference workflow

1. Define and version the Protobuf Ticket resource and CheckInTicket method, including the resource name, field behaviour, custom HTTP mapping where supported and canonical error details.

2. Assign ticket-check-in permission to an explicit authorization policy.

3. Declare the transactional storage adapter and optional outbox. State the invariant: a ticket has at most one successful transition from unused to used.

4. Implement only the domain transition. The language generates transport, codecs, resource validation, structured errors, metrics, tests and deployment plan.

5. Issue simultaneous requests from separate threads and then separate service replicas. Run crash/retry tests with a real test database.

6. Verify schema evolution, build/test cache invalidation and native deployment using synthetic requests. Repeat on the same hardware against Go and Rust reference implementations.

Add a second vertical-slice workflow for buying the last available ticket. Use the same typed reservation API, atomic provider adapter, NotAvailable failure, payment idempotency, expiry state machine, generated observability and reliable audit. Compare a natural-language-like source body with its generated AIP descriptor, transaction plan and audit event. Show that independent tickets execute concurrently, and competing requests across two replicas cannot oversell. Test that caches are never authoritative for reservation state and that a confirmed payment cannot be undone by stale expiry work.

## Required tests

| Scenario | Expected result |
| - | - |
| Valid authorized request | Atomic transition and persisted timestamp |
| Unauthenticated or unauthorized caller | Correct canonical failure; no state change |
| Invalid resource name | Validation and structured BadRequest details |
| Two different requests concurrent | One state transition; the other receives policy-defined precondition/conflict result |
| Same valid idempotency key retried | Same durable result; no duplicate transition |
| Crash after commit before response | Retry recovers the committed result; outbox remains durable |
| Duplicate delivered event | Consumer deduplication; no repeated effect |
| Scoped task cancelled | All owned tasks finish/cancel; no leaked resources |
| Field renumbered | Breaking schema check rejects change |
| Secret accessed without grant | Compile/package capability gate rejects operation |
| Formatting-only edit | No needless semantic recheck; outputs still correct |
| Change to shared contract | All affected services/tests invalidated; no stale cache hits |

A passing implementation demonstrates the architecture under its specified conditions. It is not a universal concurrency proof for every service.

Additional required acceptance cases for v0.2: concurrent final-ticket reservation; concurrent expiry versus confirm; insufficient quantity; duplicate request and payment callback; remote-payment timeout/crash with persisted workflow; cache invalidation racing a read; tenant-safe cache access and redacted trace; missing/late/duplicate invalidation event; required audit receipt failing before commit; idempotent audit delivery after crash; compiler annotation/query identity change; pure test verdict reused only when complete dependencies match; mutable external fixture re-executed; unchanged output in clean vs cached build; benchmark regression rejects a declared budget violation. The adapter or compiler must reject a requested guarantee it cannot supply.

# 22. Success metrics and benchmark methodology

Primary outcomes are first-pass agent correctness, time-to-verified-change and cost per production-ready change. Runtime performance, memory and cache efficiency, audit completeness and human understanding of the source must be measured, along with parity targets against Rust, Blood and C++ on equivalent workloads.

| Measure | How it is measured |
| - | - |
| Agent first-pass correctness | Percentage of held-out tasks whose first generated implementation passes unchanged mandatory compile, lint, verification, behavioural and integration gates |
| Edit-to-diagnostic | P50/P95/P99 after small body edits, signature changes and schema changes on warm and cold caches |
| Edit-to-test | Same workloads, measured for affected plus full confidence tests; report cache validity |
| CI consumption | CPU-seconds, billable runner minutes, peak RAM, cache storage/transfer cost and total PR cost |
| Deployment | Time from merge to ready healthy rollout; artifact size, startup latency and rollback time |
| Runtime | Throughput, p50/p95/p99 latency, CPU per unit of work, memory/RSS, allocations, concurrency behaviour |
| Correctness | Mandatory contract coverage, regressions, compiler/ABI differential results, missed-test rate and escaped defects |

Benchmark suites: computation-heavy numeric workloads, parsing/serialization, concurrent network/RPC service, real SQL-backed state transition, event processing, native CLI, large monorepo incremental changes, ML inference and allocation/cache effects.

Use the same hardware, inputs, correctness tests, versions, protocols, dependencies, compiler optimisation levels and output semantics. Include cold and warm cache runs. Distinguish application/library algorithm performance from compiler performance, and development checks from release compilation. Record results with a reproducible manifest including commit, toolchain, environment and exact command.

Targets proposed for evaluation, not achieved claims: sub-second diagnostics for typical warm body-only edits; aggressive reduction in affected-only CI compute relative to a representative baseline; runtime throughput and tail latency within a justified tolerance of optimized Rust/C++ for equivalent native workloads. Establish numerical tolerances and build budgets after measuring baseline projects. Do not make a universal equal-performance promise or optimise solely for a synthetic microbenchmark.

Set warm body-only and no-op feedback targets before implementation, then benchmark per-definition edit, public-signature change, shared-schema change, test-only and comment-only edits, parallel worktrees, cold clone with trusted remote cache, and full clean release. Track rechecked definitions, cache hit/miss reason, affected cases executed/reused, full-run parity, runner minutes, peak resident memory, transfer/storage and cache savings. Include service read latency under cache hit/miss/outage, correctness after invalidation, P99 reservation latency and oversell rate (must be zero in the specified test model), audit durability and resource/telemetry cost. Compare fast development and optimized native release separately; a narrower test selection or dropped validation does not qualify as a speedup.

One-shot metrics must use held-out tasks and independently fixed acceptance tests. Agents may fix an implementation, but they cannot weaken tests, change the specified rules or bypass verification to improve the score.

# 23. Implementation roadmap

The MVP must be a vertical slice of the intended system, not an impressive syntax demo with no real guarantees. Scope each phase by measurable exit criteria; timelines depend on actual team/agent capacity, which has not been estimated here.

| Phase | Deliverable | Exit gate |
| - | - | - |
| 0 — Semantics | Normative grammar, value/ownership/effect model, API profile, failure and transaction specifications; reference fixtures | Clear definitions and rejection tests for every MVP rule |
| 1 — Native compiler | Lexer/parser, formatter, typed IR, owned values, functions/records/variants, checked arithmetic, LLVM x86-64 Linux, CLI and structured diagnostics | Compile and run useful programs; differential tests and native output verified |
| 2 — Correctness and fast feedback | Ownership and effect checking, scoped tasks, contracts, test harness, fine-grained dependency tracking and cache | Invalid ownership/effect examples rejected; affected checks match full check results |
| 3 — API vertical slice | Canonical .proto support incl. Google annotations, typed codecs, AIP lint/profile, unary Connect binary/JSON, canonical errors | Interoperate with standard Connect clients; schema compatibility and AIP tests pass |
| 4 — Production-style prototype | PostgreSQL capability, transactions, typed auth hooks, outbox, observability, Kubernetes manifest and OCI image generation | Demonstrate concurrent multi-replica check-in, timeout, crash/retry and healthy deployment with test data |
| 5 — Toolchain economics | Hermetic builds, signed cache provenance, package locking/catalog, CI action graph and release artifact promotion | Measured edit-to-test latency and cost reductions; no invalidation gaps in clean-build comparison |
| 6 — Ecosystem | Streaming/gRPC-Web/gRPC, AIP REST mappings, PostgreSQL/Kafka/ClickHouse adapters, richer libraries, optional shared memory, macOS ARM64/Linux ARM64 | Protocol/provider conformance and cross-target correctness |
| 7 — AI/ML expansion | Tensor/shape checking, SIMD/backend support, inference, data and typed LLM API; broader GPU and training support later | Numerical equivalence, resource budget and portability tests |
| 8 — Stable platform | Security audits, public spec, source and API stability policy, documented trusted base, self-hosting plan and sustained benchmark evidence | Defined versioning guarantees, migration tooling, conformance suites and independent review |

The compiler, API layer and tests develop together: every feature requires a clear expected behaviour, failing case and implementation. Establish definition-level query boundaries, the canonical readable grammar, shared error taxonomy, deterministic diagnostics and performance instrumentation in the earliest phase, not after v1. Phase 2 validates incremental completeness and durable test reuse, Phase 3 adds schema-inferred resource operations, Phase 4 implements exclusive reservations, policy caching, observability/audit and multi-replica invariants, Phase 5 validates shared local/remote CI caching and economic budgets. The published roadmap describes deliverables, not a claim that any are already implemented.

# 24. Non-goals, risks and open decisions

## Non-goals for the first release

- A Python, Go or Rust compatibility layer or transpiler.

- A full natural-language interpreter that guesses meaning with an LLM.

- A new database engine, GPU driver, cryptographic implementation, distributed consensus protocol or universal application framework.

- Support for every operating system, embedded environment or existing package ecosystem immediately.

- Claiming all business errors are preventable, universal exactly-once delivery, guaranteed absence of deadlocks in arbitrary distributed systems, or automatic verification of all foreign/native code.

- Implementing all possible AIPs regardless of applicability, or bypassing standards by creating a proprietary wire protocol.

## Principal risks and mitigation

| Risk | Mitigation |
| - | - |
| Strictness becomes too difficult for humans and agents | Small grammar, clear suggestions, safe inference, consistent conventions and representative first-pass tests |
| Optional memory modes undermine safety | Owned first; introduce other modes only with a precise boundary and conformance tests |
| Unsafe native code bypasses checks | Capability sandbox, isolated reviewed FFI adapters and minimal audited trusted base |
| Native performance competes with build speed | Separate dev/release paths, measured profiling, shared IR and cache, no blanket optimization |
| Cache or test selection hides failures | Hermetic digests, provenance, conservative invalidation, full-run audits and integration gates |
| AIP/protobuf incompatibility stalls adoption | Existing canonical schemas, full Google annotation support, standard linter and real cross-language interoperability |
| Enormous platform scope slows delivery | Vertical-slice milestones with explicit non-goals, curated libraries and reusable proven dependencies |
| Proofs create false confidence | Publish the trusted assumptions and proof coverage, do not claim more than the verified property |
| Too many choices creep in | Every new construct or framework option needs a justified gap and an enforcement/test plan |

## Decisions to settle before implementation

1. Language name, source file extension, CLI executable name and public identity remain undecided. Choose a short, internationally pronounceable name, preferably with a .com or .dev domain and a credible Danish story; verify registrar, trademark and existing tooling/package-name conflicts before commitment. No domain is reserved by this specification.

2. Bootstrap implementation language and exact first target platform; native LLVM backend is non-negotiable.

3. Final lexical grammar, formatting, keyword vocabulary and source-evolution policy.

4. Reference/value representation, ownership inference and memory-mode interoperability.

5. Contract solver strategy and the exact boundary between proof-required and runtime-checked invariants.

6. Package manifest syntax, initial official catalog governance, update policy and distribution trust model.

7. Exact Google AIP profile and protocol conformance matrix, including REST transcoding, streaming, versioning and approved exceptions.

8. First transactional provider semantics, deployment/configuration spec and which infrastructure adapters to certify first.

9. Benchmark corpus and baseline measurements, numerical acceptance thresholds and CI budgets.

Additional implementation decisions: formal keyword grammar for resource shorthand and typed domain operation resolution; standard error reason registry and mapping; cache consistency/provider contract, audit retention and trust boundary; proof/measurement criteria for optimizations and budgets; definition-level cache identity across worktrees and trusted remote provenance; CLI machine-readable event/schema version and human terminal UX. These refine the agreed product direction rather than reopen the requirement to provide them.

10. Licensing, contributor governance and maintenance/security policy.

**Recommended first concrete deliverable:** a private implementation repository containing this design rationale, formal MVP grammar, ownership/effect rules, API profile and executable acceptance tests for the TicketService example. Only after those are in place, start building the actual compiler. The spec is the contract against which all agent-written implementation work should be judged.

# 25. Primary references

- [LLVM Language Reference Manual](https://llvm.org/docs/LangRef.html) — target IR and backend semantics.

- [Google API Improvement Proposals](https://google.aip.dev/) — resource, method, versioning and error conventions.

- [Google API Linter](https://linter.aip.dev/) — enforce applicable AIP rules on Protobuf surfaces.

- [Protobuf documentation](https://protobuf.dev/) — schema and wire format semantics.

- [Connect Protocol Reference](https://connectrpc.com/docs/protocol/) — native RPC transport conformance.

- [Buf documentation](https://buf.build/docs/) — locked schema workflows, lint and breaking-change checks.

- [Kubernetes Pod Lifecycle](https://kubernetes.io/docs/concepts/workloads/pods/pod-lifecycle/) — rollout, readiness and termination.

- [OpenTelemetry documentation](https://opentelemetry.io/docs/) — standard instrumentation and exporters.

- [Blood language](https://github.com/anomalyco/blood) and [Anthropic Rattle](https://github.com/anthropics/rattle) — reference ideas for incremental checks, explicit effects and functional verification.

- [Rust compiler development guide](https://rustc-dev-guide.rust-lang.org/) and [Go documentation](https://go.dev/doc/) — established native language and services ecosystem design baselines.

- [Blood v0.0.30 query architecture](https://github.com/anomalyco/blood/blob/v0.0.30/pkg/core/query.blood), [test-verdict source](https://github.com/anomalyco/blood/blob/v0.0.30/compiler/drive/test_run/verdicts.blood), [testing](https://github.com/anomalyco/blood/blob/v0.0.30/docs/guide/testing.md), [performance defaults](https://github.com/anomalyco/blood/blob/v0.0.30/docs/blood-defaults.md) and [CLI reference](https://github.com/anomalyco/blood/blob/v0.0.30/skills/blood/SKILL.md) — inspected implementation and examples; early pre-alpha, known ownership gaps and no backward compatibility; no independent performance parity assertion.

- [Rust incremental compilation guide](https://rustc-dev-guide.rust-lang.org/queries/incremental-compilation.html), [Go test cache documentation](https://pkg.go.dev/cmd/go), [Bazel remote caching](https://bazel.build/remote/caching) — proven approaches for incremental queries, test caching and sharing build results across machines.

The references define external standards and influences. The rules, examples, compatibility profiles, benchmarks and implementation milestones above specify the proposed new platform.
