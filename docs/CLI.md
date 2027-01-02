# The Byg CLI

**Design requirement · Applies to every command.** The CLI is the primary interface for people, agents and CI. Every invocation produces one structured result. The terminal and JSON renderers present the same findings, evidence and outcome. The [bootstrap guide](../bootstrap/README.md) describes the current implementation. This document also covers planned commands.

## One result, two presentations

| Interface | Required behavior |
| --- | --- |
| `--json` | Write one versioned JSON result to standard output on success or failure, including usage errors. Keep progress, prompts, colors and incidental logs out of the result. Make this mode non-interactive. |
| `--help` | Describe the command, subcommands, flags, side effects, exit meanings and examples. Support discovery in JSON and generate shell completions from the same command definitions. |
| `--check` | For commands that maintain files, verify expected state without rewriting files. Report drift with a nonzero exit. |
| `--dry-run` | For operations that change state, show the proposed changes, affected resources and missing permissions without applying them. |
| CI | Provide an explicit non-interactive mode. Fail with an actionable diagnostic when required input or authorization is missing. Never assume consent. |
| Exit status | Publish stable exit codes for success, rejected input or failed verification, invalid usage and tool failures. A required check that cannot finish returns a nonzero exit. Both renderers use the same exit code. |

The result must identify the schema version, command, outcome, verification scope, diagnostics and relevant artifacts. Version the contract independently of compiler releases. Publish a machine-readable schema and fixtures before shipping the interface. Preserve field meanings and exit codes within a major version.

A diagnostic carries a stable reason, an actionable explanation, expected and observed behavior, relevant source ranges and related locations when available. Include a safe edit when one exists. If correction requires business judgment, explain the decision the author must make. Exclude secrets from every renderer.

## What a builder can ask

| Proposed invocation | Answer |
| --- | --- |
| `byg check --json` | Which declarations passed, which failed and which required checks remain unresolved? Include the [AIP report](API_CONFORMANCE.md) for APIs. |
| `byg postgres examples/admission --dry-run --json` | Which resource, policy and six decisions would the compiler install? Report the local artifact path and whether its contents would change. Generation is offline. |
| `byg inspect symbol Ticket` | Where is this defined, what does it mean and which schema supplied it? |
| `byg inspect callers check_in` | Which definitions call this operation, and where? |
| `byg inspect dependencies check_in` | Which definitions, generated inputs, providers and policies does it depend on? |
| `byg inspect effects check_in` | Which effects and failures have been declared or inferred? |
| `byg inspect affected` | Which tests and artifacts are affected, and along which dependency paths? |
| `byg cache status` | What was reused, what missed and which input or trust condition changed? |
| `byg explain` | What does a diagnostic mean, what evidence triggered it and how can the author fix it? |
| `byg bench` and `byg profile` | Which budget changed, against what baseline, with which measured costs and source locations? |

Checks and tests use incremental analysis automatically. Track executed, reused, excluded and unresolved work separately. Recompute whenever dependencies are uncertain. A deliberately narrow query may complete successfully while reporting partial coverage. It can never satisfy a required full check.

## Guided project and resource creation

**Design requirement · Planned, not yet implemented.** The CLI is an interactive engineering assistant as well as a command runner. A beginner should get the same foundation an experienced backend architect would choose. The default path is a coherent, standards-compliant system, not an empty template or a questionnaire about implementation details.

Use the existing `byg init` entry point to guide new projects and extend existing workspaces. Resource, service, field and relationship creation use the same checked model and rule catalog. Learn the current workspace before proposing changes. Use existing resource identities, shared types, dependencies and naming conventions instead of producing duplicate models.

### Recommended configuration

Illustrative terminal interaction:

```text
$ byg create resource User

  Recommended foundation
  ✓ Canonical resource name
  ✓ Automatic creation and update timestamps
  ✓ Standard Get, List, Create and Update methods
  ✓ Field validation and structured errors
  ✓ Generated API contract, documentation and tests

? Use recommended configuration? Yes
? Add personal information? Yes
  + given_name, family_name, email
? Belongs to an existing Organization? Select relationship
? Allow deletion and recovery? Choose lifecycle
? Prevent concurrent updates from overwriting one another? Yes
? Add more fields or relationships? ...
? Who may read or change these users? Define policy

Review the proposed schema, API and storage changes.
```

The standard is offered first, with concise explanations and a single acceptance choice for compatible defaults. Authors can add fields, relationships, constraints and methods at any time. Reuse an existing canonical field when its meaning matches. Do not silently remove applicable requirements or create an API that violates the selected AIP revision.

