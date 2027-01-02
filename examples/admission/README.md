# Two scanners, one ticket

A scanner submits a ticket and an optional request ID. When a scanner retries a successful request, it gets the first admission time. A different request for a used ticket fails with `AlreadyCompleted`.

The [policy](policy.byg) starts with one declaration.

```byg
admit Ticket from tickets once using decide
```

`decide` receives the ticket state and request history. Byg supplies the request and decision types, checks the policy and generates the transaction. Try it from the repository root.

```sh
byg test examples/admission --native
byg run examples/admission --release
byg postgres examples/admission --dry-run
byg postgres examples/admission
byg postgres examples/admission --check
```

The native program prints six rows. Each pairs a ticket state with one possible request history. The generated PostgreSQL function looks up the decision while holding a lock on the ticket. No compiler runs during the transaction.

| Request history | Unused ticket | Used ticket |
| --- | --- | --- |
| New request or no ID | Admit | AlreadyCompleted |
| Same ID, scanner and ticket | Conflict | Replay the receipt |
| Same ID, different scanner or ticket | InvalidInput | InvalidInput |

A matching receipt for an unused ticket would indicate inconsistent inputs. A missing decision stops the transaction.

## What the compiler checks

`byg check` verifies the policy for all six inputs. A fresh request can also fail with `NotAvailable` in either state. Every other cell must match the table. For example, removing the guard against an already used ticket fails with `BYG6003` before any SQL is written. The compiler cannot tell whether the business wanted to deny a fresh request.

The compiler caches the six decisions after they all pass. It keys them by compiler, workspace, declaration and the policy's full dependency graph. A change to an unrelated function can reuse the table. A change to a helper the policy calls forces evaluation. Byg checks every cached action against its allowed outcomes. Run `byg cache status examples/admission --json` to see `result.admission.reused` without warming the cache. Live ticket state always comes from PostgreSQL.

`byg postgres` writes `examples/admission/.byg/postgres/main.sql` locally. The script installs the schema, roles, decision rows and functions in one transaction on a **fresh disposable cluster only**. It is an installation script with cluster-wide role creation, unsuitable for an existing database or upgrades. Generation stays offline. Use `--dry-run` to preview the decisions without writing and `--check` to reject missing or stale SQL. Add `--json` for the decision table under `result.admission`.

`byg docs examples/admission` renders the same checked decisions in Markdown. `byg changes BEFORE AFTER` flags changes to the binding or decisions for compatibility review.

## Check the API binding offline

Print the unpublished test contract into a temporary directory. It extends the existing Get and List example with `AdmitTicket`.

```sh
contracts=$(mktemp -d)
mkdir -p "$contracts/byg/tickets/v1"
cargo run --quiet --locked --example admission_contract > "$contracts/byg/tickets/v1/tickets.proto"
byg api request "$contracts" /v1/tickets/a:admit --body '{"validateOnly":true}'
byg api test "$contracts" examples/admission /v1/tickets/a:admit --body '{}' --json
```

The first command that invokes Byg binds `tickets/a` from the URL and checks both Connect encodings. The body accepts optional `requestId` (UUIDv4) and `validateOnly` (boolean). A caller cannot supply a second name, tenant or scanner. Try `--body '{"requestId":"invalid"}'` to see the field violation.

The second Byg command checks the resource and collection against the policy, then compares the six checked decisions with the interpreter and native debug and release builds. The result names `gate.admit_ticket` and reports `databaseExecuted: false`. Use the live tests below to check persistence. API conformance remains [incomplete](../../docs/API_CONFORMANCE.md).

Run the same command with `/v1/tickets/b:admit`. The request bytes change. With a warm cache, `result.builds[].codegen.compiled` is empty for both profiles. Byg always checks the current descriptor, binds the request, relinks and reruns the policy. A helper body edit recompiles the affected debug definitions and the optimized program. Set `BYG_NO_CACHE=1` for a clean comparison.

## Try a real admission locally

Use the contract from the previous section. Run as an ordinary user on macOS or Linux with PostgreSQL server tools installed. Byg locates them with `pg_config --bindir` or the absolute directory in `BYG_PG_BIN`.

```sh
byg api test "$contracts" examples/admission /v1/tickets/a:admit \
    --body '{"requestId":"a1000000-0000-4000-8000-000000000001"}' --loopback
```

