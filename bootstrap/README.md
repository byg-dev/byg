# Build and test the Byg bootstrap

From the repository root, install Rust through rustup and make Clang available on PATH. The toolchain file selects Rust 1.95.0. Clang consumes the LLVM IR directly and links the host executable.

```sh
cargo build --release --locked
cargo test --locked
cargo install --path bootstrap --locked
byg check examples/tickets.byg --json
byg inspect affected remaining examples/tickets.byg --json
byg test examples/tickets.byg
byg interpret examples/tickets.byg
byg run examples/tickets.byg --release
byg build examples/tickets.byg
examples/.byg/bin/tickets
```

All three executions should print 42. Run `byg ir examples/tickets.byg` to see the generated LLVM. The current development compiler supports a single source file for native execution. The ticket example covers pure arithmetic. Reservation APIs and distributed coordination are still design work.

## Current grammar

```text
file      := ["module" dotted_name NEWLINE] function+
function  := "function" name "(" [parameter ("," parameter)*] ")" "returns" type NEWLINE
             INDENT statement* "return" expression NEWLINE DEDENT
parameter := name "as" type
type      := "Integer" | "Bool"
statement := ("let" name "=" expression | "require" expression) NEWLINE
           | "if" expression NEWLINE INDENT "return" expression NEWLINE DEDENT
```

Four spaces indent a block. Use ASCII lower-case identifiers with underscores and digits, decimal integers, `true`, `false`, local names, calls and parenthesized expressions. A hash starts a comment. A minus sign can prefix an integer literal. The module header currently validates a name only. The parser recovers at top-level declarations.

Binary operators associate to the left. From lowest to highest precedence they are `or`, `and`, comparisons (`== != < <= > >=`), addition and subtraction, then multiplication and division. Boolean operations short-circuit. Integer arithmetic checks signed 64-bit overflow. Division truncates toward zero. Preconditions must be Boolean. Native binaries print Boolean results as 0 or 1. Failed requirements exit 41 and arithmetic faults exit 42.

The Rust seed parser reads [the first Byg compiler module](../compiler/precedence.byg) using compound comparisons and logical operators. The reference evaluator derives the single-character operator table before parsing user code. The remainder of the compiler is still Rust. The bootstrap rejects recursion, calls deeper than 64 functions, lines over 256 tokens and deeply nested expressions. Interpreter evaluation also has stack and step limits.

## Project and query behavior

In an empty directory run `byg init`. Review changes to `byg.toml` before updating `byg.lock` with `byg lock`. A standalone file works without either file. Optional tool pins use a declared version and an executable basename under `[tools.NAME]`. The lock records the SHA-256 digest of the first matching file on PATH. It does not execute the tool or independently verify its declared version. Pins are host-specific until cross-target resolution is implemented.

With a manifest, bare `check`, `inspect`, `lint` and `test` scan the root and the services, packages and api trees. Each directory is one function namespace. Tests live beside their functions and start with `test_`. Foreign apps keep their own build tools. Discovered Protobuf contracts block verification with BYG5001 until the required evidence can be produced. Explicit files narrow semantic analysis to that file. There is no dependency download or external client generation yet.

Use `byg inspect` with `symbol`, `callers`, `dependencies`, `effects` or `affected`, a function name and a file. Affected paths show which tests could observe an edit. Type results depend on the caller body and callee signatures. Passing pure interpreter tests additionally depend on transitive behavior. Positions and comments are excluded. Results are local to the compiler binary and lock inputs under `~/.cache/byg/bootstrap`. Set `BYG_NO_CACHE=1` for fresh verification. The local user owns this trust boundary.

`byg fmt` compares the parsed program before writing. `byg docs` generates signatures and call relationships under `.byg/docs`. Both accept `--check`. The [JSON envelope](result.schema.json) uses one-based positions and zero when no position is available. Exit codes are 0 for success, 1 for rejection, 2 for usage, 3 for tool errors and 130 for handled cancellation. Run `byg --help` for current commands.