- Keep a versioned catalog of canonical semantic types and standard fields. For example, [AIP-148](https://google.aip.dev/148) defines resource `name`, `create_time`, `update_time`, `given_name` and `family_name`. Timestamp fields use the standard Protobuf timestamp and server-maintained behavior. Explain why `created_at` is not the recommended public API spelling. Prefer standard Google types for money, time, dates, locations and addresses instead of inventing equivalents.
- Propose resource names and parent relationships, identifiers, cardinality, ownership, required or optional fields, defaults, uniqueness, validation, indexes and reference integrity. Derive only what follows unambiguously from the declared model. A reference across services is not automatically a local database foreign key.
- Recommend the applicable standard resource methods, field masks, pagination, canonical errors and annotations, request deduplication and freshness protection. Offer deletion, retention, recovery, events and audit explicitly where relevant. Do not grant a public endpoint, a permission or a destructive lifecycle by accepting a generic default.
- Ask only consequential, unresolved questions: ownership, tenant boundaries, authorization, privacy, lifecycle, required business invariants and consistency. Use denial by default when permissions are unspecified. Never fabricate a business requirement or infer that personal data is public.
- Every recommendation carries its reason, rule ID, source and whether it is mandatory, a recommended default or an author-owned decision. Mandatory AIP requirements and the compiler's other rules remain enforced when a user customizes the result.

### One planner for people and agents

Proposed invocations (the final spelling follows the CLI command contract):

| Invocation | Purpose |
| --- | --- |
| `byg init` | Select a standard project profile and generate only missing project files. |
| `byg create resource User` | Guided field, relationship, policy and service design. |
| `byg create service Users` | Select existing resources and generate applicable operations. |
| `byg add field User.email` | Select the canonical type, behavior and constraints. |
| `byg add relationship User.organization` | Resolve an existing resource and choose cardinality and ownership. |
| `byg create resource User --spec user.json --dry-run --json` | Validate a machine-readable request and preview the proposed changes without editing source. |
| `byg apply` | Apply an explicitly selected, previously reviewed local plan, after revalidating its inputs. |

The interactive picker, JSON input and editor integration all call the same deterministic plan function. Publish versioned input and result schemas. An agent may accept the recommended defaults in its request, then supply only its domain-specific choices. If a necessary choice is missing, return structured questions with valid options, recommended choices, constraints and rule IDs; never wait for input in JSON mode. Answers can be fed back into a new plan. Identical accepted inputs, workspace state and toolchain must yield identical plans. Never require a language model to interpret the resulting program.

A plan covers the canonical schema (Protobuf for public resources), typed Byg declarations and handler interfaces, persistence models, candidate migrations, ConnectRPC and REST bindings, compatible client generation, validation, tests, audit and observability hooks, Markdown documentation and a semantic change report. It must identify author-owned policy and logic still required. One authoritative declaration per fact; generated outputs are derived rather than parallel editable schemas.

Before applying, report the exact files and semantic changes, affected consumers and tests, migration and compatibility risks, unresolved requirements and evidence scope. Bind the plan to the workspace inputs and toolchain revision; reject a stale plan and regenerate. Preserve human-written code and stable Protobuf field numbers. Reapplying an unchanged plan is a no-op. An incomplete preview is useful but cannot certify a build or a deploy. Destructive or data-loss migrations and live deployment need a separate explicit decision; local generation never applies them to production.

Once generated, the ordinary compiler, linter, API verifier and tests enforce the very same rules. Handwritten and generated models must pass identical checks. Add the generator's inputs and rule revision to the incremental dependency graph, so unrelated services do not rebuild. The target is a verified standard resource in seconds, measured on reproducible fixtures, leaving the author to write only business-specific behavior.

## Acceptance cases

1. Run a malformed file through both renderers. Each reports the same error codes, locations and exit status, including a second independent error after parser recovery.
2. Run an unknown subcommand with `--json` and no terminal. A program can decode the failure and discover valid alternatives without parsing stderr.
3. Edit one function body. Compare the affected tests with a clean run. Change an imported schema annotation and check that newly affected consumers appear with reasons.
4. Force a cache miss and a performance regression. Show the changed inputs, measured delta and budget. A required budget violation fails verification.
5. Check outdated docs and preview a fix or deployment. Confirm that source files, dependencies and infrastructure stay unchanged. Disposable analysis caches may be populated.
6. Remove required AIP evidence. Both renderers must report incomplete verification and fail the check, build and CI gate.
7. Create the same User model interactively and from JSON. Both produce the identical plan and generated declarations; missing decisions return structured choices in JSON without blocking for input.
8. Accept the recommended standard fields and add a domain field and an existing resource relationship. Reject a duplicate type, noncompliant standard field name, incompatible relationship or a missing required policy. Check that timestamps are server-maintained rather than caller-writable.
9. Add a field to an existing resource and preview the migration. Keep field numbers, authored logic and unrelated services unchanged. Detect a breaking change, stale plan, or destructive migration before applying it. Reapplying an identical plan produces no changes.
10. Generate a standard CRUD service with applicable methods, bindings, persistence, tests and docs. Run the independent API and provider conformance suites. A missing runtime guarantee or incomplete AIP evidence must fail verification even for generated code. Compare the time to a verified resource and affected rebuild scope with a clean build.
