# Build and test the Byg bootstrap

From the repository root, install Rust through rustup and make Clang available on PATH. The toolchain file selects Rust 1.95.0. Clang consumes the LLVM IR directly and links the host executable. The macOS and Linux test suites also require curl with Unix socket support for an independent HTTP client check.

```sh
cargo build --release --locked
cargo test --locked
cargo install --path bootstrap --locked
byg doctor --json
byg check examples/tickets.byg --json
byg inspect affected remaining examples/tickets.byg --json
byg test examples/tickets.byg
byg interpret examples/tickets.byg
byg run examples/tickets.byg --release
byg build examples/tickets.byg
examples/.byg/bin/tickets
```

All three executions should print 42. Run `byg ir examples/tickets.byg` to see the LLVM IR. The arithmetic examples model local decisions. Reservation APIs and distributed coordination are still design work.

## Check an installation

Run `byg doctor` from any directory. Inside a workspace it checks the manifest, tool pins and lock before testing the compiler. Outside a workspace it reports `standalone`. It runs a built-in UTF-8 program through the interpreter, native debug and native release, comparing each result with the expected greeting. It uses a temporary directory and leaves project code and caches untouched.

Use `byg doctor --json` for the host, compiler version, workspace status and checks that passed. A stale lock returns `BYG4002` and exit 1. A missing Clang returns `BYG9003` and exit 3. Run `byg check` separately to verify your project.

## What you can write

| Try this | What it demonstrates |
| --- | --- |
| `byg run examples/store/services/tickets -- 3` | Use two local packages and the standard number parser |
| `byg run examples/quantity.byg -- " 3 "` | Import two Byg modules, parse input and calculate a price |
| `byg run examples/arguments.byg -- Rasmus Aarhus` | Pass two UTF-8 arguments to a native program |
| `byg run examples/greeting.byg -- Rasmus` | Join a name with text literals |
| `byg run examples/hello.byg` | UTF-8 text and equality |
| `byg test examples/clock.byg --native` | Test an expiry deadline with a fixed clock |
| `byg run examples/lists.byg` | Filter sensor readings into a variable-length list of labels |
| `printf 'Byg' \| byg run examples/input.byg` | Read a UTF-8 stream and count its bytes |
| `byg run examples/sort.byg` | Sort five integers with checked, in-place writes |
| `byg run examples/ownership.byg` | Grant exclusive mutation and transfer a value |
| `byg run examples/availability.byg` | Handle sold-out stock and propagate invalid input |
| `byg run examples/check_in.byg` | Find a ticket by name and update its receipt in place |
| `byg run examples/admission --release` | Compile the six decisions for the [PostgreSQL check-in tests](../examples/admission) |
| `byg postgres examples/admission --dry-run` | Preview a generated admission transaction offline |
| `byg run examples/box_office.byg` | Total the prices of three ticket records in an order |
| `byg run examples/arrays.byg` | Iterate over fixed-size prices and check each value |
| `byg run examples/loops.byg` | Scoped variables, iteration and nested conditionals |
| `byg test examples/inventory --native` | Multiple files, immutable records and runtime contracts |
| `byg run examples/decision.byg` | A closed variant and exhaustive handling of every case |
| `byg run compiler -- 'seats is [1, 2]'` | Count the tokens on a source line with a Byg program |
| `(cd compiler && byg test --native)` | Check the lexer, operator rules and Byg-written LLVM emitter |

The default test engine interprets pure tests and reuses matching passes. `--native` runs each test again from source. It compiles the suite at `-O0` and `-O3` and caches each object by compiler, workspace, Clang profile and the ordered tests with their transitive dependencies. An edit outside those dependencies can reuse both objects. Every invocation relinks and runs both binaries. In JSON, `result.codegen.reused` lists reused profiles. The separate `result.reused` list stays empty because every test ran. A test must return true in all three modes. The Rust conformance suite adds separate expected outputs and diagnostics.

## Current grammar

```text
file        := ["module" dotted_name NEWLINE] ("use" dotted_name NEWLINE)* (record | variant | function | admission)+
admission   := "admit" TypeName "from" collection "once" "using" name NEWLINE
record      := "record" TypeName NEWLINE INDENT (name "as" type NEWLINE)+ DEDENT
variant     := "variant" TypeName NEWLINE INDENT (Case ["as" type] NEWLINE)+ DEDENT
function    := "function" name "(" [parameter ("," parameter)*] ")" "returns" type NEWLINE INDENT [capability] [failures] statement+ DEDENT
capability  := "needs" ("input" | "clock" ["," "input"]) NEWLINE
failures    := "fails" reason ("," reason)* NEWLINE
parameter   := ["change" | "take"] name "as" type
scalar      := "Integer" | "Bool" | "Text"
element     := scalar | TypeName
type        := element | "Array of" element "length" length | "List of" element
empty_list  := "empty list of" element
comparison  := "equals" | "does not equal" | "is above" | "is below" | "is at least" | "is at most"
block       := INDENT statement+ DEDENT
target      := name ("." name | "[" expression "]")*
arithmetic  := "plus" | "minus" | "times" | "divided by"
statement   := ["variable"] name "is" expression NEWLINE
             | "set" target "to" expression NEWLINE
             | ("increase" | "decrease") target "by" expression NEWLINE
             | "add" expression "to" name NEWLINE
             | ("return" | "ensure") expression NEWLINE
             | "require" expression ["otherwise" reason] NEWLINE
             | "fail" reason NEWLINE
             | "if" expression NEWLINE block ["else" NEWLINE block]
             | "for" [name ","] name "in" expression NEWLINE block
             | "while" expression NEWLINE block
             | "match" ["attempt"] expression NEWLINE INDENT arm+ DEDENT
arm         := Case ["(" name ")"] NEWLINE block
```

