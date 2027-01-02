//! Exercise a unary resource read in isolation. Only descriptor identifiers enter source.
//! The request itself always travels as data, including on a cache hit.
use super::{Report, TestMode, list, loopback, request};
use crate::cache::Cache;
use crate::failure::Failure;
use crate::interpreter::Interpreter;
use crate::model::Access;
use crate::model::{Diagnostic, Program, Result, Type};
use crate::{check, llvm, native, parser, workspace};
use protox::prost::Message;
use protox::prost_reflect::{DynamicMessage, Kind, MessageDescriptor, ReflectMessage, Value};
use serde_json::{Value as Json, json};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

pub(super) fn invalid(message: impl Into<String>) -> Diagnostic {
    Diagnostic::new("BYG5004", message)
}

// The Byg compiler package owns all source templates. The host resolves
// descriptors and restricts projection to the wire kinds we can round-trip.
struct Binding {
    name: String,
    records: String,
    frames: String,
    list: Option<Provider>,
}

struct Provider {
    stem: String,
    collection: String,
    nested: bool,
    item: String,
}

impl Provider {
    fn signature(&self) -> String {
        let (scope, prefix) = if self.nested {
            ("parent as Text", "parent as Text, ")
        } else {
            ("", "")
        };
        format!(
            "function {}_count({scope}) returns Integer\nfunction {}_at({prefix}index as Integer) returns {}",
            self.stem, self.stem, self.item
        )
    }

    fn array_example(&self) -> String {
        let scope = if self.nested { "parent as Text" } else { "" };
        format!(
            "function {}({scope}) returns Array of {} length 1",
            self.collection, self.item
        )
    }

    fn validate(&self, parsed: &Program) -> Result<(BTreeSet<Failure>, Option<usize>)> {
        let mut failures = BTreeSet::from([Failure::InvalidInput]);
        let mut params = Vec::new();
        if self.nested {
            params.push(Type::Text);
        }
        let error = || {
            invalid(format!(
                "expected pure List functions\n{}\nor a fixed array, for example\n{}",
                self.signature(),
                self.array_example()
            ))
        };
        let count = format!("{}_count", self.stem);
        let at = format!("{}_at", self.stem);
        let item = Type::Record(self.item.clone());
        let provider = |name: &str, inputs: &[Type]| {
            parsed
                .functions
                .get(name)
                .filter(|f| {
                    !f.has_effects()
                        && f.access.values().all(|a| *a == Access::Read)
                        && f.params.iter().map(|(_, ty)| ty).eq(inputs)
                })
                .ok_or_else(error)
        };
        // Existing indexed providers can already have a helper named list_tickets.
        // Keep their entry points stable, including when that helper returns an array.
        if !parsed.functions.contains_key(&count) && !parsed.functions.contains_key(&at) {
            let f = provider(&self.collection, &params)?;
            let Type::Array(element, length) = &f.result else {
                return Err(error());
            };
            if **element != item || *length > list::PAGINATION.max_snapshot_size {
                return Err(error());
            }
            failures.extend(&f.fails);
            return Ok((failures, Some(*length)));
        }
        for (name, result) in [(count, Type::Integer), (at, item)] {
            let f = provider(&name, &params)?;
            if f.result != result {
                return Err(error());
            }
            failures.extend(&f.fails);
            params.push(Type::Integer);
        }
        Ok((failures, None))
    }
}

pub(super) fn generator() -> Result<Program> {
    let broken = || Diagnostic::new("BYG9007", "invalid embedded binding generator");
    let generator = parser::parse(include_str!("../../../compiler/packages/bindings/get.byg"))
        .map_err(|_| broken())?;
    check::analyze(&generator, &Cache::disabled()).map_err(|_| broken())?;
    Ok(generator)
}

