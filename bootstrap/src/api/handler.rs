//! Exercise one unary Get in isolation. Only descriptor identifiers enter source.
//! The request itself always travels as data, including on a cache hit.
use super::{Report, TestMode, loopback, request};
use crate::cache::Cache;
use crate::interpreter::Interpreter;
use crate::model::{Diagnostic, Program, Result, Type};
use crate::{check, llvm, native, parser, workspace};
use protox::prost::Message;
use protox::prost_reflect::{DynamicMessage, Kind, MessageDescriptor, ReflectMessage, Value};
use serde_json::{Value as Json, json};
use std::fs;
use std::path::Path;

fn invalid(message: impl Into<String>) -> Diagnostic {
    Diagnostic::new("BYG5004", message)
}

// The Byg compiler package owns all source templates. The host resolves
// descriptors and restricts projection to the wire kinds we can round-trip.
struct Binding {
    name: String,
    records: String,
    frames: String,
    generator: Program,
}

impl Binding {
    fn new(input: &MessageDescriptor, output: &MessageDescriptor) -> Result<Self> {
        if input.fields().len() != 1 || input.fields().any(|f| f.supports_presence()) {
            return Err(invalid(
                "expected a Get request with just a proto3 string name",
            ));
        }
        if ![input.name(), output.name()]
            .into_iter()
            .all(parser::type_name)
        {
            return Err(invalid("expected PascalCase message names"));
        }
        let broken = || Diagnostic::new("BYG9007", "invalid embedded Get generator");
        let generator = parser::parse(include_str!("../../../compiler/packages/bindings/get.byg"))
            .map_err(|_| broken())?;
        check::analyze(&generator, &Cache::disabled()).map_err(|_| broken())?;
        let mut emit = Interpreter::new(&generator);
        let name = emit.generate_text("get_handler_name", &[output.name()])?;
        let mut fields = String::new();
        let mut frames = Vec::new();
        for field in output.fields() {
            let unsupported = || {
                invalid(format!(
                    "unsupported Get response field {}",
                    field.full_name()
                ))
            };
            if !parser::identifier(field.name()) || field.is_list() || field.supports_presence() {
                return Err(unsupported());
            }
            let ty = match field.kind() {
                Kind::String => "Text",
                Kind::Int32 | Kind::Int64 => "Integer",
                Kind::Bool => "Bool",
                _ => return Err(unsupported()),
            };
            let args = [field.name(), ty];
            fields.push_str(&emit.generate_text("get_field", &args)?);
            frames.push(emit.generate_text("get_frame", &args)?);
        }
        let records = emit.generate_text("get_records", &[input.name(), output.name(), &fields])?;
        Ok(Self {
            name,
            records,
            frames: frames.join(", "),
            generator,
        })
    }

    fn signature(&self, input: &MessageDescriptor, output: &MessageDescriptor) -> String {
        format!(
            "function {}(request as {}) returns {}",
            self.name,
            input.name(),
            output.name()
        )
    }
}

pub(super) fn preview(input: &MessageDescriptor, output: &MessageDescriptor) -> Result<Json> {
    match Binding::new(input, output) {
        Ok(binding) => {
            Ok(json!({"records":binding.records,"signature":binding.signature(input,output)}))
        }
        Err(error) if error.id == "BYG5004" => Ok(Json::Null),
        Err(error) => Err(error),
    }
}

pub(super) fn program(
    file: &Path,
    input: &MessageDescriptor,
    output: &MessageDescriptor,
) -> std::result::Result<Program, Vec<Diagnostic>> {
    if file.is_symlink() || !file.is_file() {
        return Err(vec![invalid("expected a regular handler file")]);
    }
    let mut source = fs::read_to_string(file).map_err(|e| vec![Diagnostic::from(e)])?;
    let parsed = parser::parse(&source).map_err(|mut errors| {
        for error in &mut errors {
            error.file = Some(file.to_owned());
        }
        errors
    })?;
    let binding = Binding::new(input, output).map_err(|error| vec![error])?;
    let signature = || {
        vec![invalid(format!(
            "expected a pure {}",
            binding.signature(input, output)
        ))]
    };
    let f = parsed.functions.get(&binding.name).ok_or_else(signature)?;
    if !matches!(f.params.as_slice(), [(_,Type::Record(n))] if n==input.name())
        || f.result != Type::Record(output.name().into())
        || f.needs_clock
    {
        return Err(signature());
    }
    let failures = f
        .fails
        .iter()
        .map(|f| format!("{f:?}"))
        .collect::<Vec<_>>()
        .join(", ");
    source.push('\n');
    source.push_str(&binding.records);
    let entry = Interpreter::new(&binding.generator)
        .generate_text(
            "get_entry",
            &[input.name(), &binding.name, &failures, &binding.frames],
        )
        .map_err(|e| vec![e])?;
    source.push_str(&entry);
    let mut p = parser::parse(&source)?;
    for key in p.records.keys().chain(p.functions.keys()) {
        p.origins.insert(key.clone(), file.into());
    }
    p.imports.insert("standard.numbers".into());
    p.resolve_modules(
        &mut crate::modules::Modules::new(&workspace::Verified::default()),
        &[file.to_owned()],
        |_| Err(vec![invalid("only standard modules are available")]),
    )?;
    Ok(p)
}

