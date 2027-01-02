//! Compile a finite admission policy once. PostgreSQL owns serialization and
//! durability. A scanner never supplies SQL, a decision, a tenant or an actor.
use crate::check::Graph;
use crate::failure::Failure;
use crate::interpreter::Interpreter;
use crate::model::{Access, Diagnostic, Program, Result, Type};
use crate::{parser, workspace};
use serde::Serialize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub const HELP: &str = "byg postgres FILE [--check | --dry-run] [--json]
Generate a PostgreSQL admission script under .byg/postgres for a fresh test cluster.
Accept a .byg file or a directory. No command connects to PostgreSQL.
    byg postgres examples/admission --dry-run   preview decisions and file changes
    byg postgres examples/admission             write the script atomically
    byg postgres examples/admission --check     reject missing or stale SQL
Exit 0 success, 1 rejection or drift, 2 usage, 3 tool error, 130 interrupted.";

#[derive(Clone, Debug, Serialize)]
pub struct Declaration {
    pub resource: String,
    pub collection: String,
    pub policy: String,
    #[serde(skip)]
    pub line: usize,
    #[serde(skip)]
    pub file: Option<PathBuf>,
}

#[derive(Serialize)]
pub struct Plan {
    #[serde(flatten)]
    pub binding: Declaration,
    pub decisions: Vec<Decision>,
}

impl PartialEq for Plan {
    fn eq(&self, other: &Self) -> bool {
        self.binding.resource == other.binding.resource
            && self.binding.collection == other.binding.collection
            && self.binding.policy == other.binding.policy
            && self.decisions == other.decisions
    }
}

#[derive(PartialEq, Serialize)]
pub struct Decision {
    pub used: bool,
    pub request: &'static str,
    pub action: String,
}

impl Declaration {
    pub fn error(&self, id: &'static str, message: impl Into<String>) -> Diagnostic {
        let mut error = Diagnostic::new(id, message).at(self.line, 1);
        error.file.clone_from(&self.file);
        error
    }

    pub fn duplicate(&self) -> Diagnostic {
        self.error(
            "BYG6001",
            "only one admission entry point is allowed per program",
        )
    }

    fn validate_names(&self) -> Result<()> {
        // Only single-word, regular nouns in this profile. Keep generated
        // identifiers below PostgreSQL's truncation limit, including prefixes.
        let name = self.resource.to_ascii_lowercase();
        let plural =
            if name.ends_with(['s', 'x', 'z']) || name.ends_with("ch") || name.ends_with("sh") {
                format!("{name}es")
            } else if let Some(stem) = name.strip_suffix('y')
                && !stem.ends_with(['a', 'e', 'i', 'o', 'u'])
            {
                format!("{stem}ies")
            } else {
                format!("{name}s")
            };
        if name.len() > 57
            || !self.resource[1..].bytes().all(|b| b.is_ascii_lowercase())
            || self.collection != plural
            || matches!(
                name.as_str(),
                "scanner"
                    | "tenant"
                    | "admission"
                    | "policy"
                    | "text"
                    | "uuid"
                    | "name"
                    | "timestamptz"
                    | "bool"
                    | "decision"
                    | "history"
                    | "request"
            )
        {
            return Err(self.error(
                "BYG6001",
                "unsupported resource or collection for admission",
            ));
        }
        Ok(())
    }

