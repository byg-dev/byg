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

## Acceptance cases

1. Run a malformed file through both renderers. Each reports the same error codes, locations and exit status, including a second independent error after parser recovery.
2. Run an unknown subcommand with `--json` and no terminal. A program can decode the failure and discover valid alternatives without parsing stderr.
3. Edit one function body. Compare the affected tests with a clean run. Change an imported schema annotation and check that newly affected consumers appear with reasons.
4. Force a cache miss and a performance regression. Show the changed inputs, measured delta and budget. A required budget violation fails verification.
5. Check outdated docs and preview a fix or deployment. Confirm that source files, dependencies and infrastructure stay unchanged. Disposable analysis caches may be populated.
6. Remove required AIP evidence. Both renderers must report incomplete verification and fail the check, build and CI gate.