Four spaces indent a block. Use ASCII lower-case identifiers with underscores and digits, PascalCase type and case names, signed decimal integers, `true`, `false`, local names, calls and parenthesized expressions. A hash outside a quoted literal starts a comment. A minus sign can prefix an integer literal. The module header currently validates a name only. The parser recovers at top-level declarations.

Binary operators associate to the left. From lowest to highest precedence they are `or`, `and`, comparisons, addition and subtraction, then multiplication and division. Boolean operations short-circuit. Integer arithmetic checks signed 64-bit overflow. Division truncates toward zero.

`is above` and `is below` exclude the boundary. `is at least` and `is at most` include it. Write `price is at least 10 and price is below 20` to include 10 and exclude 20. Use `equals` and `does not equal` for integers, text and booleans. The symbolic spellings still work. These phrases have the same precedence and short-circuit behavior as their symbolic equivalents.

- `name is value` introduces an immutable binding. `variable` bindings and `change` parameters accept `set`, `increase` and `decrease`. Names belong to their block. Conditions are Boolean and every function path must return.
- `[12, 14, 16]` has type `Array of Integer length 3`. All elements must have the same type. Use `count(prices)` for its length and `prices[0]` for its first element. Negative and out-of-range indexes fail with BYG3005. The length is part of the type and must be 1 through 1024, subject to the token limit for literals.
- `Array of Ticket length 3` holds three tickets. Read a field with `tickets[0].price` or iterate with `for ticket in tickets`. Arrays can hold records and variants, including values that contain array fields. Directly nested arrays such as `Array<Array of Integer length 2, 3>` are unsupported.
- Each record or array can contain at most 1,024 scalar fields after expansion. A two-field ticket fits 512 times. A 513th ticket exceeds the limit and produces BYG2011. A variant includes its tag and storage for every case.
- `repeat(value, length)` evaluates the value once, then fills a fixed array with that value. The length must be a literal from 1 through 1024.
- `set ticket.price to amount` changes one field. You can combine fields and indexes, as in `set rows[i].seats[j].price to amount`. The root must be a `variable` or a `change` parameter. Each index is evaluated and checked once, left to right, before the new value is evaluated. A failed check prevents the write. The assigned type must match exactly.
- `for price in prices` evaluates the array or list once, then binds each element in order. Use `for index, price in prices` to get the zero-based `Integer` index too. Both names are immutable and local to the loop. Reassigning the source variable does not change the remaining elements. Include a return after the loop even if the body can return.
- Construct a record with every named field in declaration order, for example `Inventory(available is 1, held is 0)`. Access fields with a dot. Record types are distinct even when their fields match.
- Construct a variant with `Decision.Reserved(3)` or `Decision.NotAvailable`. Each match arm returns a value. Each case must occur exactly once and only its arm can bind its payload. The current native layout stores a tag and a slot per alternative.
- Text literals use double quotes and JSON escapes. Text comparison supports equality and inequality. `byte_count` and `byte_at` operate on UTF-8 bytes. `slice(text, start, end)` takes a half-open range of byte offsets. Both endpoints must be character boundaries, in order and in range. Invalid slices produce BYG3005. Native text values hold a pointer and a byte length. Slices borrow their storage from immutable literals, process arguments or joined text. Embedded NUL is unsupported.
- `join(parts)` combines an array or list of Text in order. The single-threaded native bootstrap allocates an 8 MiB region on first use and releases it after the program or individual test. Each join consumes its UTF-8 byte length plus one terminator. The interpreter enforces the same cumulative limit. Exhaustion produces BYG3008 (standalone exit 46). Prefer one join over repeated appends in a loop.
- `require` checks a Boolean predicate when reached. Put `ensure` clauses before executable statements. They can refer to the parameters and `result`, and run on every successful return. These checks are dynamic.
- `main` returns Integer, Bool or Text. It may declare positional Text parameters. Supply exactly that many arguments after `--` with `run` and `interpret`, or directly to the built executable. The separator preserves values like `--json`. A standalone executable rejects a wrong argument count or invalid UTF-8 with exit 2 before running user code. Both compiler stages use [the same Byg UTF-8 state machine](../runtime/utf8.byg). The seed lowers `utf8_step` directly. The Byg compiler imports `standard.utf8` and computes a lookup table at compile time. Standalone binaries print Boolean results as 0 or 1. Exit codes 41 through 44 indicate a failed precondition, arithmetic fault, invalid index or failed postcondition respectively.

Both compilers use [the same Byg function](../compiler/packages/frontend/precedence.byg) to rank arithmetic, comparison and logical operators. The Rust seed needs only equality and conjunction to parse that module. It also reads the [character rules](../compiler/packages/frontend/characters.byg). The reference evaluator also derives the byte classes and transitions from [the Byg lexer](../compiler/packages/frontend/lexer.byg). The Rust parser consumes those tables for user code. The Byg implementation of `next_token` returns both the spelling and its byte range. The original seed scanner reads the embedded compiler modules and serves as a comparison in tests. The default CLI still uses Rust for parsing, type checking and most LLVM lowering. Both compilers use [the Byg text backend](../compiler/packages/backend/text.byg) for the Text layout, byte operations, comparisons and UTF-8 slice checks. They also share the [bounded join runtime](../compiler/packages/backend/join.byg). The bootstrap rejects recursive layouts and calls, call chains over 64 functions, lines over 256 tokens and deeply nested expressions. Interpreter evaluation also has stack and step limits.

The reference interpreter allows four million expression steps for an explicit `byg interpret` run and one million for embedded evaluations and tests. Exceeding the limit produces `BYG9002`. Native execution has no interpreter step counter.

## Change a count or keep the original