    /// The binding is ordinary Byg, so both native lowering and the reference
    /// evaluator use the same exhaustive handling of the declared failures.
    pub fn expand(&self, p: &mut Program) -> Result<()> {
        self.validate_names()?;
        let invalid = || {
            self.error("BYG6002", format!("expected a pure {}(used as Bool, request as Request) returns Admission policy with typed failures", self.policy))
        };
        let f = p.functions.get(&self.policy).ok_or_else(invalid)?;
        if p.owners.contains_key(&self.policy)
            || f.needs_clock
            || f.access.values().any(|mode| *mode != Access::Read)
            || !matches!(f.params.as_slice(), [(_, Type::Bool), (_, Type::Record(n))] if n=="Request")
            || !matches!(&f.result, Type::Record(n) if n=="Admission")
            || f.fails.is_empty()
            || f.fails.iter().any(|reason| {
                !matches!(
                    reason,
                    Failure::AlreadyCompleted
                        | Failure::InvalidInput
                        | Failure::Conflict
                        | Failure::NotAvailable
                )
            })
        {
            return Err(invalid());
        }
        let invalid_generator = || self.error("BYG9007", "invalid embedded admission generator");
        let generator = parser::parse(include_str!(
            "../../compiler/packages/bindings/admission.byg"
        ))
        .map_err(|_| invalid_generator())?;
        crate::check::analyze(&generator, &crate::cache::Cache::disabled())
            .map_err(|_| invalid_generator())?;
        let mut emit = Interpreter::new(&generator);
        let mut failures = String::new();
        for reason in &f.fails {
            failures.push_str(&emit.generate_text("admission_failure", &[&format!("{reason:?}")])?);
        }
        let source = emit.generate_text("admission_binding", &[&self.policy, &failures])?;
        let binding = parser::parse(&source)
            .map_err(|_| self.error("BYG9007", "invalid embedded admission binding"))?;
        for name in binding.functions.keys().chain(binding.records.keys()) {
            if p.origins.contains_key(name) {
                return Err(self.error(
                    "BYG6002",
                    format!("{name} is already provided by the admission binding"),
                ));
            }
            p.origins.insert(name.clone(), "byg/admission.byg".into());
        }
        p.records.extend(binding.records);
        p.functions.extend(binding.functions);
        Ok(())
    }

    pub fn verify(&self, p: &Program) -> Result<Plan> {
        let mut interpreter = Interpreter::new(p);
        let mut decisions = Vec::new();
        for used in [false, true] {
            for request in ["Fresh", "Retry", "Changed"] {
                let action = interpreter.admission_outcome(used, request)?;
                // Check the whole domain before publishing any type passes.
                // Only these closed labels can reach the SQL template.
                if !matches!(
                    (used, request, action.as_str()),
                    (false, "Fresh", "Admit" | "NotAvailable")
                        | (true, "Fresh", "AlreadyCompleted" | "NotAvailable")
                        | (true, "Retry", "Replay")
                        | (false, "Retry", "Conflict")
                        | (_, "Changed", "InvalidInput")
                ) {
                    return Err(self.error(
                        "BYG6003",
                        format!(
                            "{} returned {action} for used={used}, request={request}",
                            self.policy
                        ),
                    ));
                }
                decisions.push(Decision {
                    used,
                    request,
                    action,
                });
            }
        }
        Ok(Plan {
            binding: self.clone(),
            decisions,
        })
    }
}

impl Plan {
    fn sql(&self) -> String {
        let values = self
            .decisions
            .iter()
            .map(|row| format!("    ({}, '{}', '{}')", row.used, row.request, row.action))
            .collect::<Vec<_>>()
            .join(",\n");
        include_str!("admission/postgres.sql.in")
            .replace("{{resource}}", &self.binding.resource.to_ascii_lowercase())
            .replace("{{collection}}", &self.binding.collection)
            .replace("{{decisions}}", &values)
    }
}

pub fn generate(path: &Path, graph: &Graph, check: bool, preview: bool) -> Result<Value> {
    let plan = graph
        .admission
        .as_ref()
        .ok_or_else(|| Diagnostic::new("BYG6001", "missing admission declaration"))?;
    let dest = workspace::output(path, "postgres")?
        .join(path.file_name().expect("source file"))
        .with_extension("sql");
    let sql = plan.sql();
    let mut result = if preview {
        json!({"artifact":dest, "changed": workspace::needs_update(&dest, &sql)?})
    } else {
        workspace::update(&dest, &sql, check)?
    };
    let changed = result["changed"] == true;
    let status = match (preview, changed) {
        (true, true) => "Would write",
        (false, true) => "Wrote",
        (_, false) => "Up to date",
    };
    let mut text = format!(
        "{status}  {}\nOffline · fresh test cluster only\n\n{} · {}",
        dest.display(),
        plan.binding.resource,
        plan.binding.policy
    );
    for row in &plan.decisions {
        use std::fmt::Write as _;
        let state = if row.used { "Used" } else { "Unused" };
        write!(text, "\n  {state:<7} {:<8} {}", row.request, row.action).expect("write string");
    }
    result["text"] = text.into();
    result["mode"] = if preview {
        "dry-run"
    } else if check {
        "check"
    } else {
        "write"
    }
    .into();
    result["admission"] = json!(plan);
    Ok(result)
}
