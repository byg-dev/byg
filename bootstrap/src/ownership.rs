//! Ownership checks for named values. Calls have expression-scoped exclusive
//! access. A join keeps every move that could reach the following statement.
use crate::model::{
    Access, Action, Diagnostic, Expr, Function, Kind, Program, Projection, Result, Statement,
    Update,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Clone)]
struct State {
    mutable: BTreeSet<String>,
    borrowed: BTreeSet<String>,
    moved: BTreeSet<String>,
    postcondition: BTreeSet<String>,
}

pub fn verify(name: &str, f: &Function, p: &Program) -> Result<()> {
    let mut state = State::default();
    for (param, access) in &f.access {
        if name == "main" && *access != Access::Read {
            return Err(Diagnostic::new("BYG2020", "main arguments are read-only").at(f.line, 10));
        }
        if *access == Access::Change {
            state.mutable.insert(param.clone());
        }
        if *access != Access::Take {
            state.borrowed.insert(param.clone());
        }
    }
    state.block(&f.body, p)?;
    Ok(())
}

impl State {
    fn expression(&mut self, statement: &Statement, p: &Program) -> Result<()> {
        let mut uses = BTreeMap::new();
        if let Action::Set(name, path, update) = &statement.action
            && (!path.is_empty() || *update != Update::Replace)
        {
            // Partial writes and adjustments read the old value. No part of the target may
            // be moved or exclusively borrowed while computing this assignment.
            let column = path
                .first()
                .map_or(statement.expr.column, Projection::column);
            uses.insert(name.as_str(), (Access::Read, column));
            for index in statement.action.indices() {
                visit(index, statement.line, p, &mut uses)?;
            }
        }
        visit(&statement.expr, statement.line, p, &mut uses)?;
        for (binding, (mode, col)) in uses {
            let error = |msg: String| Diagnostic::new("BYG2020", msg).at(statement.line, col);
            if self.moved.contains(binding) {
                return Err(error(format!(
                    "{binding} was taken. Assign a new value before using it again."
                )));
            }
            if mode != Access::Read
                && matches!(statement.action, Action::Ensure | Action::Require(_))
            {
                return Err(error("contracts may only read values".into()));
            }
            if matches!(statement.action, Action::Ensure) {
                self.postcondition.insert(binding.to_owned());
            }
            match mode {
                Access::Read => {}
                Access::Change if !self.mutable.contains(binding) => {
                    return Err(error(format!(
                        "change requires a variable or change parameter for {binding}"
                    )));
                }
                Access::Change => {}
                Access::Take => {
                    if self.borrowed.contains(binding) || self.postcondition.contains(binding) {
                        return Err(error(format!(
                            "{binding} is borrowed. Choose an owned value to take."
                        )));
                    }
                    if matches!(statement.action, Action::While(_)) {
                        return Err(error(
                            "a repeated loop condition cannot consume values".into(),
                        ));
                    }
                    self.moved.insert(binding.to_owned());
                }
            }
        }
        Ok(())
    }

    // True means all paths terminate. Moves on terminated paths never reach
    // the join. Block locals disappear before comparison at a back edge.
    fn block(&mut self, body: &[Statement], p: &Program) -> Result<bool> {
        let mut locals = Vec::new();
        for s in body {
            self.expression(s, p)?;
            match &s.action {
                Action::Let(n) | Action::Variable(n) => {
                    locals.push(n);
                    if matches!(s.action, Action::Variable(_)) {
                        self.mutable.insert(n.clone());
                    }
                }
                Action::Set(n, path, _) => {
                    if path.is_empty() {
                        self.moved.remove(n);
                    }
                }
                Action::Return | Action::Fail(_) => return Ok(true),
                Action::If(yes, no) => {
                    let mut left = self.clone();
                    let mut right = self.clone();
                    let left_returns = left.block(yes, p)?;
                    let right_returns = right.block(no, p)?;
                    self.moved = match (left_returns, right_returns) {
                        (true, true) => return Ok(true),
                        (true, false) => right.moved,
                        (false, true) => left.moved,
                        (false, false) => {
                            left.moved.extend(right.moved);
                            left.moved
                        }
                    };
                }
                Action::While(inner) | Action::For(_, _, inner) => {
                    let mut next = self.clone();
                    if let Action::For(index, binding, _) = &s.action {
                        next.borrowed.extend(index.iter().cloned());
                        next.borrowed.insert(binding.clone());
                    }
                    if !next.block(inner, p)?
                        && let Some(n) = next.moved.difference(&self.moved).next()
                    {
                        return Err(Diagnostic::new(
                            "BYG2020",
                            format!("assign a new value to {n} before the next iteration"),
                        )
                        .at(s.line, s.expr.column));
                    }
                }
                Action::Match(arms) | Action::Attempt(arms) => {
                    for arm in arms {
                        self.clone().block(&arm.body, p)?;
                    }
                    return Ok(true);
                }
                Action::Require(_) | Action::Ensure => {}
            }
        }
        for n in locals {
            self.mutable.remove(n);
            self.moved.remove(n);
        }
        Ok(false)
    }
}

fn visit<'a>(
    e: &'a Expr,
    row: usize,
    p: &Program,
    uses: &mut BTreeMap<&'a str, (Access, usize)>,
) -> Result<()> {
    match &e.kind {
        Kind::Name(n) | Kind::Access(_, n) => {
            let mode = mode(e);
            if let Some((first, _)) = uses.insert(n, (mode, e.column))
                && (first != Access::Read || mode != Access::Read)
            {
                return Err(Diagnostic::new(
                    "BYG2021",
                    format!("{n} needs exclusive access for this expression"),
                )
                .at(row, e.column));
            }
        }
        Kind::Call(name, args) => {
            let target = p.functions.get(name);
            for (index, arg) in args.iter().enumerate() {
                let expected = target.map_or(Access::Read, |f| f.access[&f.params[index].0]);
                if expected != mode(arg) {
                    let required = match expected {
                        Access::Read => "a read argument",
                        Access::Change => "change followed by a variable",
                        Access::Take => "take followed by an owned binding",
                    };
                    return Err(Diagnostic::new(
                        "BYG2022",
                        format!("{name} expects {required} for argument {}", index + 1),
                    )
                    .at(row, arg.column));
                }
                visit(arg, row, p, uses)?;
            }
        }
        Kind::Array(items) => {
            for item in items {
                visit(item, row, p, uses)?;
            }
        }
        Kind::Variant(_, _, Some(value)) | Kind::Field(value, _) => visit(value, row, p, uses)?,
        Kind::Construct(_, fields) => {
            for (_, value) in fields {
                visit(value, row, p, uses)?;
            }
        }
        Kind::Index(a, b) | Kind::Binary(_, a, b) => {
            visit(a, row, p, uses)?;
            visit(b, row, p, uses)?;
        }
        Kind::EmptyList(_)
        | Kind::Number(_)
        | Kind::Boolean(_)
        | Kind::Text(_)
        | Kind::Variant(_, _, None) => {}
    }
    Ok(())
}

fn mode(e: &Expr) -> Access {
    if let Kind::Access(access, _) = e.kind {
        access
    } else {
        Access::Read
    }
}
