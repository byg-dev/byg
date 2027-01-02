# Two scanners, one ticket

A scanner submits a ticket and an optional request ID. When a scanner retries a successful request, it gets the first admission time. A different request for a used ticket fails with `AlreadyCompleted`.

[Read the rule in Byg](policy.byg) or run it from the repository root.

```sh
byg test examples/admission --native
byg run examples/admission --release
```

The program prints six rows. Each pairs a ticket state with one possible request history. The [PostgreSQL adapter](provider.sql) looks up the resulting decision while holding a lock on the ticket. The application never needs to send a query back to the compiler during a transaction.

| Request history | Unused ticket | Used ticket |
| --- | --- | --- |
| New request or no ID | Admit | AlreadyCompleted |
| Same ID, scanner and ticket | Conflict | Replay the receipt |
| Same ID, different scanner or ticket | InvalidInput | InvalidInput |

A matching receipt for an unused ticket would indicate inconsistent inputs. A missing decision stops the transaction.

## Run the database tests

Install the [bootstrap prerequisites](../../bootstrap/README.md) and PostgreSQL server tools. Run as an ordinary user on macOS or Linux. `pg_config --bindir` must point to a directory containing `initdb`, `pg_ctl`, `postgres` and `psql`. Set `BYG_PG_BIN` to an absolute directory to select a different installation.

```sh
cargo test --locked --test conformance admission:: -- --include-ignored
```

The [test harness](../../bootstrap/tests/conformance/admission.rs) starts a separate database for each live test, with a private Unix socket, TCP disabled and no connection to an existing cluster. It creates disposable login roles and fixtures. Use the harness to run these SQL files. They assume an empty test cluster.

The tests compare the native policy with independent expectations before loading the rows. They use separate client processes and check PostgreSQL's lock waits before allowing a transaction to proceed.

- **Competing scans.** Another ticket can enter while one ticket is locked. A waiting scanner loses if the first commits and can win if the first disconnects before commit.
- **Lost responses.** The harness kills the winning client after commit, stops PostgreSQL without a clean shutdown and restarts it. A new connection must return the original admission time.
- **Request identity.** A concurrent duplicate gets the same receipt. Reusing an ID for another ticket or scanner in the same tenant fails. Different tenants can reuse an ID independently.
- **Audit and delivery.** A failed audit or outbox insert rolls back the admission. The consumer projects one row per event even when all events are delivered again after recovery.

## Transaction boundaries

The database login identifies a scanner in exactly one tenant. Every call checks that the scanner is enabled before inspecting the request, including retries. The adapter accepts names such as `tickets/a` and optional UUIDv4 request IDs. Without an ID the scanner cannot recover a lost success by replay. A validation-only call attempts the same writes in a subtransaction and discards them, omitting a newly generated time.

The adapter requires read committed isolation. A ticket row lock orders checks on one ticket. A unique constraint arbitrates requests racing for different tickets with the same ID. The receipt is the authoritative admission state. It commits with the audit record and the event. A successful response may be sent only after commit.

This reference application uses one PostgreSQL primary. Its SQL binding is handwritten. The database sessions stand in for service replicas. There is no public RPC, external event broker, automatic SQL generation, or failover guarantee here. The private test logins model identity after authentication. Production identity, audit retention and delivery infrastructure remain open work.