impl Binding {
    fn resolve(
        generator: &Program,
        report: &Report,
        rpc: &super::Method,
        input: &MessageDescriptor,
        output: &MessageDescriptor,
    ) -> Result<Self> {
        if !rpc.is_list() {
            return Self::new(generator, input, output);
        }
        let (get, item) = list::descriptors(report, rpc, input, output)?;
        let mut binding = Self::new(generator, &get, &item)?;
        let stem = binding
            .name
            .strip_prefix("get_")
            .ok_or_else(|| invalid("invalid resource name"))?;
        binding.list = Some(Provider {
            stem: stem.into(),
            collection: Interpreter::new(generator).generate_text(
                "handler_name",
                &[
                    "list",
                    rpc.name
                        .rsplit('.')
                        .next()
                        .and_then(|n| n.strip_prefix("List"))
                        .ok_or_else(request::invalid)?,
                ],
            )?,
            nested: input.get_field_by_name("parent").is_some(),
            item: item.name().into(),
        });
        Ok(binding)
    }

    fn new(
        generator: &Program,
        input: &MessageDescriptor,
        output: &MessageDescriptor,
    ) -> Result<Self> {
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
        let mut emit = Interpreter::new(generator);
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
            list: None,
        })
    }

    fn signature(&self, input: &MessageDescriptor, output: &MessageDescriptor) -> String {
        if let Some(provider) = &self.list {
            return provider.signature();
        }
        format!(
            "function {}(request as {}) returns {}",
            self.name,
            input.name(),
            output.name()
        )
    }
}

#[derive(serde::Serialize)]
pub(super) struct Preview {
    records: String,
    pub signature: String,
    #[serde(
        rename = "arraySignatureExample",
        skip_serializing_if = "Option::is_none"
    )]
    pub array_example: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pagination: Option<list::Pagination>,
}

pub(super) fn preview(
    generator: &Program,
    report: &Report,
    rpc: &super::Method,
) -> Result<Option<Preview>> {
    let input = report
        .pool
        .get_message_by_name(&rpc.input)
        .ok_or_else(request::invalid)?;
    let output = report
        .pool
        .get_message_by_name(&rpc.output)
        .ok_or_else(request::invalid)?;
    match Binding::resolve(generator, report, rpc, &input, &output) {
        Ok(binding) => Ok(Some(Preview {
            signature: binding.signature(&input, &output),
            array_example: binding.list.as_ref().map(Provider::array_example),
            records: binding.records,
            pagination: rpc.is_list().then_some(list::PAGINATION),
        })),
        Err(error) if error.id == "BYG5004" => Ok(None),
        Err(error) => Err(error),
    }
}

