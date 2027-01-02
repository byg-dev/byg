mod admission;
mod api;
mod cache;
mod changes;
mod check;
mod cli;
mod doctor;
mod documentation;
mod explain;
mod failure;
mod interpreter;
mod llvm;
mod model;
mod modules;
mod native;
mod ownership;
mod parser;
mod precedence;
mod status;
mod workspace;

use model::Diagnostic;
use serde_json::json;
use std::io::{self, Write};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};

const TEXT_REGION_BYTES: usize = 8 * 1024 * 1024;
const TEST_EPOCH: i64 = 1_700_000_000;

static CANCELLED: AtomicBool = AtomicBool::new(false);
fn cancelled() -> bool {
    CANCELLED.load(Ordering::Relaxed)
}

fn main() -> ExitCode {
    let mut invalid = false;
    let args: Vec<_> = std::env::args_os()
        .skip(1)
        .map(|s| {
            s.into_string().unwrap_or_else(|_| {
                invalid = true;
                String::new()
            })
        })
        .collect();
    let machine = args
        .iter()
        .take_while(|a| *a != "--")
        .any(|a| a == "--json");
    let command = args
        .iter()
        .find(|a| !a.starts_with('-'))
        .map_or("help", String::as_str);
    let result = ctrlc::set_handler(|| CANCELLED.store(true, Ordering::Relaxed))
        .map_err(|e| vec![Diagnostic::new("BYG9005", e.to_string())])
        .and_then(|()| precedence::initialize())
        .and_then(|()| {
            if invalid {
                Err(vec![Diagnostic::new(
                    "BYG0001",
                    "arguments must be valid UTF-8",
                )])
            } else {
                cli::run(&args)
            }
        });
    let (status, errors, data) = match result {
        _ if cancelled() => (
            130,
            vec![Diagnostic::new("BYG9006", "cancelled")],
            json!(null),
        ),
        Ok(data) => (0, vec![], data),
        Err(errors) => {
            let code = if errors.iter().any(|e| e.id.starts_with("BYG9")) {
                3
            } else if errors.iter().any(|e| e.id == "BYG0001") {
                2
            } else {
                1
            };
            (code, errors, json!(null))
        }
    };
    let report = |out: &mut dyn Write| render(out, machine, command, status, &errors, &data);
    let output = if machine || status == 0 {
        report(&mut io::stdout().lock())
    } else {
        report(&mut io::stderr().lock())
    };
    // A downstream consumer such as head may finish before the report does.
    if let Err(error) = output
        && error.kind() != io::ErrorKind::BrokenPipe
    {
        let _ = writeln!(
            io::stderr().lock(),
            "BYG9011  Cannot write command output. {error}"
        );
        return ExitCode::from(3);
    }
    ExitCode::from(status)
}

fn render(
    out: &mut dyn Write,
    machine: bool,
    command: &str,
    status: u8,
    errors: &[Diagnostic],
    data: &serde_json::Value,
) -> io::Result<()> {
    if machine {
        writeln!(
            out,
            "{}",
            json!({"schemaVersion":1,"command":command,"scope":"bootstrap","exitCode":status,"ok":status==0,"diagnostics":errors,"result":data})
        )
    } else if status != 0 {
        for e in errors {
            let file = e
                .file
                .as_ref()
                .map(|p| format!("{}:", p.display()))
                .unwrap_or_default();
            writeln!(
                out,
                "{} at {file}{}:{}  {}",
                e.id, e.line, e.column, e.message
            )?;
            if let Some(summary) = e.transport.as_deref().and_then(api::transport_summary) {
                writeln!(out, "  {summary}")?;
            }
            if let Some(hint) = e.hint {
                writeln!(out, "  {hint}")?;
            }
        }
        Ok(())
    } else if let Some(text) = data.get("text").and_then(|v| v.as_str()) {
        writeln!(out, "{text}")
    } else if command == "api"
        && let Some(text) = api::render(data)
    {
        writeln!(out, "{text}")
    } else if let Some(value) = data.get("value") {
        if let Some(text) = value.as_str() {
            writeln!(out, "{text}")
        } else {
            writeln!(out, "{value}")
        }
    } else if command == "check" {
        writeln!(
            out,
            "Checked {} functions · {} reused",
            data["checked"].as_array().map_or(0, Vec::len),
            data["reused"].as_array().map_or(0, Vec::len)
        )
    } else {
        writeln!(out, "{data:#}")
    }
}
