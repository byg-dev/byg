//! Compile a finite admission policy once. PostgreSQL owns serialization and
//! durability. A scanner never supplies SQL, a decision, a tenant or an actor.
use crate::cache::Cache;
use crate::check::Graph;
use crate::failure::Failure;
use crate::interpreter::Interpreter;
use crate::model::{Access, Diagnostic, Program, Result, Type};
use crate::{parser, workspace};
use serde::Serialize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::rc::Rc;

pub const HELP: &str = "byg postgres FILE [--check | --dry-run] [--json]
Generate a PostgreSQL admission script under .byg/postgres for a fresh test cluster.
Accept a .byg file or a directory. This command never connects to PostgreSQL.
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
    pub reused: bool,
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

// Never trust the ordering or state labels of a cached table. Only store
// actions, restore the inputs here and enforce the same rules on every hit.
const INPUTS: [(bool, &str); 6] = [
    (false, "Fresh"),
    (false, "Retry"),
    (false, "Changed"),
    (true, "Fresh"),
    (true, "Retry"),
    (true, "Changed"),
];

// Share only the checked compiler module. Execution budgets and user policy
// state belong to individual interpreter instances.
fn generator() -> Option<Rc<Program>> {
    fn compile() -> Option<Rc<Program>> {
        let program = parser::parse(include_str!(
            "../../compiler/packages/bindings/admission.byg"
        ))
        .ok()?;
        crate::check::analyze(&program, &Cache::disabled()).ok()?;
        Some(Rc::new(program))
    }
    thread_local! {
        static GENERATOR: Option<Rc<Program>> = compile();
    }
    GENERATOR.with(Clone::clone)
}

fn valid_actions(rules: &mut Interpreter<'_>, actions: &[String; INPUTS.len()]) -> Result<bool> {
    for ((used, request), action) in INPUTS.into_iter().zip(actions) {
        if !rules.admission_allows(used, request, action)? {
            return Ok(false);
        }
    }
    Ok(true)
}

impl Declaration {
    fn generator(&self) -> Result<Rc<Program>> {
        generator().ok_or_else(|| self.error("BYG9007", "invalid embedded admission generator"))
    }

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
            || f.has_effects()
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
        let generator = self.generator()?;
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

    pub fn verify(&self, p: &Program, cache: &Cache, behavior: &str) -> Result<Plan> {
        // The outcome fingerprint covers the generated match, the policy and
        // every reachable helper, including imported definitions and layouts.
        let key = cache.digest(&(self, behavior));
        let generator = self.generator()?;
        let mut rules = Interpreter::new(&generator);
        if let Some(data) = cache.read_blob("admission", &key)
            && let Ok(actions) = serde_json::from_slice::<[String; INPUTS.len()]>(&data)
            && valid_actions(&mut rules, &actions)?
        {
            let decisions = INPUTS
                .into_iter()
                .zip(actions)
                .map(|((used, request), action)| Decision {
                    used,
                    request,
                    action,
                })
                .collect();
            return Ok(Plan {
                binding: self.clone(),
                decisions,
                reused: true,
            });
        }
        let mut interpreter = Interpreter::new(p);
        let mut decisions = Vec::with_capacity(INPUTS.len());
        for (used, request) in INPUTS {
            let action = interpreter.admission_outcome(used, request)?;
            if !rules.admission_allows(used, request, &action)? {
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
        let actions = decisions.iter().map(|row| &row.action).collect::<Vec<_>>();
        if let Ok(data) = serde_json::to_vec(&actions) {
            cache.record_blob("admission", &key, &data);
        }
        Ok(Plan {
            binding: self.clone(),
            decisions,
            reused: false,
        })
    }
}

impl Plan {
    pub(crate) fn sql(&self) -> String {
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
        "{status}  {}\nOffline · fresh test cluster only\n\n{} · {} · {}",
        dest.display(),
        plan.binding.resource,
        plan.binding.policy,
        if plan.reused {
            "decisions reused"
        } else {
            "decisions evaluated"
        }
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
