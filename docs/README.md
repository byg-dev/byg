# Byg design record

The [January 1, 2027 specification](SPECIFICATION.md) is preserved as written. Its version, **0.2**, identifies a design document. It does not identify a compiler release.

The language is **Byg**, the command is **`byg`**, the source extension is **`.byg`**, and development is **public under Apache 2.0**. Read `lang` in the original examples as `byg`.

The [current engineering decisions](DECISIONS.md#engineering-baseline) settle the bootstrap and target choices in sections 17, 23 and 24. The [API conformance policy](API_CONFORMANCE.md) supersedes the exception language in sections 10.2 and 24. The [CLI contract](CLI.md) makes the requirements in section 20 explicit across commands.

| Document | Role |
| --- | --- |
| [Decisions](DECISIONS.md) | Current direction and the reasons behind it |
| [CLI contract](CLI.md) | Human and JSON results, automation and acceptance cases |
| [API conformance](API_CONFORMANCE.md) | How generation, checking, testing and CI must enforce the pinned AIP rules |
| [Reference applications](APPLICATIONS.md) | Readability and failure scenarios for tickets, a ledger and a data pipeline |
| [Roadmap](../ROADMAP.md) | Work still to do and how to judge it |
| [Documentation and releases](DOCUMENTATION.md) | Additional requirements for generated artifacts |
| [Brand guide](BRAND.md) | Approved identity and README logos |
| [Contributing](../CONTRIBUTING.md) | How to suggest a change while the design is open |

## Reading the specification

- **Sections 1–5** cover the thesis, influences, syntax and types.
- **Sections 6–9** cover ownership, performance, effects, concurrency and verification.
- **Sections 10–14** cover public contracts, storage, plugins, security, observability and audit.
- **Sections 15–16** cover libraries, packages and numerical computing.
- **Sections 17–20** cover compiler architecture, incremental CI, deployment and tooling.
- **Sections 21–25** cover acceptance cases, benchmarks, milestones, risks and references.

When a decision changes, record the date, rationale, affected sections and how to test the change. Preserve earlier snapshots so readers can distinguish a change of direction from an implementation bug.