```byg
variable held is 4
remaining is held minus 1
require held equals 4
decrease held by 1
require held equals remaining
```

A name introduced with `is` is fixed. Here `remaining` is 3. Only the `decrease` statement changes `held`. To replace a count outright, write `set held to 0`. Use `increase held by quantity` to add the entire amount. Expressions use ordinary precedence, so `2 plus 3 times 4` is 14 and `(2 plus 3) times 4` is 20. Integer division uses `divided by`.

An adjustment requires a mutable Integer and an Integer amount. Both are signed. To reject a negative amount or prevent a count falling below zero, declare the business rule with `require`. The [inventory example](../examples/inventory/inventory.byg) checks both limits before moving stock. For `decrease rows[index].held by quantity`, each index is evaluated once and checked before the amount. An out-of-bounds index fails with `BYG3005`. Arithmetic overflow fails with `BYG3002` before storing the result. These are local changes to values. They provide no distributed transaction or locking guarantee.

The parser accepts older assignments and arithmetic symbols. The formatter converts bindings, record fields, arithmetic and simple updates to words. It preserves grouping and never merges two index evaluations into one. The names `add`, `increase` and `decrease` at the beginning of a statement introduce commands. Use a different name for a new immutable binding there.

## Build a list at runtime

```byg
function positive(values as List of Integer) returns List of Integer
    variable kept is empty list of Integer
    for value in values
        if value is above 0
            add value to kept
    return kept
```

`add value to kept` updates a list declared with `variable` or passed with `change`. An earlier copy keeps its original contents. To keep both versions by name, write `longer is append(kept, value)`. `count`, zero-based indexing, and both forms of `for` work on lists. `join` accepts a `List of Text`, including an empty one. The [readings example](../examples/lists.byg) shows how to filter a list of records.

Run `byg fmt --check` to check a file without writing it. `byg fmt` rewrites legacy collection types, empty constructors and simple assignments like `set kept = append(kept, value)`. It checks that both spellings parse to the same program before writing. It leaves comparison style to the author.

The type name `List` and function name `append` are reserved. Rename any existing declarations that use these names. Lists can contain integers, booleans, text, records or variants. They can be fields and case payloads. Directly nested collections and recursive layouts are unsupported. The element type must match exactly. For example, `add true to kept` in the example above fails with `BYG2001`. Indexed assignment is limited to fixed arrays. An invalid read fails with `BYG3005`, even if a longer version shares the same storage.

Each list stores a pointer and a length. Appending to the latest version uses spare capacity when available. Growth starts at four items and doubles capacity. Branching from an earlier prefix copies that prefix into a fresh buffer. Storage is retained until the program or test ends. The bootstrap has an independent 8 MiB list budget including headers, padding and old buffers. Exhausting it produces `BYG3012` (exit 48). Empty lists allocate no native buffer.

## Generate a PostgreSQL admission transaction

```byg
admit Ticket from tickets once using decide
```

Declare one admission per executable source group. Use a single capitalized ASCII noun and a regular plural collection. The bootstrap limits the noun to 57 letters and reserves names used by the adapter. The named function must be local and pure, take `Bool` and `Request` by read, return `Admission` and declare only supported failures. The [example](../examples/admission) lists every allowed outcome and shows how to verify the generated SQL in a disposable cluster.

The [Byg binding generator](../compiler/packages/bindings/admission.byg) supplies `Request` (Fresh, Retry, Changed), `Admission` (Admit, Replay), `outcome`, `admission_rows` and `main`. These names cannot be redeclared. The Rust driver expands the declaration before type checking and evaluates the six inputs before accepting a program. The [Byg rules](../compiler/packages/bindings/admission.byg) check every decision, including cache hits. The handoff test runs the checker and binding generator compiled by the rebuilt emitter at both optimization levels. The standalone Byg emitter accepts the expanded program. It cannot yet parse the declaration directly.

`byg postgres FILE` writes `.byg/postgres/<stem>.sql` beside the input. Selecting a directory uses `main.sql`. The [template](src/admission/postgres.sql.in) receives checked identifiers and decision labels. This command works offline. See `byg postgres --help` for preview and drift checks.

### Verify an admission contract

