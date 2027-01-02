//! Present the same descriptor results to people without requiring a JSON reader.
use serde_json::Value;
use std::fmt::Write as _;

pub(crate) fn transport_summary(data: &Value) -> Option<String> {
    let mut line = format!("Loopback {}", data["version"].as_str()?);
    for exchange in data["exchanges"].as_array()? {
        write!(
            line,
            " · {} {}",
            exchange["protocol"].as_str()?,
            exchange["httpStatus"].as_u64()?
        )
        .ok()?;
        if let Some(action) = exchange["action"].as_str() {
            write!(line, " {action}").ok()?;
        }
    }
    Some(line)
}

pub(crate) fn render(data: &Value) -> Option<String> {
    let mut text = String::new();
    if let Some(methods) = data["methods"].as_array() {
        let files = data["files"].as_array()?.len();
        let messages = data["messages"].as_array()?.len();
        writeln!(
            text,
            "Files {files} · Messages {messages} · Methods {}",
            methods.len()
        )
        .ok()?;
        for method in methods {
            writeln!(
                text,
                "\n{} → {}",
                method["input"].as_str()?,
                method["output"].as_str()?
            )
            .ok()?;
            writeln!(text, "  Connect  {}", method["connectPath"].as_str()?).ok()?;
            for binding in method["http"].as_array()? {
                writeln!(
                    text,
                    "  {}  {}",
                    binding["method"].as_str()?,
                    super::inline(binding["path"].as_str()?)
                )
                .ok()?;
            }
        }
    } else if let Some(changes) = data["changes"].as_array() {
        writeln!(text, "Contract changes · {}", changes.len()).ok()?;
        for change in changes {
            let label = if change["breaking"].as_bool()? {
                "Breaking"
            } else {
                "Review"
            };
            writeln!(
                text,
                "  {label}  {} · {}",
                super::inline(change["name"].as_str()?),
                change["aspect"].as_str()?
            )
            .ok()?;
        }
    } else if let Some(connect) = data.get("connect") {
        writeln!(
            text,
            "{:<6}{}\nPOST  {}\n\n{} · application/proto\n{}",
            data["http"]["method"].as_str()?,
            data["http"]["path"].as_str()?,
            connect["path"].as_str()?,
            data["input"].as_str()?,
            connect["bodyHex"].as_str()?
        )
        .ok()?;
        if let Some(body) = data["http"].get("body") {
            let live = data["databaseExecuted"] == true;
            let mode = if live {
                "Local test"
            } else {
                "Offline preview"
            };
            writeln!(text, "\n{mode} · JSON body {body}").ok()?;
            if let Some(function) = data["postgresFunction"].as_str() {
                writeln!(text,"{function} · six decisions agree in the interpreter, native debug and native release.").ok()?;
                if live {
                    let db = &data["transport"]["postgres"];
                    writeln!(
                        text,
                        "Disposable PostgreSQL · receipts {} · audit records {} · outbox events {}",
                        db["receipts"], db["auditRecords"], db["outboxEvents"]
                    )
                    .ok()?;
                } else {
                    writeln!(text, "No database calls.").ok()?;
                }
            }
        } else if let Some(signature) = data["handler"]["signature"].as_str() {
            writeln!(
                text,
                "\n{}\n{signature}",
                data["handler"]["records"].as_str()?
            )
            .ok()?;
            if let Some(paging) = data["handler"].get("pagination") {
                writeln!(
                    text,
                    "\nTest provider · {} per page by default · {} maximum · {} rows per snapshot",
                    paging["defaultPageSize"].as_u64()?,
                    paging["maxPageSize"].as_u64()?,
                    paging["maxSnapshotSize"].as_u64()?
                )
                .ok()?;
            }
        } else {
            writeln!(text, "No supported Byg handler for this message shape.").ok()?;
        }
    } else if let Some(response) = data.get("response") {
        writeln!(
            text,
            "{}\nInterpreter, native debug and native release agree.\n\n{}\n{}",
            data["method"].as_str()?,
            response["type"].as_str()?,
            response["message"]
        )
        .ok()?;
    } else if let Some(path) = data["artifact"].as_str() {
        let action = if data["changed"].as_bool()? {
            "Wrote"
        } else {
            "Up to date"
        };
        writeln!(text, "{action}  {}", super::inline(path)).ok()?;
    } else {
        return None;
    }
    if let Some(errors) = data["findings"].as_array() {
        for error in errors {
            writeln!(
                text,
                "{}  {}",
                error["id"].as_str()?,
                super::inline(error["message"].as_str()?)
            )
            .ok()?;
        }
    }
    if let Some(transport) = data.get("transport") {
        writeln!(text, "\n{}", transport_summary(transport)?).ok()?;
    } else {
        text.push_str("\nOffline · ");
    }
    write!(text, "API conformance {}", data["conformance"].as_str()?).ok()?;
    Some(text)
}
