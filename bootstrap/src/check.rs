use crate::cache::Cache;
use crate::model::{Action, Diagnostic, Expr, Function, Kind, Program, Result, Type};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Serialize)]
pub struct Graph {
    pub calls: BTreeMap<String, BTreeSet<String>>,
    pub checked: Vec<String>,
    pub reused: Vec<String>,
    pub behavior: BTreeMap<String, String>,
}

fn infer(e: &Expr, vars: &BTreeMap<String, Type>, p: &Program, row: usize) -> Result<Type> {
    let error = |msg: String| Diagnostic::new("BYG2001", msg).at(row, e.column);
    match &e.kind {
        Kind::Number(_) => Ok(Type::Integer),
        Kind::Boolean(_) => Ok(Type::Bool),
        Kind::Name(n) => vars
            .get(n)
            .copied()
            .ok_or_else(|| error(format!("unknown binding {n}"))),
        Kind::Call(n, args) => {
            let f = p
                .get(n)
                .ok_or_else(|| error(format!("unknown function {n}")))?;
            if f.params.len() != args.len() {
                return Err(error(format!(
                    "{n} expects {} arguments, received {}",
                    f.params.len(),
                    args.len()
                )));
            }
            for (a, (param, ty)) in args.iter().zip(&f.params) {
                let found = infer(a, vars, p, row)?;
                if found != *ty {
                    return Err(error(format!(
                        "{n} expects {param} as {ty:?}, received {found:?}"
                    )));
                }
            }
            Ok(f.result)
        }
        Kind::Binary(op, l, r) => {
            let left = infer(l, vars, p, row)?;
            let right = infer(r, vars, p, row)?;
            let expected = match op.as_str() {
                "and" | "or" => Type::Bool,
                "==" | "!=" => left,
                _ => Type::Integer,
            };
            if left != expected || right != expected {
                return Err(error(format!(
                    "{op} expects two {expected:?} operands, received {left:?} and {right:?}"
                )));
            }
            Ok(if matches!(op.as_str(), "+" | "-" | "*" | "/") {
                Type::Integer
            } else {
                Type::Bool
            })
        }
    }
}

fn check_function(name: &str, f: &Function, p: &Program) -> Result<()> {
    let mut vars: BTreeMap<_, _> = f.params.iter().cloned().collect();
    if (name == "main" && !f.params.is_empty())
        || (name.starts_with("test_") && (!f.params.is_empty() || f.result != Type::Bool))
    {
        return Err(Diagnostic::new(
            "BYG2002",
            "main takes no arguments and test_ functions must take no arguments and return Bool",
        )
        .at(f.line, 10));
    }
    for s in &f.body {
        if let Action::When(row, cond) = &s.action
            && infer(cond, &vars, p, *row)? != Type::Bool
        {
            return Err(Diagnostic::new("BYG2003", "if requires Bool").at(*row, cond.column));
        }
        let found = infer(&s.expr, &vars, p, s.line)?;
        let expected = match &s.action {
            Action::Let(n) => {
                if vars.insert(n.clone(), found).is_some() {
                    return Err(
                        Diagnostic::new("BYG2004", format!("duplicate binding {n}")).at(s.line, 9)
                    );
                }
                continue;
            }
            Action::Require => Type::Bool,
            Action::Return | Action::When(..) => f.result,
        };
        if found != expected {
            return Err(Diagnostic::new(
                "BYG2005",
                format!("expected {expected:?}, received {found:?}"),
            )
            .at(s.line, s.expr.column));
        }
    }
    Ok(())
}

fn calls(e: &Expr, names: &mut BTreeSet<String>) {
    match &e.kind {
        Kind::Call(n, args) => {
            names.insert(n.clone());
            for a in args {
                calls(a, names)
            }
        }
        Kind::Binary(_, a, b) => {
            calls(a, names);
            calls(b, names)
        }
        _ => {}
    }
}
pub fn analyze(p: &Program, cache: &Cache) -> std::result::Result<Graph, Vec<Diagnostic>> {
    let mut graph = Graph::default();
    let mut errors = Vec::new();
    let mut keys = BTreeMap::new();
    for (name, f) in p {
        let mut deps = BTreeSet::new();
        for s in &f.body {
            calls(&s.expr, &mut deps);
            if let Action::When(_, cond) = &s.action {
                calls(cond, &mut deps)
            }
        }
        let signatures: Vec<_> = deps
            .iter()
            .map(|n| p.get(n).map(|d| d.signature(n)))
            .collect();
        let key = cache.digest(&(name, f, signatures));
        if cache.hit("type", &key) {
            graph.reused.push(name.clone())
        } else if let Err(e) = check_function(name, f, p) {
            errors.push(e)
        } else {
            graph.checked.push(name.clone());
            cache.record("type", &key)
        }
        graph.calls.insert(name.clone(), deps);
        keys.insert(name, key);
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    // Limit call depth before entering the recursive reference evaluator.
    for _ in 0..64 {
        let mut ready = Vec::new();
        for (n, deps) in &graph.calls {
            if graph.behavior.contains_key(n) {
                continue;
            }
            if let Some(inputs) = deps
                .iter()
                .map(|d| graph.behavior.get(d))
                .collect::<Option<Vec<_>>>()
            {
                ready.push((n.clone(), cache.digest(&(&keys[n], inputs))));
            }
        }
        if ready.is_empty() {
            break;
        }
        graph.behavior.extend(ready);
    }
    if let Some((n, f)) = p.iter().find(|(n, _)| !graph.behavior.contains_key(*n)) {
        return Err(vec![
            Diagnostic::new(
                "BYG2006",
                format!("{n} reaches recursion or a call chain deeper than 64"),
            )
            .at(f.line, 10),
        ]);
    }
    Ok(graph)
}

impl Graph {
    pub fn query(&self, p: &Program, kind: &str, name: &str) -> Result<serde_json::Value> {
        use serde_json::json;
        let f = p
            .get(name)
            .ok_or_else(|| Diagnostic::new("BYG2008", format!("unknown symbol {name}")))?;
        let callers = |n: &str| {
            self.calls
                .iter()
                .filter_map(|(caller, deps)| deps.contains(n).then_some(caller.as_str()))
                .collect::<Vec<_>>()
        };
        let answer = match kind {
            "symbol" => json!({"line":f.line,"signature":f.signature(name)}),
            "effects" => json!({"external":[],"scope":"pure bootstrap functions"}),
            "callers" => json!(callers(name)),
            "dependencies" => json!(self.calls[name]),
            "affected" => {
                let mut paths = BTreeMap::new();
                let mut queue = std::collections::VecDeque::from([vec![name]]);
                while let Some(path) = queue.pop_front() {
                    let node = *path.last().expect("nonempty path");
                    if paths.contains_key(node) {
                        continue;
                    }
                    for caller in callers(node) {
                        let mut next = path.clone();
                        next.push(caller);
                        queue.push_back(next)
                    }
                    paths.insert(node, path);
                }
                let tests: Vec<_> = paths.keys().filter(|n| n.starts_with("test_")).collect();
                json!({"paths":paths,"tests":tests})
            }
            _ => unreachable!("query parsed by CLI"),
        };
        Ok(json!({"query":kind,"name":name,"answer":answer}))
    }
}