Byg starts a fresh PostgreSQL cluster in a private temporary directory. It installs the checked policy, creates one unused ticket and gives the worker a test scanner identity. Each invocation sends the same request over REST, Connect JSON and Connect Protobuf in that order. The worker uses one prepared statement and one transaction per request. A separate observer checks committed state and compares each response with the stored timestamp. Byg shuts down the cluster and removes its data after the test.

| Body | Expected actions for this policy | Receipts, audit records, outbox events |
| --- | --- | --- |
| A valid `requestId` | Admit, Replay, Replay | 1, 1, 1 |
| `{}` | Admit, AlreadyCompleted, AlreadyCompleted | 1, 1, 1 |
| `{"validateOnly":true}` | Validate, Validate, Validate | 0, 0, 0 |

With no request ID the second and third requests are independent attempts. Their expected HTTP 400 responses count as successful verification of the duplicate rule. A policy denying the first admission returns exit 1. Add `--json` to inspect `result.transport.exchanges` and `result.transport.postgres`, or `diagnostics[0].transport` for a policy rejection. Missing server tools return `BYG9012`. The command accepts no database address or credentials.

## Run the database tests

Install the [bootstrap prerequisites](../../bootstrap/README.md) and PostgreSQL server tools. Run as an ordinary user on macOS or Linux. `pg_config --bindir` must point to a directory containing `initdb`, `pg_ctl`, `postgres` and `psql`. Set `BYG_PG_BIN` to an absolute directory to select a different installation.

```sh
cargo test --locked postgres_admission -- --ignored
```

The [test harness](../../bootstrap/tests/conformance/admission.rs) starts a separate database for each live test, with a private Unix socket, TCP disabled and no connection to an existing cluster. It creates disposable login roles and fixtures. Use the harness to run these SQL files. They assume an empty test cluster.

The tests compare the installed SQL rows, native policy and independent expectations. A second fixture changes the resource to `Pass`, the collection to `passes` and the repeat rejection to `NotAvailable`. The tests use separate client processes and check PostgreSQL's lock waits before allowing a transaction to proceed.

- **Competing scans.** Another ticket can enter while one ticket is locked. A waiting scanner loses if the first commits and can win if the first disconnects before commit.
- **Lost responses.** The harness kills the winning client after commit, stops PostgreSQL without a clean shutdown and restarts it. A new connection must return the original admission time.
- **Request identity.** A concurrent duplicate gets the same receipt. Reusing an ID for another ticket or scanner in the same tenant fails. Different tenants can reuse an ID independently.
- **Audit and delivery.** A failed audit or outbox insert rolls back the admission. The consumer projects one row per event even when all events are delivered again after recovery.

The [HTTP race](../../bootstrap/src/api/loopback/replica.rs) also needs curl with Unix socket support. Each request runs in a separate worker process on a private socket. A test grant maps to one scanner login. Missing and rejected grants fail before body validation. Two clients send REST and Connect JSON requests for the same ticket. The harness observes both requests waiting in PostgreSQL before releasing the row lock. The winner exits after commit with no response. A third process accepts a Connect Protobuf retry and must return the original timestamp. A REST retry must match it.

## Transaction boundaries

The database login identifies a scanner in exactly one tenant. Every call checks that the scanner is enabled before inspecting the request, including retries. The adapter accepts names such as `tickets/a` and optional UUIDv4 request IDs. Without an ID the scanner cannot recover a lost success by replay. A validation-only call attempts the same writes in a subtransaction and discards them, omitting a newly generated time.

The adapter requires read committed isolation. A ticket row lock orders checks on one ticket. A unique constraint arbitrates requests racing for different tickets with the same ID. The receipt is the authoritative admission state. It commits with the audit record and the event. A successful response may be sent only after commit.

The [native adapter](../../bootstrap/src/api/loopback/postgres.rs) uses the pinned `tokio-postgres` client over a private Unix socket. It binds the resource, request ID and validation flag as parameters. It acknowledges success only after commit and never automatically retries an ambiguous transaction. The independent SQL tests also use `psql`. These tests use one primary and synthetic grants. A deployable Byg service, production identity, audit retention, broker delivery and failover remain open work.
