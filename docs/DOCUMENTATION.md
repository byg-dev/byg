# Documentation and release history

**Design proposal · January 1, 2027** · The [bootstrap](../bootstrap/README.md) generates Markdown for function signatures, ownership, failure sets and calls. `byg changes BEFORE AFTER` compares two checked files or directories and reports affected tests. `byg api docs` documents resource bindings, expected Get and List signatures, and test pagination limits. `byg api docs --check` detects drift without modifying the reference. These signatures come from the binding generator. The command does not read handler source or infer business rules. Revision resolution, release planning and the remaining outputs below are planned.

The compiler can report that a reservation expires after ten minutes. Only the application owner can explain why ten minutes is right for this event. Preserve both kinds of information and make their origins clear.

## One source for each fact

| Input | Generated Markdown |
| --- | --- |
| Typed definitions and dependency graph | Signatures, callers, ownership, effects, failures, invariants and links to source |
| Protobuf descriptors and API profile | Services, resources, methods, request and response types, validation, bindings and canonical errors |
| Storage and workflow declarations | Models, migrations, events, outbox delivery, transitions and recoverable failure paths |
| Policy and provider declarations | Authorization, transaction boundaries, consistency, concurrency, cache invalidation and audit requirements |
| Verified examples and test results | Runnable examples, scope, tested targets and unresolved obligations |
| Actual dependency edges | Architecture and sequence diagrams with links to the underlying definitions |
| Release comparison and benchmark evidence | Changes, compatibility risks, migration requirements and measured regressions |

Human-authored rationale lives alongside the relevant declarations or in linked design notes. Regeneration must preserve it. Missing intent stays visibly unspecified. Never synthesize business justification from a diff.

## Proposed workflow

| Command | Expected behavior |
| --- | --- |
| `byg init` | Generate a project README and badge configuration from available repository and workflow metadata. Preserve authored content on subsequent runs. |
| `byg docs` | Generate deterministic Markdown. Write affected pages and indexes, retire obsolete generated pages and leave authored files intact. |
| `byg docs --check` | Compare expected output with the checkout without editing it. Fail CI on missing, stale or orphaned generated pages. Report paths and causes. |
| `byg changes` | Compare two revisions using typed definitions, descriptors, policies, dependencies and evidence. Explain affected consumers. |
| `byg release plan` | Propose version changes, migration steps and draft release notes for review. Publishing is a separate action. |

## README badges

The README should tell a reader what they can download, what has been verified and where to find the evidence. The repository shows its license and the status of the bootstrap build and conformance workflow on `main`. Separate release, documentation and platform badges await evidence.

| Badge | Source and click destination |
| --- | --- |
| Release | Latest published stable GitHub release and its release notes |
| Build | Build workflow on the default branch and its run history |
| Tests | Required test workflow on the default branch and its results |
| Docs | Workflow running `byg docs --check` and its validation report |
| License | Repository license detected by GitHub and the [license file](../LICENSE) |
| Platforms | Passing target matrix for the named release and its per-target evidence |

Use compact flat badges. Prefer Byg blue for versions and green for verified passes. Give every badge a text label and a link. Use [Shields.io](https://shields.io/) for public repository metadata and [GitHub Actions status badges](https://docs.github.com/en/actions/how-tos/monitor-workflows/add-a-status-badge) for workflows.

The proposed `byg init` should derive the repository, default branch and available checks. Omit unconfigured badges. Keep failures visible once a check is configured. A missing, skipped or partial run cannot be reported as a verified pass. Never send private project details or credentials to a public badge provider.

Keep the generated block separate from authored prose. Check its configuration and destinations deterministically in CI. Fetch live status at display time so a new run does not cause a README commit. When a Byg package registry exists, expose version, download count and documentation status per package from registry records.

## A review example

Suppose a policy changes the hold duration from ten minutes to five. The wire schema stays identical. The change report should identify the policy and affected workflows, update the duration in generated documentation and select expiry and retry tests. It should flag the effect on outstanding reservations for human review. Only an explicit migration rule can establish what happens to existing holds.

A field renumbering is a separate compatibility failure. A faster benchmark counts as evidence only when the workloads, targets, methodology and correctness gates are comparable. Report source, ABI, wire and behavior changes separately.

## Acceptance checks

1. A clean render and an incremental render of the same inputs produce identical Markdown. Exclude machine paths, local timestamps and incidental ordering.
2. An isolated edit updates dependent pages and indexes. A renamed or removed definition leaves no stale links or generated pages.
3. Changes to imported annotations, policy, examples, generator version or templates invalidate the appropriate output. Unknown dependencies broaden regeneration.
4. Examples marked as tested have matching evidence. Missing checks, assumptions and runtime-only guarantees stay visibly distinct from proofs.
5. A seeded secret, private fixture value or personal trace detail never reaches published output. Publish from explicitly allowed fields.
6. A breaking change identifies affected callers and requires a migration or major-version decision. Draft notes separate mechanical facts from human-reviewed impact.
7. Machine-readable output exposes the same findings, source locations and verification scope as the human output.