struct Run {
    reference: Result<Json>,
    builds: Vec<Json>,
    directory: tempfile::TempDir,
}

fn execute(p: &Program, graph: &check::Graph, cache: &Cache, name: &str) -> Result<Run> {
    let args = [name.to_owned()];
    let reference = match Interpreter::new(p).main_value(&args) {
        Err(error) if error.failure.is_none() => return Err(error),
        outcome => outcome,
    };
    let mut builds = Vec::new();
    let tmp = tempfile::tempdir()?;
    for opt in ["-O0", "-O3"] {
        let exe = tmp.path().join(format!("handler{opt}"));
        let codegen = native::build(p, graph, cache, &exe, opt)?;
        builds.push(json!({"profile":opt,"codegen":codegen}));
        match (&reference, llvm::execute(&exe, &Type::Text, &args)) {
            (Ok(expected), Ok(actual)) if *expected == actual => (),
            (Err(expected), Err(actual)) if expected.failure == actual.failure => (),
            (_, Err(error)) if error.id.starts_with("BYG9") => return Err(error),
            _ => {
                return Err(Diagnostic::new(
                    "BYG3010",
                    format!("Get handler disagrees with interpreter at {opt}"),
                ));
            }
        }
    }
    Ok(Run {
        reference,
        builds,
        directory: tmp,
    })
}

pub(super) fn decode(
    output: &MessageDescriptor,
    mut frames: &str,
    name: &str,
) -> Result<DynamicMessage> {
    let malformed = || invalid("invalid response from generated Get adapter");
    let mut message = DynamicMessage::new(output.clone());
    for field in output.fields() {
        let (size, rest) = frames.split_once(':').ok_or_else(malformed)?;
        let (text, tail) = rest
            .split_at_checked(size.parse().map_err(|_| malformed())?)
            .ok_or_else(malformed)?;
        frames = tail;
        let value = match field.kind() {
            Kind::String => Value::String(text.into()),
            Kind::Bool => Value::Bool(text.parse().map_err(|_| malformed())?),
            Kind::Int32 => Value::I32(
                text.parse()
                    .map_err(|_| invalid(format!("{} exceeds int32 range", field.full_name())))?,
            ),
            Kind::Int64 => Value::I64(text.parse().map_err(|_| malformed())?),
            _ => return Err(malformed()),
        };
        // A decoded proto3 response omits implicit defaults. Keep the
        // reference message in the same form for both JSON and binary.
        if !field.supports_presence() && value.is_default_for_field(&field) {
            continue;
        }
        message
            .try_set_field(&field, value)
            .map_err(|_| malformed())?;
    }
    if !frames.is_empty() {
        return Err(malformed());
    }
    if super::string(&message, "name") != name {
        return Err(invalid("Get returned a different resource name"));
    }
    Ok(message)
}

pub(super) fn test(
    report: &Report,
    file: &Path,
    path: &str,
    mode: TestMode,
) -> std::result::Result<Json, Vec<Diagnostic>> {
    let (rpc, request) = request::bind(report, path).map_err(|e| vec![e])?;
    let input = request.descriptor();
    let bytes = request.encode_to_vec();
    let decoded = DynamicMessage::decode(input.clone(), bytes.as_slice())
        .map_err(|_| vec![invalid("invalid Get request")])?;
    let name = super::string(&decoded, "name");
    let output = report
        .pool
        .get_message_by_name(&rpc.output)
        .ok_or_else(|| vec![invalid("missing response descriptor")])?;
    let p = program(file, &input, &output)?;
    // The graph fingerprints the generated records and adapter. The dynamic
    // wire codec and route selection run fresh against the complete schema.
    // Unrelated descriptor edits must not invalidate compiled functions.
    let cache = Cache::new("offline-get-v1".to_owned());
    let graph = check::analyze(&p, &cache)?;
    let run = execute(&p, &graph, &cache, &name).map_err(|e| vec![e])?;
    let outcome = run
        .reference
        .and_then(|value| decode(&output, value.as_str().unwrap_or_default(), &name));
    let outcome = match outcome {
        Err(error) if error.failure.is_none() => return Err(vec![error]),
        other => other,
    };
    let transport = if mode == TestMode::Loopback {
        let case = loopback::Case {
            report,
            rpc,
            path,
            input: &decoded,
            output: &output,
            executable: &run.directory.path().join("handler-O3"),
        };
        Some(case.verify(&outcome).map_err(|e| vec![e])?)
    } else {
        None
    };
    let message = match outcome {
        Ok(value) => value,
        Err(mut error) => {
            error.transport = transport.map(Box::new);
            return Err(vec![error]);
        }
    };
    let mut result = json!({
        "conformance":report.conformance,"descriptorSha256":report.descriptor_sha256,
        "method":rpc.name,"connectPath":rpc.connect_path,"requestBodyHex":request::hex(&bytes),
        "response":{"type":output.full_name(),"message":message,"bodyHex":request::hex(&message.encode_to_vec())},
        "native":run.builds
    });
    if let Some(evidence) = transport {
        result["transport"] = evidence;
    }
    Ok(result)
}
