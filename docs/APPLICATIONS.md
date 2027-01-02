# Reference applications

These are proposed scenarios for evaluating the [full platform](../ROADMAP.md). Each uses explicit example policies. Authors can choose different policies. Byg must make the chosen behavior readable and expose the guarantees behind it.

For a readability review, give someone the rule and the sequence of events. Ask them to predict the result before showing the expected outcome. Record where reasonable readers disagree. A shorter spelling that hides the deciding rule needs revision.

## Concurrent ticket service

The [admission example](../examples/admission) exercises this rule with a compiled Byg policy, a generated PostgreSQL transaction and independent HTTP test workers. The [live CLI example](../examples/admission#try-a-real-admission-locally) uses the same worker and native PostgreSQL client with private sockets and test grants. Production authentication and service deployment remain open.

**Rule.** An authorized scanner may admit a ticket once. A repeat of the same authorized request returns the original receipt. A different request for a used ticket fails with `AlreadyCompleted`.

**Sequence.** Two scanners submit distinct requests to different replicas. Scanner A's request commits first, but the replica stops before sending a response. Scanner B reaches the same ticket. A retries through a third replica.

**Expected outcome.** B receives the state failure. A gets the original timestamp. There is one committed admission and one corresponding success audit record. Replaying a delivery cannot count another admission. Another ticket can progress independently.

**Reject.** A provider offers only a process-local lock, or the implementation checks a cached ticket before an unconditional write. Neither protects the transition across replicas.

**Change to try.** Shorten a reservation from ten minutes to five. Identify affected expiry tests and documentation. Ask the author how to handle existing holds. The [reservation scenarios](../ROADMAP.md#reserve-the-last-ticket) also cover payment arriving during expiry.

## Financial ledger

**Rule.** An authorized operator can move a positive DKK amount between two distinct accounts in one ledger. In this example the source must have sufficient available funds. A posted transfer has equal and opposite entries, a durable receipt and an audit record. Corrections use linked reversing entries.

**Sequence.** Account A holds 100 DKK. B and C each hold zero. A transfer of 70 DKK from A to B commits, but the response is lost. A second request tries to move 50 DKK from A to C. The first caller retries with the original request ID and intent.

**Expected outcome.** A holds 30 DKK, B holds 70 DKK and C holds zero. The second request fails. The retry returns the original receipt despite the lower balance. Reusing the first ID in the same scope with C as the destination must fail. A crash between entries leaves neither entry visible.

**Reject.** A transfer mixes DKK and EUR without a declared conversion, or stores each side in an independent transaction. The toolchain can check currency and atomicity. A balanced entry alone cannot establish that B was the intended recipient.

**Change to try.** Allow an overdraft for one account class. Revisit the authorization rule, boundary cases, generated policy documentation and affected tests. The balanced-entry invariant must still hold.

## Event-driven data pipeline

**Rule.** A warehouse emits a complete stock snapshot for each product with a strictly increasing revision. The dashboard shows the latest accepted revision per tenant, warehouse and product. Operators must be able to replay retained input with a corrected mapper. Only the transactional inventory service may authorize a sale.

**Sequence.** Revision 42 reports eight units. The consumer commits the projection and crashes before acknowledging delivery. Revision 42 arrives again, followed by delayed revision 41 reporting eleven units. Another message claims revision 42 with a different quantity.

**Expected outcome.** The dashboard stays at eight. The exact duplicate has no second effect. The older snapshot cannot replace a newer one. Quarantine the conflicting payload with its source identity and alert the operator. Advance the partition checkpoint only after all earlier deliveries have durable outcomes. Independent partitions can continue.

**Reject.** A consumer acknowledges work before durable processing, omits tenant identity from its key or lets arrival time override the declared revision rule. If the producer sends quantity changes instead of snapshots, discarding older revisions could lose updates. That requires another policy.

**Change to try.** Correct a unit conversion. Replay retained inputs through the pure mapper into an isolated projection, compare results, then promote the reviewed version. Check backlog, freshness, quarantine counts, redaction and recovery after interruption.

## Evidence across applications

For each case, compare what a reader predicted with the declared policy, compiler diagnostics, runtime behavior and generated Markdown. Identify assumptions about the provider and distinguish static guarantees from real integration results. Track which checks rerun when a rule changes and verify the outcome against a clean run.