pub(super) fn program(
    report: &Report,
    rpc: &super::Method,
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
    if let Some(binding) = &parsed.admission {
        let mut error =
            invalid("an admission entry point cannot serve as a read handler").at(binding.line, 1);
        error.file = Some(file.into());
        return Err(vec![error]);
    }
    let templates = generator().map_err(|error| vec![error])?;
    let binding =
        Binding::resolve(&templates, report, rpc, input, output).map_err(|error| vec![error])?;
    let (declared, array_len) = if let Some(provider) = &binding.list {
        provider.validate(&parsed).map_err(|e| vec![e])?
    } else {
        let signature = || {
            vec![invalid(format!(
                "expected a pure {}",
                binding.signature(input, output)
            ))]
        };
        let f = parsed.functions.get(&binding.name).ok_or_else(signature)?;
        if !matches!(f.params.as_slice(), [(_,Type::Record(n))] if n==input.name())
            || f.result != Type::Record(output.name().into())
            || f.has_effects()
        {
            return Err(signature());
        }
        (f.fails.clone(), None)
    };
    let failures = declared
        .iter()
        .map(|f| format!("{f:?}"))
        .collect::<Vec<_>>()
        .join(", ");
    source.push('\n');
    source.push_str(&binding.records);
    let mut generator = Interpreter::new(&templates);
    let entry = if let Some(provider) = &binding.list {
        let scope = if provider.nested { "parent" } else { "root" };
        generator.generate_text(
            "list_entry",
            &[
                &provider.stem,
                scope,
                &failures,
                &binding.frames,
                &array_len
                    .unwrap_or(list::PAGINATION.max_snapshot_size)
                    .to_string(),
                if array_len.is_some() {
                    &provider.collection
                } else {
                    ""
                },
            ],
        )
    } else {
        generator.generate_text(
            "get_entry",
            &[input.name(), &binding.name, &failures, &binding.frames],
        )
    }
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

fn execute(p: &Program, graph: &check::Graph, cache: &Cache, args: &[String]) -> Result<Run> {
    let reference = match Interpreter::new(p).main_value(args) {
        Err(error) if error.failure.is_none() => return Err(error),
        outcome => outcome,
    };
    let mut builds = Vec::new();
    let tmp = tempfile::tempdir()?;
    for opt in ["-O0", "-O3"] {
        let exe = tmp.path().join(format!("handler{opt}"));
        let codegen = native::build(p, graph, cache, &exe, opt)?;
        builds.push(json!({"profile":opt,"codegen":codegen}));
        match (&reference, llvm::execute(&exe, &Type::Text, args)) {
            (Ok(expected), Ok(actual)) if *expected == actual => (),
            (Err(expected), Err(actual)) if expected.failure == actual.failure => (),
            (_, Err(error)) if error.id.starts_with("BYG9") => return Err(error),
            _ => {
                return Err(Diagnostic::new(
                    "BYG3010",
                    format!("handler disagrees with interpreter at {opt}"),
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

pub(super) fn verify_admission(
    p: &Program,
    graph: &check::Graph,
    plan: &crate::admission::Plan,
    cache: &Cache,
) -> Result<Vec<Json>> {
    let run = execute(p, graph, cache, &[])?;
    let rows = plan
        .decisions
        .iter()
        .map(|row| format!("{},{},{}", row.used, row.request, row.action))
        .collect::<Vec<_>>()
        .join("\n");
    if run.reference? != rows {
        return Err(Diagnostic::new(
            "BYG3010",
            "admission program disagrees with checked decisions",
        ));
    }
    Ok(run.builds)
}

pub(super) fn decode_row(output: &MessageDescriptor, frames: &mut &str) -> Result<DynamicMessage> {
    let malformed = || invalid("invalid response from generated resource adapter");
    let mut message = DynamicMessage::new(output.clone());
    for field in output.fields() {
        let (size, rest) = frames.split_once(':').ok_or_else(malformed)?;
        let (text, tail) = rest
            .split_at_checked(size.parse().map_err(|_| malformed())?)
            .ok_or_else(malformed)?;
        *frames = tail;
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
    Ok(message)
}

pub(super) enum Call {
    Get(String),
    List(list::Page),
}

impl Call {
    pub fn new(
        report: &Report,
        rpc: &super::Method,
        path: &str,
        input: &DynamicMessage,
    ) -> Result<Self> {
        if rpc.is_list() {
            Ok(Self::List(list::Page::new(report, rpc, path, input)?))
        } else {
            Ok(Self::Get(super::string(input, "name")))
        }
    }

    pub fn args(&self) -> Vec<String> {
        match self {
            Self::Get(name) => vec![name.clone()],
            Self::List(page) => page.args(),
        }
    }

    pub fn decode(&self, output: &MessageDescriptor, mut frames: &str) -> Result<DynamicMessage> {
        match self {
            Self::Get(name) => {
                let message = decode_row(output, &mut frames)?;
                if !frames.is_empty() || super::string(&message, "name") != *name {
                    return Err(invalid(
                        "Get returned a different resource name or trailing data",
                    ));
                }
                Ok(message)
            }
            Self::List(page) => page.decode(output, frames),
        }
    }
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
        .map_err(|_| vec![invalid("invalid resource request")])?;
    let call = Call::new(report, rpc, path, &decoded).map_err(|e| vec![e])?;
    let output = report
        .pool
        .get_message_by_name(&rpc.output)
        .ok_or_else(|| vec![invalid("missing response descriptor")])?;
    let p = program(report, rpc, file, &input, &output)?;
    // The graph fingerprints the generated records and adapter. The dynamic
    // wire codec and route selection run fresh against the complete schema.
    // Unrelated descriptor edits must not invalidate compiled functions.
    let cache = Cache::new(
        if rpc.is_list() {
            "offline-list-v1"
        } else {
            "offline-get-v1"
        }
        .to_owned(),
    );
    let graph = check::analyze(&p, &cache)?;
    let run = execute(&p, &graph, &cache, &call.args()).map_err(|e| vec![e])?;
    let outcome = run.reference.and_then(|value| {
        let frames = value
            .as_str()
            .ok_or_else(|| invalid("expected a framed response"))?;
        call.decode(&output, frames)
    });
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
