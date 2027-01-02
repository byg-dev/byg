//! The terminal, JSON diagnostics and explain command share the same guidance.
pub fn guidance(id: &str) -> Option<&'static str> {
    Some(match id {
        "BYG0001" => {
            "Check the command and flags with byg --help. Pass program arguments after --."
        }
        "BYG1001" => {
            "Check for tabs or unsupported punctuation. Indent each level with four spaces."
        }
        "BYG1002" => {
            "Split a long expression into bindings or move a deeply nested block into a function."
        }
        "BYG1003" => {
            "Check the indicated token, type, separator and indentation against the grammar."
        }
        "BYG1004" => {
            "Give each declaration a unique name within the directory and its imported modules."
        }
        "BYG1005" => "Declare at least one function, record or variant in the source file.",
        "BYG1006" => "Close the text literal on the same line and escape embedded quotes.",
        "BYG1007" => "Put ensure clauses above executable statements at function scope.",
        "BYG1008" => "Use a dotted module name once per file, after the optional module header.",
        "BYG2001" => {
            "Check the binding, field or argument type. Use byg inspect symbol to read a declaration."
        }
        "BYG2002" => {
            "Use Text parameters for main. Test functions take no arguments and return Bool."
        }
        "BYG2004" => "Choose a fresh local name. To update a variable, use set.",
        "BYG2005" => {
            "Match the declared type. Conditions require Bool and array indexes require Integer."
        }
        "BYG2006" => {
            "Remove call cycles and keep call chains within the bootstrap depth limit of 64."
        }
        "BYG2007" => "Define main in the executable directory or select a different source.",
        "BYG2008" => "Use byg inspect to find a declared symbol in this unit.",
        "BYG2010" => "Declare the missing type in this directory and check the capitalization.",
        "BYG2011" => {
            "Remove recursive fields. Keep record layouts within 32 levels and each record or array within 1024 scalar fields."
        }
        "BYG2012" => "Use variable for a mutable local or change for a mutable parameter.",
        "BYG2013" => "Reserve result for the return value in ensure clauses.",
        "BYG2014" => "Cover each variant case exactly once and bind only payloads.",
        "BYG2015" => {
            "Handle every outcome with match attempt or add the reason to the caller's fails clause."
        }
        "BYG2016" => "Match a fallible call with Success(value) and one arm per declared failure.",
        "BYG2017" => {
            "Use standard.numbers, standard.resources, standard.text, standard.utf8 or an existing packages.NAME directory in the locked workspace."
        }
        "BYG2020" => {
            "Check ownership on every path. Reassign a consumed variable before reading it again."
        }
        "BYG2021" => {
            "Read the needed value in a separate statement before granting exclusive access."
        }
        "BYG2022" => {
            "Match change and take at the call site with the parameter modes in the signature."
        }
        "BYG2024" => "Remove the circular import or move shared code into a lower-level package.",
        "BYG2025" => {
            "Import the defining package directly. Keep main and test_ functions local to their own directory."
        }
        "BYG2026" => {
            "Declare needs input on every caller, or needs clock, input for both. Capture the input outside contracts."
        }
        "BYG3009" => {
            "Supply up to 1 MiB of UTF-8 text without NUL bytes on standard input and close the stream."
        }
        "BYG2023" => {
            "Declare needs clock on every caller. Pass a captured timestamp to pure calculations and contracts."
        }
        "BYG3012" => {
            "Limit list growth to 8 MiB per program or test. Appending to an older snapshot copies its prefix."
        }
        "BYG3008" => {
            "Limit joined text to 8 MiB including one terminator per join. Combine fragments in one call."
        }
        "BYG3007" => "Check whether the system clock can supply a timestamp since the Unix epoch.",
        "BYG3001" => "Check the arguments against the function's require clauses.",
        "BYG3002" => {
            "Check signed 64-bit bounds, division by zero and the minimum integer divided by minus one."
        }
        "BYG3003" => {
            "The named test returned false. Inspect its inputs and the functions it calls."
        }
        "BYG3004" => {
            "Add a function named test_example() returning Bool or select a directory with tests."
        }
        "BYG3005" => {
            "Use a zero-based index below the length. Slice ends may equal the byte length and must lie on UTF-8 boundaries."
        }
        "BYG3006" => "Check every successful return path against the function's ensure clauses.",
        "BYG3010" => {
            "Compare the interpreter and native results on a reduced example and report the compiler version."
        }
        "BYG3011" => {
            "Inspect status.details for the business reason. Handle that outcome with match attempt."
        }
        "BYG4001" => {
            "Check the project name and version and the shape of the tools table in byg.toml."
        }
        "BYG4002" => {
            "Review changed manifest and tool inputs, then regenerate byg.lock with byg lock."
        }
        "BYG4003" => "Use an empty project directory. byg init preserves existing files.",
        "BYG4004" => "Use a regular output path inside the project, without symbolic links.",
        "BYG4005" => {
            "Regenerate the indicated output with the matching command and run --check again."
        }
        "BYG4006" => {
            "Verify tool names, versions and executable basenames. Check the executable is on PATH."
        }
        "BYG4007" => "Check for nested manifests, symbolic links or non-regular workspace inputs.",
        "BYG4008" => {
            "Select a directory with Byg files. Workspace discovery checks the root, services, packages, api and contracts."
        }
        "BYG5001" => {
            "This bootstrap cannot establish Protobuf and AIP conformance. API verification remains blocked."
        }
        "BYG5002" => {
            "Select a directory of regular Protobuf files and resolve every import relative to that directory."
        }
        "BYG5003" => {
            "Use a unique Get or List path with lower-case resource IDs. List accepts pageSize and pageToken once each."
        }
        "BYG5004" => {
            "Check the pure Get or List functions against the signatures shown by byg api request. Return unique resource names in the requested collection."
        }
        "BYG5005" => {
            "Compare the HTTP status, message and ErrorInfo with the reference result. Check the request binding and field types."
        }
        "BYG5006" => {
            "Use POST /v1/tickets/a:admit with --body '{}'. Supply only optional requestId (UUIDv4) and validateOnly (boolean)."
        }
        "BYG5136" => {
            "Use a unary Admit method with the matching resource name, POST :admit, body * and an admission timestamp response (AIP-136)."
        }
        "BYG5155" => {
            "Declare an optional request_id string with (google.api.field_info).format = UUID4 (AIP-155, AIP-202)."
        }
        "BYG5163" => {
            "Declare an optional boolean validate_only for admission validation (AIP-163)."
        }
        "BYG9011" => "Check output permissions and available space, then retry the command.",
        "BYG9012" => {
            "Run as an ordinary user on macOS or Linux. Set BYG_PG_BIN to an absolute directory containing initdb, postgres and pg_ctl. Only a fresh private cluster is supported."
        }
        "BYG9010" => {
            "Check that local TCP sockets are available and the native test can finish within the time limit."
        }
        "BYG5122" => "Use a string name with IDENTIFIER on the resource (AIP-122).",
        "BYG5123" => "Check the resource type, singular, plural and patterns against AIP-123.",
        "BYG5127" => {
            "Specify google.api.http with the prescribed verb and a resource-oriented URI (AIP-127)."
        }
        "BYG5131" => {
            "Use a unary Get returning its resource. Bind the required name in the path and method signature (AIP-131)."
        }
        "BYG5132" => {
            "Match List to the resource collection, request, response and parent binding (AIP-132)."
        }
        "BYG5158" => {
            "Provide optional page_size and page_token and return repeated resources and next_page_token (AIP-158)."
        }
        "BYG5180" => {
            "Preserve the published API in this major version. Review the migration under AIP-180."
        }
        "BYG5185" => "Match the package version and the first URI segment (AIP-185).",
        "BYG5203" => {
            "Annotate the Get request name with google.api.field_behavior = REQUIRED (AIP-203)."
        }
        "BYG6001" => {
            "Declare one admission per entry point, for example 'admit Ticket from tickets once using decide'. Use a single-word resource and its plural collection."
        }
        "BYG6002" => {
            "Use a pure function taking Bool and Request by read and returning Admission. Declare its typed failures. Byg supplies Request, Admission, outcome, admission_rows and main."
        }
        "BYG6003" => {
            "Admit only a fresh unused resource. Replay only the original request for a used resource. Reject changed intent and inconsistent history."
        }
        "BYG6004" => {
            "Match the resource and collection in the admit declaration to the custom method and its HTTP path."
        }
        "BYG9001" => "Check that the requested file or directory exists and is accessible.",
        "BYG9002" => {
            "Check for nonterminating loops and reduce the evaluation depth or number of steps."
        }
        "BYG9003" => "Verify that Clang is installed on PATH and inspect the LLVM compiler output.",
        "BYG9004" => "Run the executable directly and compare its output with byg interpret.",
        "BYG9005" => {
            "The tool could not install its cancellation handler. Check the process environment."
        }
        "BYG9006" => "The command was cancelled. Rerun it to obtain a complete result.",
        "BYG9007" => {
            "The embedded compiler or runtime failed validation. Rebuild from a verified checkout."
        }
        "BYG9008" => {
            "The formatter could not preserve the program. Keep the original file and report the example."
        }
        "BYG9009" => {
            "A checked function completed without returning. Report a reduced compiler example."
        }
        _ => return None,
    })
}
