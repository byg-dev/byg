//! Render verified structure only. Source text, paths and literals stay private.
use crate::check::Graph;
use crate::model::{Action, Program, Statement};
use std::collections::BTreeMap;
use std::fmt::Write as _;

#[derive(Default)]
struct Contracts {
    preconditions: usize,
    postconditions: usize,
}

impl Contracts {
    fn count(&mut self, body: &[Statement]) {
        for statement in body {
            match &statement.action {
                Action::Require(_) => self.preconditions += 1,
                Action::Ensure => self.postconditions += 1,
                Action::If(yes, no) => {
                    self.count(yes);
                    self.count(no);
                }
                Action::For(_, _, body) | Action::While(body) => self.count(body),
                Action::Match(arms) | Action::Attempt(arms) => {
                    for arm in arms {
                        self.count(&arm.body);
                    }
                }
                Action::Let(_)
                | Action::Set(..)
                | Action::Variable(_)
                | Action::Fail(_)
                | Action::Return => {}
            }
        }
    }
}

fn references<'a>(text: &mut String, label: &str, names: impl IntoIterator<Item = &'a str>) {
    let links = names
        .into_iter()
        .map(|name| format!("[`{name}`](#{name})"))
        .collect::<Vec<_>>();
    if !links.is_empty() {
        writeln!(text, "\n{label} {}.", links.join(", ")).expect("write string");
    }
}

pub fn render(p: &Program, g: &Graph) -> String {
    let mut text = String::from(
        "# Byg functions\n\nGenerated from checked declarations. Test links describe possible calls. Run `byg test` to verify behavior.\n",
    );
    if let Some(plan) = &g.admission {
        let binding = &plan.binding;
        writeln!(
            text,
            "\n## Admit {} once\n\nCollection `{}` · policy [`{}`](#{})\n",
            binding.resource, binding.collection, binding.policy, binding.policy
        )
        .expect("write string");
        text.push_str("The PostgreSQL binding locks one resource and commits the receipt, audit record and outbox event together. A replay requires the same tenant, scanner, resource and request ID. This table describes the checked policy. Database execution requires separate verification.\n\n| Used | Request | Decision |\n| --- | --- | --- |\n");
        for row in &plan.decisions {
            writeln!(text, "| {} | {} | {} |", row.used, row.request, row.action)
                .expect("write string");
        }
    }
    let mut tests: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for test in p.functions.keys().filter(|n| n.starts_with("test_")) {
        for name in g.reachable(test) {
            if name != test {
                tests.entry(name).or_default().push(test);
            }
        }
    }
    for (name, r) in &p.records {
        writeln!(
            text,
            "\n## `{name}`\n\n```byg\n{}\n```",
            r.declaration(name)
        )
        .expect("write string");
        origin(&mut text, p, name);
    }
    for (name, f) in &p.functions {
        writeln!(text, "\n## `{name}`\n\n```byg\n{}\n```", f.signature(name))
            .expect("write string");
        origin(&mut text, p, name);
        let mut contracts = Contracts::default();
        contracts.count(&f.body);
        if contracts.preconditions + contracts.postconditions > 0 {
            writeln!(
                text,
                "\nRuntime checks include {} `require` and {} `ensure` clauses.",
                contracts.preconditions, contracts.postconditions
            )
            .expect("write string");
        }
        if !f.fails.is_empty() {
            text.push_str("\n| Failure | ErrorInfo reason | Status code | Standalone exit |\n| --- | --- | --- | --- |\n");
            for failure in &f.fails {
                let (code, reason, _) = failure.details();
                writeln!(
                    text,
                    "| `{failure:?}` | `{reason}` | {code} | {} |",
                    *failure as i32
                )
                .expect("write string");
            }
        }
        references(&mut text, "Calls", g.calls[name].iter().map(String::as_str));
        references(&mut text, "Called by", g.callers_of(name));
        references(
            &mut text,
            "Affected tests include",
            tests.remove(name.as_str()).unwrap_or_default(),
        );
    }
    text
}

fn origin(text: &mut String, p: &Program, name: &str) {
    if let Some(module) = p.owners.get(name) {
        writeln!(text, "\nImported from `{module}`.").expect("write string");
    }
}