Use [the ticket example](../examples/admission#check-the-api-binding-offline) to produce a local contract. Run `byg api request DIR /v1/tickets/a:admit --body '{}'` to preview a REST POST and its Connect encoding. Run `byg api test DIR POLICY /v1/tickets/a:admit --body '{}'` to verify the resource, collection and policy with the reference interpreter and two native builds. A resource mismatch returns `BYG6004`. Both commands are offline by default.

Add [`--loopback`](../examples/admission#try-a-real-admission-locally) to the test command to exercise the native driver in a disposable PostgreSQL cluster on macOS or Linux. Byg checks the receipt, audit record and outbox after each HTTP request. This requires local `postgres`, `initdb` and `pg_ctl` binaries. The worker has no access to the setup session. The scanner can call the checked function and cannot read the underlying tables.

## Compile a program with a compiler written in Byg

The [Byg compiler](../compiler/services/emit) takes a source string or `-` to read standard input and writes LLVM IR. It collects signatures before checking bodies, checks every return path and rejects recursive calls. Run this from the repository root.

```sh
byg build compiler/services/emit --release
out=compiler/services/emit/.byg
"$out/bin/main" - < examples/tickets.byg > "$out/answer.ll"
clang -Wno-override-module -O3 "$out/answer.ll" -o "$out/answer"
"$out/answer"
```

The ticket program prints `42`. Try the same commands with [ticket availability](../examples/availability.byg), [arrays](../examples/arrays.byg), [ownership](../examples/ownership.byg) or [a greeting](../examples/hello.byg). For [arguments.byg](../examples/arguments.byg), run `"$out/answer" Byg Aarhus`. Named modules without `main` produce library IR. Compile those with `clang -c`.

The inventory example spans three files. They share one namespace and have no imports, so you can pass them together. The resulting program checks the conservation of seats and prints `42`.

```sh
cat examples/inventory/*.byg | "$out/bin/main" - > "$out/inventory.ll"
clang -Wno-override-module -O3 "$out/inventory.ll" -o "$out/inventory"
"$out/inventory"
```

| Feature | Byg-written emitter |
| --- | --- |
| Types | Integer, Bool, Text, fixed arrays, variable-length lists, records and variants. Functions accept read-only, exclusive `change` and consuming `take` parameters |
| Entry point | `main` accepts positional Text arguments and returns a scalar. Invalid UTF-8 or wrong arity exits with code 2 |
| Expressions | Signed literals, escaped UTF-8 text, arithmetic, comparisons, short-circuit logic, nested calls and forward references |
| Statements | `is`, `variable`, `set`, `increase`, `decrease`, `add`, `require`, `if`, `else`, `while`, `for` over an array or list snapshot, and `return` |
| Effects | `needs clock`, `needs input` or `needs clock, input` with transitive checks and pure contracts |
| Contracts and failures | `require`, `ensure`, `fails`, `fail`, `otherwise`, propagation and exhaustive `match attempt` |
| Text operations | `byte_count`, `byte_at`, `slice`, `join` and equality |
| Records | Named constructors in declaration order, nested field reads and writes, forward references and checked layout sizes |
| Variants | Tagged cases with optional payloads, exhaustive `match`, and arm-local bindings |
| Arrays | Nonempty homogeneous literals, `repeat`, `count`, indexed iteration, checked reads and writes, parameters and returns |
| Lists | Typed empty construction, `append`, `count`, indexed iteration, checked reads, snapshot sharing, parameters and returns |
| Bounds | 256 functions, 1,024 distinct caller–callee pairs, 64 functions per call chain, 32 record or variant layouts, 128 fields including tags in total, 64 active bindings per function, 40 nested blocks, 256 tokens per line and the bootstrap text and list region limits |

Keep one statement per line and indent by four spaces. Rejected programs exit with `InvalidInput` (65). Generated programs report failed preconditions (41), arithmetic faults (42), invalid indexes or slices (43), failed postconditions (44), clock errors (45), exhausted text storage (46), invalid standard input (47) and exhausted list storage (48). An uncaught declared failure uses its own exit code from 65 through 74. Resolve imports before handing the emitter one compilation unit.

When upgrading an older compiler across a runtime change, use `sh compiler/rebuild.sh "$seed" "$work/rebuild" --runtime-seed`. This preserves a bridge compiled with the previous runtime in `bridge/` before comparing the next two passes byte for byte. The ordinary two-pass rebuild remains the default.

### Replay the standard input, list and syntax upgrades

With the full Git history available, run `sh compiler/replay.sh "$(mktemp -d)/chain"`. This builds the pinned Rust seed, then uses Byg for each successive emitter with the Byg cache disabled. It checks the transition from arguments to standard input with a byte counter. Then it installs the runtime that supports lists and checks a native program that filters readings. The final two revisions reduce temporary text allocations and teach the emitter word arithmetic before the compiler starts using it. The script runs a native example that checks both a calculation and a change to the original count. The output directory retains the source revisions, toolchain versions, binaries and SHA-256 checksums. Set `CARGO_NET_OFFLINE=true` if the locked Rust dependencies are already available locally.

Two more revisions assemble expression instructions once and introduce arithmetic phrases. The replay compiles and runs a count adjustment before building the current source. Run `sh compiler/rebuild.sh "$chain/words/emitter" "$work/current"` with the replay directory as `$chain` and a fresh output location to continue to the current source without another Rust build.

### Rebuild the LLVM emitter with Byg

From the repository root, build the compiler once with the Rust seed. Then use that executable to compile the emitter's complete Byg source. The rebuilt executable compiles the same source again. [The rebuild script](../compiler/rebuild.sh) compares the LLVM modules, object files and native executables byte for byte. It exits on any difference. Each comparison uses one host and toolchain. Different targets have different binaries.

```sh
byg build compiler/services/emit --release
out=compiler/services/emit/.byg
work=$(mktemp -d)
sh compiler/rebuild.sh "$out/bin/main" "$work/rebuild"
"$work/rebuild/emitter" - < examples/availability.byg > "$work/availability.ll"
clang -Wno-override-module -O3 "$work/availability.ll" -o "$work/availability"
"$work/availability"
```

Expect `Sold out`. The `first/` and `second/` directories each contain `emitter.ll`, `emitter.o` and `emitter`. The script assembles one source file from the compiler, its two packages and three standard modules in a fixed order. It rejects unfamiliar imports. Both passes read that file through standard input, avoiding the host's command argument size limit. The workspace loader, CLI, incremental checks and reference interpreter still use Rust.

To reproduce the transition from an older Byg emitter, first rebuild [the 256-function compiler](https://github.com/byg-dev/byg/tree/9e9a5dba07330f0e41c4370b39225e93a60e7b62). Use that binary with the rebuild script from [the intermediate compiler](https://github.com/byg-dev/byg/tree/a21fa658d5ce9688afe1ba2d7ad9e30dcc0c85f3), which implements `read_input()` while still accepting source as an argument. For the first upgrade to this revision only, run `sh compiler/rebuild.sh "$intermediate" "$work/upgrade" --argument-seed`. The first pass then uses an argument, the second uses standard input, and all three byte comparisons still apply.

The emitter uses `Array of FunctionSpan length 256` to carry each function’s header, body and end positions from [declaration parsing](../compiler/services/emit/declarations.byg) to [LLVM generation](../compiler/services/emit/body.byg). The signature table and the layout and effect table share a function index. Each record stays within the 1,024-slot limit that applies to user programs.

Run `cargo test --locked --test conformance native_bootstrap_handoff` to verify the handoff. The test compares IR from the interpreted, seed-built and rebuilt emitters, links it at both optimization levels, and checks outputs against separate expectations. It exercises every byte for operator precedence and every state/byte pair for the UTF-8 runtime. It compiles the lexer with its character rules, runs the text, resource and number libraries and compiles the [literal encoder](../compiler/services/emit/literals.byg) with the number library. It also rebuilds both text runtime generators using the Byg compiler and checks that they reproduce the LLVM embedded in their own modules byte for byte.

## Standard modules

The compiler ships with Byg source for four standard modules. A `use` line after the optional module header makes the library functions available throughout the directory. Unknown modules and conflicting definitions fail verification. These imports need no downloads. Only functions reachable from the selected entry point enter its native executable.

| Import | Operations |
| --- | --- |
| [`use standard.numbers`](../standard/numbers/numbers.byg) | `minimum`, `maximum`, `clamp`, `parse_integer`, `decimal` |
| [`use standard.resources`](../standard/resources/resources.byg) | `valid_resource_id` checks lower-case labels, `matches_resource` checks paths such as `tickets/*` and `valid_uuid4` checks the format of a UUIDv4 request ID. |
| [`use standard.text`](../standard/text/text.byg) | `is_empty`, `starts_with`, `ends_with`, `ascii_space`, `trim_ascii`, `split`, `lines` |
| [`use standard.utf8`](../runtime/utf8.byg) | `utf8_step(state, byte)` advances one byte (0–255). Begin at 0, reject negative results and require state 0 at the end. |

`decimal` formats any Integer as signed decimal text. `parse_integer` accepts ASCII decimal digits with an optional leading minus. It reports `InvalidInput` on overflow, non-digits or a missing number. `clamp` reports `InvalidInput` when the lower bound exceeds the upper bound. Text comparisons are byte-exact. `trim_ascii` removes spaces and ASCII bytes 9 through 13 at both ends.

`split(text, separator)` returns a `List of Text` with one field per segment. It matches the exact separator from left to right without overlap, keeping leading, adjacent and trailing empty fields. Empty input gives one empty field. An empty separator fails the precondition (`BYG3001`).

`lines(text)` returns a `List of Text` of lines separated by LF or CRLF. It keeps blank lines, a final unterminated line and any lone CR. Empty input gives no lines. A final line ending adds no extra line.

The [key lookup example](../examples/lines.byg) reads one `key=value` pair per line, skips malformed lines and returns all values for the requested key in order.

```sh
printf 'color=blå\nfruit=lime\ncolor=green\n' | byg run examples/lines.byg -- color
# blå, green
```

## Shared code in a monorepo

A locked workspace resolves `use packages.pricing` to the Byg files in `packages/pricing/`. Nested paths work too. Each part must be a Byg identifier. A directory can import a package once for all its files. The directory path determines the import name. Source files can omit the module header. Local packages need no manifest entries, network access or lock updates when their bodies change.

Each directory must import the packages whose declarations it names. Importing two packages that depend on the same third package loads that dependency once for the program. Names must be unique across the full dependency closure. Byg rejects missing imports, cycles, undeclared dependencies and imported entry points. Package tests stay in their defining directory.

Try the [store workspace](../examples/store) from the repository root.

```sh
cd examples/store
byg test --native
byg run services/tickets -- 3
byg inspect affected packages.pricing.total --json
byg cache status
byg test --json
```

The example calculates the price of three tickets. The qualified query shows a path to the pricing test and another through checkout. Changing the rate invalidates those two tests. The inventory test stays reusable. A plain `byg test` at the workspace root runs all groups with cache reuse. Selecting one directory runs only that directory's tests.

A workspace check, test, documentation run or impact query parses a shared package once per invocation. Services can share a definition hash when they import the same function and its called signatures and record layouts match. Reusing the behavior hash also requires matching behavior for every callee. Each service still gets its own import checks and dependency graph. Private package tests stay with their owner. Formatting and linting still read each selected root directly.

## Passing values

```byg
function increment(change number as Integer) returns Integer
    increase number by 1
    return number

function finish(take number as Integer) returns Integer
    return number

function main() returns Integer
    variable count is 41
    updated is increment(change count)
    require updated equals count
    return finish(take count)
```

A plain parameter is read-only. `change` grants exclusive access to a variable for the call. A function may pass that access onward. Writes are immediately visible, including writes made before a typed failure. There is no implicit transaction.

`take` consumes a named owned binding. The checker rejects later reads until a variable is assigned a new value on every continuing path. A loop must restore any outer binding it consumes before the next iteration. Neither borrowing nor transferring permits a second use of the same binding within that expression. Preconditions and postconditions may only read values. Access modes participate in signature invalidation, Markdown and `inspect effects`.

The loop reads a snapshot. To change the original collection, use the index to write through its mutable binding.

```byg
for index, ticket in tickets
    if ticket.name equals name
        require ticket.admitted_at equals 0 otherwise AlreadyCompleted
        set tickets[index].scanned_by to scanner
        set tickets[index].request_id to request_id
        set tickets[index].admitted_at to now
        return tickets[index]
```

Here, `set ticket.scanned_by to scanner` would fail with BYG2012 because the loop binding is read-only. After `take tickets`, writing a single field cannot restore the consumed array. Assign a whole new array first.

[Ticket check-in](../examples/check_in.byg) combines a mutable ticket array with typed failures. Run `byg test examples/check_in.byg --native` to check a retry, an attempt to reuse a request ID for another ticket and a second scan. It processes one request at a time in memory. Restarting loses the receipts. It provides no coordination between replicas.

Both native emitters pass caller-owned storage for a returned record, variant or array. A fallible function writes its status and result to the same slot. The slot is allocated on function entry and reused when the call appears inside a loop.

The bootstrap checks whole bindings. In the Rust seed, arrays and records keep value semantics. Calls borrow existing storage when available and materialize temporary values once. Field reads can address a single nested element directly. An assignment still takes a snapshot, as does iteration when the source may change. It has no stored references, partial field moves, heap ownership, destruction hooks or cross-task borrowing yet.

## Reading standard input

```byg
function main() returns Integer
    needs input
    return byte_count(read_input())
```

Pipe text into `byg interpret examples/input.byg`, `byg run examples/input.byg` or the built executable. The first `read_input()` reads through EOF. Further calls share that immutable snapshot, including any final newline. The bootstrap accepts up to 1 MiB of UTF-8 without NUL bytes. An invalid, oversized or unreadable stream produces `BYG3009` (standalone exit 47).

Declare `needs input` on each caller before `fails`. For both capabilities, use `needs clock, input` in that order. Capture the text before checking a contract. Input reads in contracts and missing declarations produce `BYG2026`. Tests receive empty input in the interpreter and both native profiles, and rerun even when their code is unchanged. API handlers and admission policies must remain pure.

## Reading the clock

```byg
function expired(deadline as Integer) returns Bool
    needs clock
    return unix_seconds() is at least deadline
```

Declare `needs clock` before `fails` in every function that reads time or calls a function with this capability. A change to this declaration invalidates callers. Use `byg inspect effects expired examples/clock.byg --json` to see the requirement. Contracts must use a timestamp captured beforehand. The checker rejects an undeclared clock dependency or a clock read inside a contract with BYG2023.

`unix_seconds()` returns whole seconds since the Unix epoch from the system clock. This clock can move backwards. A failed clock read reports BYG3007 (standalone exit 45). Under `byg test` both the interpreter and native code use a fixed timestamp of 1700000000. Tests that require the clock run on every invocation.

## Declaring and handling failures

```byg
function check_stock(remaining as Integer) returns Integer
    fails NotAvailable
    require remaining is above 0 otherwise NotAvailable
    return remaining

function main() returns Integer
    match attempt check_stock(0)
        Success(count)
            return count
        NotAvailable
            return 0
```

A function lists its possible business failures before its statements. `fail NotAvailable` returns the failure immediately. A false `require` with an `otherwise` reason does the same. A call propagates its declared reasons unless handled. The compiler rejects missing declarations (BYG2015) and missing, duplicate or invented outcomes (BYG2016). To handle the call, cover `Success(value)` and each reason exactly once. An arm can propagate a reason with `fail`.

Arguments evaluate before the attempted call. Failures during argument evaluation propagate to the caller. Plain preconditions, arithmetic errors, bounds and postcondition failures cannot be caught as business failures. Postconditions run on success only.

Use `byg inspect effects remaining examples/availability.byg --json` to see the failure set. An unhandled reason reaching the program boundary produces BYG3011 in the CLI with a numeric status and an ErrorInfo detail. This is local execution. The bootstrap does not serve RPC requests. A standalone executable reports the reason via its exit code.

| Reason | Process exit | Canonical status |
| --- | --- | --- |
| InvalidInput | 65 | INVALID_ARGUMENT (3) |
| NotFound | 66 | NOT_FOUND (5) |
| AlreadyExists | 67 | ALREADY_EXISTS (6) |
| NotAvailable | 68 | FAILED_PRECONDITION (9) |
| ServiceUnavailable | 69 | UNAVAILABLE (14) |
| Conflict | 70 | ABORTED (10) |
| AlreadyCompleted | 71 | FAILED_PRECONDITION (9) |
| QuotaExceeded | 72 | RESOURCE_EXHAUSTED (8) |
| NotAuthorized | 73 | PERMISSION_DENIED (7) |
| NotAuthenticated | 74 | UNAUTHENTICATED (16) |

## Project and query behavior

In an empty directory run `byg init`. Review changes to `byg.toml` before updating `byg.lock` with `byg lock`. A standalone file works without either file. Optional tool pins use a declared version and an executable basename under `[tools.NAME]`. The lock records the SHA-256 digest of the first matching file on PATH. It does not execute the tool or independently verify its declared version. Pins are host-specific until cross-target resolution is implemented.

With a manifest, bare `check`, `inspect`, `lint`, `test`, `fmt` and `docs` scan the root and the `services`, `packages`, `api` and `contracts` trees. Each directory is one function namespace. Tests live beside their functions and start with `test_`. Foreign apps keep their own build tools. Discovered Protobuf contracts block verification with a specific finding or BYG5001 until all required evidence is available. Pass a directory to load its immediate Byg files as one unit. An explicit file in a manifest workspace includes its siblings for semantic analysis. A standalone file outside a workspace stays isolated. Select an executable directory with `byg build services/tickets` or `byg run services/tickets`. There is no dependency download or external client generation yet.

Use `byg inspect` with `symbol`, `callers`, `dependencies`, `effects` or `affected`, a function name and a file. Affected paths show which tests could observe an edit. Type results depend on the caller body and callee signatures. Passing pure interpreter tests additionally depend on transitive behavior. Positions and comments are excluded. Results are local to the compiler binary and lock inputs under `~/.cache/byg/bootstrap`. Set `BYG_NO_CACHE=1` for fresh verification. The local user owns this trust boundary.

`byg fmt` compares the parsed program before writing. `byg docs` generates Markdown under `.byg/docs` with declarations, module origins, runtime contract counts, typed failure codes, callers and affected tests. The dependency links describe possible calls. They do not prove execution or test coverage. Generated pages omit source paths and literal contents. Both accept `--check`. Run `byg explain BYG2021` to look up a diagnostic. The same guidance appears in `hint` on the JSON diagnostic. `file` names the source when available. Interpreter errors preserve the innermost known location. Native process failures currently carry no source location. The [JSON envelope](result.schema.json) uses one-based positions and zero when no position is available. Exit codes are 0 for success, 1 for rejection, 2 for usage, 3 for tool errors and 130 for handled cancellation. Run `byg --help` for current commands.

### Test a Get handler offline

Byg can bind an HTTP path to a unary Connect request using local Protobuf descriptors. The [ticket fixture](tests/fixtures/ticket_schema.rs) models a `Ticket` whose only field is its resource name. Run the complete example and its rejection cases from the repository root with `cargo test --locked --test conformance api::`.

For the fixture's schema, this is the whole handler in `handler.byg`. Byg supplies both records. `byg api request` exposes the generated declarations in `result.handler.records` and the expected function header in `result.handler.signature` with `--json`. A null handler means the wire request is available but the adapter cannot represent its types.

```byg
function get_ticket(request as GetTicketRequest) returns Ticket
    fails NotFound
    require request.name equals "tickets/seat-4" otherwise NotFound
    return Ticket(name is request.name)
```

With the schema under `contracts/`, run these commands from its parent directory.

```sh
byg api inspect contracts --json
byg api request contracts /v1/tickets/seat-4
byg api test contracts handler.byg /v1/tickets/seat-4 --json
byg api test contracts handler.byg /v1/tickets/seat-5 --json
byg api docs contracts
byg api docs contracts --check
```

The first test returns `tickets/seat-4`. The second exits 1 with BYG3011, status code 5 and reason `NOT_FOUND`. Both exercise the interpreter, native debug and native release. A disagreement yields BYG3010. The CLI uses temporary executables and the local object cache. Every invocation resolves the route and encodes the messages again. Use only trusted handler source and toolchains.

The [binding generator](../compiler/packages/bindings/get.byg) is written in Byg. The bootstrap interprets its templates against descriptor names and validated field kinds. The compiler rebuild test also compiles the generator, runs it and compiles the generated source together with the ticket handler. Rust still resolves descriptors, runs the checks and handles wire encoding.

The handler file stands alone and can use embedded standard modules. Name the function with `get` followed by each capital in the resource name lowercased and prefixed by an underscore. The adapter reserves `main`, `byg_frame`, `byg_boolean` and the standard number functions. It accepts a proto3 request with just a string `name` and a flat resource with implicit-presence `string`, `bool`, `int32` or `int64` fields in field-number order. The business function must be pure and return the requested resource name. BYG5004 reports unsupported shapes or mismatches. JSON uses strings for 64-bit integers. Get paths currently require lower-case label IDs and exclude query parameters and percent encoding.

`byg api docs` writes `contracts/.byg/docs/api.md` for this example. `--check` reports drift without writing. To compare versions, run `byg api changes previous/contracts contracts --json`. A change without a known break still needs review. `byg api check contracts --against previous/contracts` reports known incompatible changes as BYG5180. [Full API verification](../docs/API_CONFORMANCE.md) remains incomplete. These commands stay offline and cannot admit a service build.

### Verify a Get handler over local HTTP

Use the same schema and handler as above. Add `--loopback` to send three HTTP requests after the offline checks agree.

```sh
byg api test contracts handler.byg /v1/tickets/seat-4 --loopback
byg api test contracts handler.byg /v1/tickets/seat-5 --loopback --json
```

The first command reports the following line.

```text
Loopback HTTP/1.1 · rest 200 · connect-json 200 · connect-proto 200
```

Each request runs the optimized native handler again. Byg compares the REST GET and both unary Connect POST responses with the interpreter. It checks status, media type and the decoded resource or declared failure. The second command reports HTTP 404 in all three exchanges and still exits 1 because the handler returned `NotFound`. REST uses a numeric HTTP code and symbolic status. Connect returns JSON errors even for Protobuf requests.

With `--json`, read `result.transport.exchanges` on success or `diagnostics[0].transport.exchanges` for a verified handler failure. BYG5005 signals a disagreement. BYG9010 covers a failed exchange or timeout. The ten-second deadline covers the HTTP phase only.

The test opens a temporary listener on `127.0.0.1`, checks that both socket endpoints match its own client and closes the listener before handling requests. It uses Hyper on Tokio for HTTP/1.1, the pinned ConnectRPC crates for protocol detection and errors, and prost-reflect for Protobuf JSON. It cannot serve external clients or authorize a service build.

To check the handler without using Byg's client, run `cargo test --locked curl_observes` on macOS or Linux. The tests use curl over a private Unix socket and check status, media type, payload and error details against fixed expectations. They also take a first page from REST and use its token with both Connect encodings.

### Page through a collection

For a fixed collection, return the records in order. Save this example as `tickets.byg` alongside the ticket contract directory. Both operations use the same three tickets. Byg supplies the request and record types from Protobuf.

```byg
function list_tickets() returns Array of Ticket length 3
    first is Ticket(name is "tickets/seat-4")
    second is Ticket(name is "tickets/seat-5")
    third is Ticket(name is "tickets/seat-6")
    return [first, second, third]

function get_ticket(request as GetTicketRequest) returns Ticket
    fails NotFound
    for ticket in list_tickets()
        if ticket.name equals request.name
            return ticket
    fail NotFound
```

The generated List adapter calls `list_tickets()` once per request. Byg checks every resource name for uniqueness and collection membership before returning a page. Try `byg api test contracts tickets.byg /v1/tickets/seat-5 --loopback` to retrieve a single ticket.

For collections that can be empty or vary in size, replace `tickets.byg` with these two functions to test List. The adapter reads the count once and visits each zero-based index. It uses this indexed interface whenever either indexed function is present, so existing programs can keep their helper names.

```byg
function ticket_count() returns Integer
    return 3

function ticket_at(index as Integer) returns Ticket
    names is ["tickets/seat-4", "tickets/seat-5", "tickets/seat-6"]
    return Ticket(name is names[index])
```

The generated API reference includes the expected Byg signatures and the test provider's page limits. `byg api request` exposes the same limits in `result.handler.pagination` with `--json`. For List, `result.handler.arraySignatureExample` shows a one-row example. Set the length to the actual number of rows. A signature describes the contract expected by the compiler. It does not certify that a handler has been implemented or verified.

Ask for one ticket, then request up to two more with the token from the first page. The shell example uses jq to extract the token.

```sh
byg api request contracts '/v1/tickets?pageSize=1'
first=$(byg api test contracts tickets.byg '/v1/tickets?pageSize=1' --loopback --json)
token=$(printf '%s' "$first" | jq -er '.result.response.message.nextPageToken')
byg api test contracts tickets.byg "/v1/tickets?pageSize=2&pageToken=$token" --loopback
```

The first page contains `seat-4`. The second contains `seat-5` and `seat-6` and omits `nextPageToken`. An empty collection encodes as `{}`. Omit `--loopback` to stay offline. Changing the page size or token reuses eligible native objects.

- Use `pageSize` and `pageToken` at most once each. The bootstrap test policy follows the ticket fixture. Missing or zero size selects 50, and values above 1,000 select 1,000. Negative sizes and stale or unknown tokens produce `INVALID_ARGUMENT` and HTTP 400. Unsupported query syntax fails during binding with BYG5003.
- Treat the token as opaque. It identifies a position in the exact ordered result for this method, contract and collection. Changing a row, its position or the parent invalidates it. It grants no permissions.
- A nested collection passes `parent as Text` first to `list_tickets` or to both indexed functions. For example, `ticket_at(parent as Text, index as Integer)` must return a name under that parent. Use `byg api request` to see the signatures for a particular route.
- All provider functions must be pure. They can declare failures and share logic with a Get handler in the same file. The same flat field types and implicit presence rules apply as for Get. Additional request arguments and extra response fields are unsupported.

This test provider materializes the entire snapshot on every call, up to 1,024 rows within the interpreter and text limits. The Byg generator supplies the traversal and typed adapter. The Rust host checks resource identities, handles tokens and slices the page. A database provider will need its own pagination implementation.

### Compare checked source

`byg changes BEFORE AFTER` accepts two files or directories under the same selection rules as `check`. For example, `byg changes examples/loops.byg examples/sort.byg` prints Markdown. Add `--json` for the individual changes, declarations to review, input changes and affected tests. The command checks both snapshots and reports changes to definitions, signatures, layouts and bodies. It excludes comments, positions and literal contents from the report. A literal edit still counts as a body edit.

Affected definitions include transitive callers. The test list predicts which current tests depend on changed behavior. Run `byg test` to execute tests. The comparison uses the current compiler for both snapshots. It does not resolve Git revisions, verify wire compatibility, infer intent or certify a release.

### Preview an edit

Run `byg cache status` in a workspace or select one file or directory. The command performs semantic checks without publishing their results or executing tests. It shows which pure test results are reusable in the default interpreter mode. Native suites always run in full. An empty cache, evicted key or corrupted entry produces a miss.

`--json` includes `types.checked`, `types.reused`, `tests.wouldReuse` and `tests.wouldRun`. Each test that would run has a reason and a list of reachable definitions whose inputs differ from the last successful suite for this selection. Inputs include the definition itself, called signatures and referenced layouts. A missing comparison baseline yields `null`. The comparison is advisory. Only a matching pass for the entire transitive behavior authorizes reuse.

### What a native edit reuses

Debug `run` and `build` compile only functions reachable from `main`. Each has a separate object keyed by its definition, called signatures, referenced layouts, lock inputs, Byg executable and Clang driver plan. A body-only edit rebuilds that object. The caller can reuse its object while affected interpreter tests rerun. `--json` shows `result.codegen.compiled` and `result.codegen.reused`. The linker still runs on each build.

The local object cache checks for corruption. It requires a trusted home directory and toolchain. Clang identification uses its reported version and effective invocation, without hashing the entire toolchain. Use `BYG_NO_CACHE=1` after replacing a toolchain in place with an identical reported identity. Release builds optimize the whole reachable program together. The cache keeps that object under the transitive behavior of `main` and the release compiler profile. An edit outside that graph can reuse the object. A change to a reachable implementation invalidates the entire optimized object, including inlined callers. Every build still links against the current system libraries. Native differential tests always compile fresh modules. Verification still parses every input file.

### Reproduce the measurements

Run `cargo test --release --locked --test measure -- --ignored --nocapture` from a clean checkout. The fixture starts with an empty private cache, 500 functions and 500 tests. The program measures fresh process invocations with JSON output. Each warm check must reuse all definitions. Each distinct logic edit must recheck exactly one definition or rerun one affected test. The test measurement uses an independent edit and includes type checking. Timings exclude writing source files.

The `shared_pricing_package` fixture uses 32 services importing a 200-function pricing package and the standard number library. It measures 20 warm runs and edits one function. Exactly one service must rerun its test. The other 31 must reuse theirs.

The runtime fixture compiles an optimized integer sum and times the resulting executable separately, including process startup and output. Every run must print 50000005000000. Both measurements are synthetic. Record hardware, background load and the emitted JSON when comparing runs.
