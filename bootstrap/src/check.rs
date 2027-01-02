use crate::cache::Cache;
use crate::model::{
    Action, Diagnostic, Expr, Function, Kind, Program, Projection, Result, Statement, Type, Update,
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

#[derive(Default, Serialize)]
pub struct Graph {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub admission: Option<crate::admission::Plan>,
    pub calls: BTreeMap<String, BTreeSet<String>>,
    #[serde(skip)]
    callers: BTreeMap<String, BTreeSet<String>>,
    pub checked: Vec<String>,
    pub reused: Vec<String>,
    #[serde(skip)]
    pub definitions: BTreeMap<String, String>,
    pub behavior: BTreeMap<String, String>,
}

struct Layout {
    digest: String,
    slots: usize,
}

type Layouts = BTreeMap<String, Layout>;

// Arrays have one dimension. Records can contain further arrays.
fn elements(ty: &Type) -> (&Type, usize) {
    match ty {
        Type::Array(item, len) => (item, *len),
        Type::List(item) => (item, 1),
        _ => (ty, 1),
    }
}

fn check_array(
    item: &Type,
    length: usize,
    layouts: &Layouts,
    row: usize,
    column: usize,
) -> Result<()> {
    match item {
        Type::Array(..) | Type::List(_) => Err(Diagnostic::new(
            "BYG2001",
            "directly nested collections are unsupported",
        )
        .at(row, column)),
        Type::Record(name) if layouts[name].slots * length > 1024 => Err(Diagnostic::new(
            "BYG2011",
            format!("array of {name} exceeds 1024 scalar fields"),
        )
        .at(row, column)),
        _ => Ok(()),
    }
}

fn record_field<'a>(p: &'a Program, ty: &Type, field: &str) -> Option<&'a Type> {
    let Type::Record(name) = ty else { return None };
    let record = p.records.get(name)?;
    if record.empty_cases.is_some() {
        return None;
    }
    record
        .fields
        .iter()
        .find(|(n, _)| n == field)
        .map(|(_, ty)| ty)
}

fn infer(
    e: &Expr,
    vars: &BTreeMap<String, Type>,
    p: &Program,
    layouts: &Layouts,
    row: usize,
) -> Result<Type> {
    let child = |expr| infer(expr, vars, p, layouts, row);
    let error = |msg: String| Diagnostic::new("BYG2001", msg).at(row, e.column);
    match &e.kind {
        Kind::EmptyList(ty) => Ok(ty.clone()),
        Kind::Call(n, args) if n == "append" => {
            let [list, value] = args.as_slice() else {
                return Err(error("append expects a list and a value".into()));
            };
            let Type::List(item) = child(list)? else {
                return Err(error("append expects a list as its first argument".into()));
            };
            let found = child(value)?;
            if found != *item {
                return Err(Diagnostic::new(
                    "BYG2001",
                    format!("list expects {item}, received {found}"),
                )
                .at(row, value.column));
            }
            Ok(Type::List(item))
        }
        Kind::Array(items) => {
            let item = child(&items[0])?;
            check_array(&item, items.len(), layouts, row, e.column)?;
            for value in &items[1..] {
                let found = child(value)?;
                if item != found {
                    return Err(Diagnostic::new(
                        "BYG2001",
                        format!("array expects {item}, received {found}"),
                    )
                    .at(row, value.column));
                }
            }
            Ok(Type::Array(Box::new(item), items.len()))
        }
        Kind::Index(array, index) => {
            let (Type::Array(item, _) | Type::List(item)) = child(array)? else {
                return Err(error("indexing requires an array or list".into()));
            };
            if child(index)? != Type::Integer {
                return Err(error("array index must be Integer".into()));
            }
            Ok(*item)
        }
        Kind::Call(n, args) if matches!(n.as_str(), "unix_seconds" | "read_input") => {
            if !args.is_empty() {
                return Err(error(format!("{n} takes no arguments")));
            }
            Ok(if n == "read_input" {
                Type::Text
            } else {
                Type::Integer
            })
        }
        Kind::Call(n, args) if n == "repeat" => {
            let [
                value,
                Expr {
                    kind: Kind::Number(len @ 1..=1024),
                    ..
                },
            ] = args.as_slice()
            else {
                return Err(error(
                    "repeat expects a value and a literal count from 1 to 1024".into(),
                ));
            };
            let item = child(value)?;
            check_array(&item, *len as usize, layouts, row, e.column)?;
            Ok(Type::Array(Box::new(item), *len as usize))
        }
        Kind::Call(n, args) if n == "join" => {
            if args.len() != 1
                || !matches!(child(&args[0])?, Type::Array(item, _) | Type::List(item) if *item == Type::Text)
            {
                return Err(error("join expects one array or list of Text".into()));
            }
            Ok(Type::Text)
        }
        Kind::Call(n, args) if n == "count" => {
            if args.len() != 1 || !matches!(child(&args[0])?, Type::Array(..) | Type::List(_)) {
                return Err(error("count expects one array or list".into()));
            }
            Ok(Type::Integer)
        }
        Kind::Text(_) => Ok(Type::Text),
        Kind::Number(_) => Ok(Type::Integer),
        Kind::Boolean(_) => Ok(Type::Bool),
        Kind::Name(n) | Kind::Access(_, n) => vars
            .get(n)
            .cloned()
            .ok_or_else(|| error(format!("unknown binding {n}"))),
        Kind::Variant(name, case, payload) => {
            let record = &p.records[name];
            let empty = record
                .empty_cases
                .as_ref()
                .ok_or_else(|| error(format!("{name} is a record")))?;
            let (_, ty) = record
                .fields
                .iter()
                .find(|(n, _)| n == case)
                .ok_or_else(|| error(format!("unknown case {name}.{case}")))?;
            if empty.contains(case) == payload.is_some() {
                return Err(error(format!("incorrect payload for {name}.{case}")));
            }
            if let Some(value) = payload
                && &child(value)? != ty
            {
                return Err(error(format!("{name}.{case} requires {ty}")));
            }
            Ok(Type::Record(name.clone()))
        }
        Kind::Construct(name, fields) => {
            let record = p
                .records
                .get(name)
                .ok_or_else(|| error(format!("unknown record {name}")))?;
            if record.empty_cases.is_some() {
                return Err(error(format!("choose a case of {name}")));
            }
            if fields.len() != record.fields.len() {
                return Err(error(format!(
                    "{name} expects {} named fields",
                    record.fields.len()
                )));
            }
            for ((field, value), (expected, ty)) in fields.iter().zip(&record.fields) {
                if field != expected {
                    return Err(error(format!(
                        "expected {expected} in declaration order, found {field}"
                    )));
                }
                let found = child(value)?;
                if &found != ty {
                    return Err(error(format!(
                        "{name}.{field} expects {ty}, received {found}"
                    )));
                }
            }
            Ok(Type::Record(name.clone()))
        }
        Kind::Field(base, field) => {
            let ty = child(base)?;
            record_field(p, &ty, field)
                .cloned()
                .ok_or_else(|| error(format!("{ty} has no field {field}")))
        }
        Kind::Call(n, args) if matches!(n.as_str(), "byte_count" | "byte_at" | "slice") => {
            let expected: &[Type] = if n == "slice" {
                &[Type::Text, Type::Integer, Type::Integer]
            } else if n == "byte_at" {
                &[Type::Text, Type::Integer]
            } else {
                &[Type::Text]
            };
            if args.len() != expected.len() {
                return Err(error(format!("{n} expects {} arguments", expected.len())));
            }
            for (a, ty) in args.iter().zip(expected) {
                if &child(a)? != ty {
                    return Err(error(format!("{n} expects {ty}")));
                }
            }
            Ok(if n == "slice" {
                Type::Text
            } else {
                Type::Integer
            })
        }
        Kind::Call(n, args) => {
            let f = p
                .functions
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
                let found = child(a)?;
                if found != *ty {
                    return Err(error(format!(
                        "{n} expects {param} as {ty}, received {found}"
                    )));
                }
            }
            Ok(f.result.clone())
        }
        Kind::Binary(op, l, r) => {
            let left = child(l)?;
            let right = child(r)?;
            if !left.scalar() || !right.scalar() {
                return Err(error("compare or calculate with individual fields".into()));
            }
            let expected = match op.as_str() {
                "and" | "or" => Type::Bool,
                "==" | "!=" => left.clone(),
                _ => Type::Integer,
            };
            if left != expected || right != expected {
                return Err(error(format!(
                    "{op} expects two {expected} operands, received {left:?} and {right:?}"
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

fn check_function(name: &str, f: &Function, p: &Program, layouts: &Layouts) -> Result<()> {
    for ty in f.params.iter().map(|(_, ty)| ty).chain([&f.result]) {
        if let Type::Array(item, length) = ty {
            check_array(item, *length, layouts, f.line, 10)?;
        }
    }
    if name == "main" && !f.result.scalar() {
        return Err(
            Diagnostic::new("BYG2002", "main must return Integer, Bool or Text").at(f.line, 10),
        );
    }
    let vars: BTreeMap<_, _> = f.params.iter().cloned().collect();
    if (name == "main" && f.params.iter().any(|(_, ty)| *ty != Type::Text))
        || (name.starts_with("test_") && (!f.params.is_empty() || f.result != Type::Bool))
    {
        return Err(Diagnostic::new(
            "BYG2002",
            "main takes only Text arguments and test_ functions must take no arguments and return Bool",
        )
        .at(f.line, 10));
    }
    let mutable = f
        .access
        .iter()
        .filter(|(_, mode)| **mode == crate::model::Access::Change)
        .map(|(name, _)| name.clone())
        .collect();
    check_block(&f.body, vars, mutable, p, layouts, f)?;
    crate::ownership::verify(name, f, p)
}
fn check_effects(s: &Statement, caller: &Function, clock: bool, input: bool) -> Result<()> {
    let contract = matches!(s.action, Action::Ensure | Action::Require(_));
    if clock && (contract || !caller.needs_clock) {
        let message = if contract {
            "Capture the time before evaluating a contract."
        } else {
            "This call reads the clock. Declare needs clock on the calling function."
        };
        return Err(Diagnostic::new("BYG2023", message).at(s.line, s.expr.column));
    }
    if input && (contract || !caller.needs_input) {
        let message = if contract {
            "Capture the input before evaluating a contract."
        } else {
            "This call reads standard input. Declare needs input on the calling function."
        };
        return Err(Diagnostic::new("BYG2026", message).at(s.line, s.expr.column));
    }
    Ok(())
}
fn check_block(
    body: &[Statement],
    mut vars: BTreeMap<String, Type>,
    mut mutable: BTreeSet<String>,
    p: &Program,
    layouts: &Layouts,
    f: &Function,
) -> Result<()> {
    for s in body {
        let found = if matches!(s.action, Action::Ensure) {
            let mut scope = vars.clone();
            if scope.insert("result".into(), f.result.clone()).is_some() {
                return Err(
                    Diagnostic::new("BYG2013", "result is reserved in postconditions")
                        .at(s.line, 5),
                );
            }
            infer(&s.expr, &scope, p, layouts, s.line)?
        } else {
            infer(&s.expr, &vars, p, layouts, s.line)?
        };
        // An attempt handles the outer call only. Evaluate argument expressions
        // normally, including calls to the very same fallible function.
        let mut deps = BTreeSet::new();
        let mut types = BTreeSet::new();
        for idx in s.action.indices() {
            if infer(idx, &vars, p, layouts, s.line)? != Type::Integer {
                return Err(Diagnostic::new("BYG2005", "array index must be Integer")
                    .at(s.line, idx.column));
            }
            calls(idx, &mut deps, &mut types);
        }
        let mut attempted = None;
        if matches!(s.action, Action::Attempt(_)) {
            let Kind::Call(name, args) = &s.expr.kind else {
                return Err(
                    Diagnostic::new("BYG2016", "match attempt needs a fallible call")
                        .at(s.line, s.expr.column),
                );
            };
            let Some(target) = p
                .functions
                .get(name)
                .filter(|target| !target.fails.is_empty())
            else {
                return Err(
                    Diagnostic::new("BYG2016", "expected a function with a fails clause")
                        .at(s.line, s.expr.column),
                );
            };
            check_effects(s, f, target.needs_clock, target.needs_input)?;
            attempted = Some(target);
            for a in args {
                calls(a, &mut deps, &mut types);
            }
        } else {
            calls(&s.expr, &mut deps, &mut types);
        }
        for dep in deps {
            if matches!(dep.as_str(), "unix_seconds" | "read_input") {
                check_effects(s, f, dep == "unix_seconds", dep == "read_input")?;
                continue;
            }
            let target = &p.functions[&dep];
            check_effects(s, f, target.needs_clock, target.needs_input)?;
            if let Some(reason) = target.fails.difference(&f.fails).next() {
                return Err(Diagnostic::new("BYG2015",format!("{dep} can fail with {reason:?}. Handle it with match attempt or declare it in fails.")).at(s.line,s.expr.column));
            }
        }
        let expected = match &s.action {
            Action::Let(n) | Action::Variable(n) => {
                if n == "result" {
                    return Err(Diagnostic::new(
                        "BYG2013",
                        "result is reserved for postconditions",
                    )
                    .at(s.line, 5));
                }
                if matches!(s.action, Action::Variable(_)) {
                    mutable.insert(n.clone());
                }
                if vars.insert(n.clone(), found).is_some() {
                    return Err(
                        Diagnostic::new("BYG2004", format!("duplicate binding {n}")).at(s.line, 9)
                    );
                }
                continue;
            }
            Action::Fail(reason) | Action::Require(Some(reason)) if !f.fails.contains(reason) => {
                return Err(Diagnostic::new(
                    "BYG2015",
                    format!("Declare {reason:?} in this function's fails clause."),
                )
                .at(s.line, s.expr.column));
            }
            Action::Fail(_) | Action::Require(_) | Action::Ensure => Type::Bool,
            Action::Return => f.result.clone(),
            Action::Set(n, path, update) => {
                if !mutable.contains(n) {
                    return Err(Diagnostic::new(
                        "BYG2012",
                        format!("{n} must be a variable or change parameter"),
                    )
                    .at(
                        s.line,
                        path.first().map_or(s.expr.column, Projection::column),
                    ));
                }
                let mut ty = &vars[n];
                for step in path {
                    let invalid =
                        |message| Diagnostic::new("BYG2005", message).at(s.line, step.column());
                    ty = match step {
                        Projection::Index(_) => {
                            if matches!(ty, Type::List(_)) {
                                return Err(invalid("list elements are immutable".into()));
                            }
                            let Type::Array(item, _) = ty else {
                                return Err(invalid(format!("{ty} is not an array")));
                            };
                            item
                        }
                        Projection::Field(field, _) => record_field(p, ty, field)
                            .ok_or_else(|| invalid(format!("{ty} has no field {field}")))?,
                    };
                }
                if *update != Update::Replace && *ty != Type::Integer {
                    return Err(Diagnostic::new(
                        "BYG2005",
                        format!("increase and decrease require an Integer target, found {ty}"),
                    )
                    .at(s.line, s.expr.column));
                }
                ty.clone()
            }
            Action::Attempt(arms) => {
                let error =
                    |message: String| Diagnostic::new("BYG2016", message).at(s.line, s.expr.column);
                let mut missing = attempted
                    .expect("attempt target")
                    .fails
                    .iter()
                    .map(|reason| format!("{reason:?}"))
                    .collect::<BTreeSet<_>>();
                missing.insert("Success".to_owned());
                for arm in arms {
                    if !missing.remove(&arm.case) {
                        return Err(error(format!("unknown or repeated outcome {}", arm.case)));
                    }
                    if (arm.case == "Success") != arm.binding.is_some() {
                        return Err(error("only Success must bind the return value".into()));
                    }
                    let mut scope = vars.clone();
                    if let Some(n) = &arm.binding
                        && (n == "result" || scope.insert(n.clone(), found.clone()).is_some())
                    {
                        return Err(error(format!("choose a fresh name instead of {n}")));
                    }
                    check_block(&arm.body, scope, mutable.clone(), p, layouts, f)?;
                }
                if !missing.is_empty() {
                    return Err(error(format!(
                        "missing outcomes: {}",
                        missing.into_iter().collect::<Vec<_>>().join(", ")
                    )));
                }
                continue;
            }
            Action::Match(arms) => {
                let error = |msg: String| Diagnostic::new("BYG2014", msg).at(s.line, s.expr.column);
                let Type::Record(name) = &found else {
                    return Err(error("match expects a variant".into()));
                };
                let record = &p.records[name];
                let empty = record
                    .empty_cases
                    .as_ref()
                    .ok_or_else(|| error(format!("{name} is a record")))?;
                let mut missing: BTreeMap<_, _> = record.fields[1..]
                    .iter()
                    .map(|(n, t)| (n.as_str(), t))
                    .collect();
                for arm in arms {
                    let case = &arm.case;
                    let ty = missing
                        .remove(case.as_str())
                        .ok_or_else(|| error(format!("unknown or repeated case {case}")))?;
                    if empty.contains(case) == arm.binding.is_some() {
                        return Err(error(format!("incorrect binding for {case}")));
                    }
                    let mut scope = vars.clone();
                    if let Some(n) = &arm.binding
                        && (n == "result" || scope.insert(n.clone(), ty.clone()).is_some())
                    {
                        return Err(error(format!("choose a fresh name instead of {n}")));
                    }
                    check_block(&arm.body, scope, mutable.clone(), p, layouts, f)?;
                }
                if !missing.is_empty() {
                    return Err(error(format!(
                        "missing cases for {name}: {}",
                        missing.into_keys().collect::<Vec<_>>().join(", ")
                    )));
                }
                continue;
            }
            Action::If(yes, no) => {
                check_block(yes, vars.clone(), mutable.clone(), p, layouts, f)?;
                check_block(no, vars.clone(), mutable.clone(), p, layouts, f)?;
                Type::Bool
            }
            Action::For(index, n, body) => {
                let (Type::Array(item, _) | Type::List(item)) = found else {
                    return Err(Diagnostic::new("BYG2005", "for requires an array or list")
                        .at(s.line, s.expr.column));
                };
                let mut scope = vars.clone();
                for (n, ty) in index.iter().map(|n| (n, Type::Integer)).chain([(n, *item)]) {
                    if n == "result" || scope.insert(n.clone(), ty).is_some() {
                        return Err(Diagnostic::new(
                            "BYG2004",
                            format!("choose a fresh name instead of {n}"),
                        )
                        .at(s.line, s.expr.column));
                    }
                }
                check_block(body, scope, mutable.clone(), p, layouts, f)?;
                continue;
            }
            Action::While(body) => {
                check_block(body, vars.clone(), mutable.clone(), p, layouts, f)?;
                Type::Bool
            }
        };
        if found != expected {
            return Err(Diagnostic::new(
                "BYG2005",
                format!("expected {expected}, received {found}"),
            )
            .at(s.line, s.expr.column));
        }
    }
    Ok(())
}

fn block_calls(body: &[Statement], names: &mut BTreeSet<String>, types: &mut BTreeSet<String>) {
    for s in body {
        calls(&s.expr, names, types);
        for idx in s.action.indices() {
            calls(idx, names, types);
        }
        match &s.action {
            Action::If(yes, no) => {
                block_calls(yes, names, types);
                block_calls(no, names, types)
            }
            Action::Attempt(arms) | Action::Match(arms) => {
                for arm in arms {
                    block_calls(&arm.body, names, types)
                }
            }
            Action::For(_, _, inner) | Action::While(inner) => block_calls(inner, names, types),
            _ => {}
        }
    }
}
fn calls(e: &Expr, names: &mut BTreeSet<String>, types: &mut BTreeSet<String>) {
    match &e.kind {
        Kind::EmptyList(ty) => {
            if let Type::Record(n) = elements(ty).0 {
                types.insert(n.clone());
            }
        }
        Kind::Call(n, args) => {
            if !matches!(
                n.as_str(),
                "byte_count" | "byte_at" | "slice" | "count" | "join" | "repeat" | "append"
            ) {
                names.insert(n.clone());
            }
            for a in args {
                calls(a, names, types)
            }
        }
        Kind::Construct(name, fields) => {
            types.insert(name.clone());
            for (_, v) in fields {
                calls(v, names, types)
            }
        }
        Kind::Variant(n, _, payload) => {
            types.insert(n.clone());
            if let Some(value) = payload {
                calls(value, names, types)
            }
        }
        Kind::Field(base, _) => calls(base, names, types),
        Kind::Array(items) => {
            for item in items {
                calls(item, names, types);
            }
        }
        Kind::Index(a, b) | Kind::Binary(_, a, b) => {
            calls(a, names, types);
            calls(b, names, types)
        }
        _ => {}
    }
}
// Compute layout identities bottom-up. Bound both nesting and expanded size
// before emitting LLVM by-value structures.
fn layouts(p: &Program, cache: &Cache) -> Result<Layouts> {
    let mut resolved = Layouts::new();
    for _ in 0..32 {
        let mut ready = Vec::new();
        for (name, r) in &p.records {
            if resolved.contains_key(name) {
                continue;
            }
            let mut size = 0usize;
            let mut inputs = Vec::new();
            let mut complete = true;
            for (_, ty) in &r.fields {
                let (item, count) = elements(ty);
                if let Type::Record(n) = item {
                    p.check_import(name, n, r.line)?;
                    if !p.records.contains_key(n) {
                        return Err(Diagnostic::new(
                            "BYG2010",
                            format!("unknown record {n} in {name}"),
                        )
                        .at(r.line, 8)
                        .located(p, name));
                    }
                    if let Some(child) = resolved.get(n) {
                        inputs.push(&child.digest);
                        size += if matches!(ty, Type::List(_)) {
                            1
                        } else {
                            child.slots * count
                        };
                    } else {
                        complete = false
                    }
                } else {
                    size += count;
                }
                if size > 1024 {
                    return Err(
                        Diagnostic::new("BYG2011", "record exceeds 1024 scalar fields")
                            .at(r.line, 8)
                            .located(p, name),
                    );
                }
            }
            if complete {
                ready.push((name.clone(), size, cache.digest(&(name, r, inputs))))
            }
        }
        if ready.is_empty() {
            break;
        }
        for (name, size, hash) in ready {
            resolved.insert(
                name,
                Layout {
                    slots: size,
                    digest: hash,
                },
            );
        }
    }
    if let Some((name, r)) = p.records.iter().find(|(n, _)| !resolved.contains_key(*n)) {
        return Err(Diagnostic::new(
            "BYG2011",
            format!("{name} reaches a recursive layout or exceeds 32 levels"),
        )
        .at(r.line, 8)
        .located(p, name));
    }
    Ok(resolved)
}

// A workspace command shares immutable package syntax between services. Only
// memoize the two hashes. Namespace, layout, depth and pass checks still run
// for each consumer, including dry runs and checks with no disk cache.
struct Fingerprint {
    function: Rc<Function>,
    signatures: Vec<Option<String>>,
    layouts: Vec<String>,
    definition: String,
    behavior: Option<(Vec<String>, String)>,
}

pub struct WorkspaceChecks<'a> {
    cache: &'a Cache,
    imports: Option<HashMap<String, Fingerprint>>,
}

impl<'a> WorkspaceChecks<'a> {
    pub fn new(cache: &'a Cache) -> Self {
        Self {
            cache,
            imports: Some(HashMap::new()),
        }
    }

    pub fn analyze(&mut self, p: &Program) -> std::result::Result<Graph, Vec<Diagnostic>> {
        analyze_group(p, self)
    }

    fn definition(
        &mut self,
        p: &Program,
        name: &str,
        function: &Rc<Function>,
        signatures: Vec<Option<String>>,
        layouts: Vec<&String>,
    ) -> String {
        let digest = || self.cache.digest(&(name, function, &signatures, &layouts));
        let Some(imports) = self
            .imports
            .as_mut()
            .filter(|_| p.owners.contains_key(name))
        else {
            return digest();
        };
        // Different services can import unrelated packages with the same
        // symbol name. A name locates a candidate, never proves a match.
        if let Some(prior) = imports.get(name)
            && Rc::ptr_eq(function, &prior.function)
            && signatures == prior.signatures
            && prior.layouts.iter().eq(layouts.iter().copied())
        {
            return prior.definition.clone();
        }
        let definition = digest();
        imports.insert(
            name.to_owned(),
            Fingerprint {
                function: Rc::clone(function),
                signatures,
                layouts: layouts.into_iter().cloned().collect(),
                definition: definition.clone(),
                behavior: None,
            },
        );
        definition
    }

    fn behavior(&mut self, name: &str, definition: &str, children: &[&String]) -> String {
        let digest = || self.cache.digest(&(definition, children));
        let Some(prior) = self
            .imports
            .as_mut()
            .and_then(|imports| imports.get_mut(name))
            .filter(|prior| prior.definition == definition)
        else {
            return digest();
        };
        if let Some((previous, key)) = &prior.behavior
            && previous.iter().eq(children.iter().copied())
        {
            return key.clone();
        }
        let key = digest();
        prior.behavior = Some((children.iter().copied().cloned().collect(), key.clone()));
        key
    }
}

pub fn analyze(p: &Program, cache: &Cache) -> std::result::Result<Graph, Vec<Diagnostic>> {
    WorkspaceChecks {
        cache,
        imports: None,
    }
    .analyze(p)
}

fn analyze_group(
    p: &Program,
    checks: &mut WorkspaceChecks<'_>,
) -> std::result::Result<Graph, Vec<Diagnostic>> {
    let cache = checks.cache;
    let mut graph = Graph::default();
    let mut passes = cache.passes("type");
    let mut errors = Vec::new();
    let layouts = layouts(p, cache).map_err(|e| vec![e])?;
    for (name, f) in &p.functions {
        let mut types = BTreeSet::new();
        for ty in f.params.iter().map(|(_, ty)| ty).chain([&f.result]) {
            if let Type::Record(n) = elements(ty).0 {
                types.insert(n.clone());
            }
        }
        let mut deps = BTreeSet::new();
        block_calls(&f.body, &mut deps, &mut types);
        deps.remove("unix_seconds");
        deps.remove("read_input");
        for symbol in deps.iter().chain(&types) {
            if let Err(e) = p.check_import(name, symbol, f.line) {
                errors.push(e);
            }
        }
        let signatures: Vec<_> = deps
            .iter()
            .map(|n| p.functions.get(n).map(|d| d.signature(n)))
            .collect();
        for dep in &deps {
            if let Some(target) = p.functions.get(dep) {
                for ty in target
                    .params
                    .iter()
                    .map(|(_, ty)| ty)
                    .chain([&target.result])
                {
                    if let Type::Record(n) = elements(ty).0 {
                        types.insert(n.clone());
                    }
                }
            }
        }
        let mut inputs = Vec::new();
        for n in &types {
            if let Some(hash) = layouts.get(n) {
                inputs.push(&hash.digest)
            } else {
                errors.push(
                    Diagnostic::new("BYG2010", format!("unknown record {n} in {name}"))
                        .at(f.line, 10)
                        .located(p, name),
                )
            }
        }
        if inputs.len() != types.len() {
            continue;
        }
        let key = checks.definition(p, name, f, signatures, inputs);
        if passes.probe(&key) {
            graph.reused.push(name.clone())
        } else if let Err(e) = check_function(name, f, p, &layouts) {
            errors.push(e.located(p, name))
        } else {
            graph.checked.push(name.clone());
        }
        graph.calls.insert(name.clone(), deps);
        graph.definitions.insert(name.clone(), key);
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    // Each edge advances once. A caller becomes ready only after its last
    // dependency has a behavior key. The maximum dependency depth follows it.
    let mut pending = BTreeMap::new();
    let mut queue = std::collections::VecDeque::new();
    for (name, deps) in &graph.calls {
        pending.insert(name, (deps.len(), 1usize));
        if deps.is_empty() {
            queue.push_back(name);
        }
        for dep in deps {
            graph
                .callers
                .entry(dep.clone())
                .or_default()
                .insert(name.clone());
        }
    }
    while let Some(name) = queue.pop_front() {
        let depth = pending[name].1;
        if depth > 64 {
            continue;
        }
        let inputs = graph.calls[name]
            .iter()
            .map(|d| &graph.behavior[d])
            .collect::<Vec<_>>();
        let behavior = checks.behavior(name, &graph.definitions[name], &inputs);
        graph.behavior.insert(name.clone(), behavior);
        for caller in graph.callers.get(name).into_iter().flatten() {
            let (remaining, max_depth) = pending.get_mut(caller).expect("known caller");
            *max_depth = (*max_depth).max(depth + 1);
            *remaining -= 1;
            if *remaining == 0 {
                queue.push_back(caller);
            }
        }
    }
    if let Some((n, f)) = p
        .functions
        .iter()
        .find(|(n, _)| !graph.behavior.contains_key(*n))
    {
        return Err(vec![
            Diagnostic::new(
                "BYG2006",
                format!("{n} reaches recursion or a call chain deeper than 64"),
            )
            .at(f.line, 10)
            .located(p, n),
        ]);
    }
    if let Some(binding) = &p.admission {
        let behavior = graph
            .behavior
            .get("outcome")
            .ok_or_else(|| vec![binding.error("BYG9007", "missing generated admission binding")])?;
        graph.admission = Some(binding.verify(p, cache, behavior).map_err(|e| vec![e])?);
    }
    passes.publish();
    Ok(graph)
}

impl Graph {
    pub fn reachable<'a>(&'a self, root: &'a str) -> BTreeSet<&'a str> {
        let mut pending = vec![root];
        let mut seen = BTreeSet::new();
        while let Some(name) = pending.pop() {
            if seen.insert(name) {
                pending.extend(self.calls[name].iter().map(String::as_str));
            }
        }
        seen
    }

    pub fn callers_of(&self, name: &str) -> impl Iterator<Item = &str> {
        self.callers
            .get(name)
            .into_iter()
            .flatten()
            .map(String::as_str)
    }

    pub fn affected<'a>(&'a self, name: &'a str) -> BTreeMap<&'a str, Vec<&'a str>> {
        let mut paths = BTreeMap::from([(name, vec![name])]);
        let mut queue = std::collections::VecDeque::from([name]);
        while let Some(node) = queue.pop_front() {
            for caller in self
                .callers
                .get(node)
                .into_iter()
                .flatten()
                .map(String::as_str)
            {
                if paths.contains_key(caller) {
                    continue;
                }
                let mut next = paths[node].clone();
                next.push(caller);
                queue.push_back(caller);
                paths.insert(caller, next);
            }
        }
        paths
    }

    pub fn query(&self, p: &Program, kind: &str, name: &str) -> Result<serde_json::Value> {
        use serde_json::json;
        if kind == "symbol"
            && let Some(r) = p.records.get(name)
        {
            return Ok(
                json!({"query":kind,"name":name,"answer":{"line":r.line,"declaration":r.declaration(name)}}),
            );
        }
        let f = p
            .functions
            .get(name)
            .ok_or_else(|| Diagnostic::new("BYG2008", format!("unknown symbol {name}")))?;
        let answer = match kind {
            "symbol" => json!({"line":f.line,"signature":f.signature(name)}),
            "effects" => {
                json!({"external":f.capabilities(),"fails":f.fails,"parameters":f.access,"scope":"bootstrap"})
            }
            "callers" => json!(self.callers_of(name).collect::<Vec<_>>()),
            "dependencies" => json!(self.calls[name]),
            "affected" => {
                let paths = self.affected(name);
                let tests: Vec<_> = paths.keys().filter(|n| n.starts_with("test_")).collect();
                json!({"paths":paths,"tests":tests})
            }
            _ => unreachable!("query parsed by CLI"),
        };
        Ok(json!({"query":kind,"name":name,"answer":answer}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser;

    #[test]
    fn shared_queries_match_fresh_graphs_across_changes_in_package_inputs() {
        crate::precedence::initialize_for_tests();
        let cache = Cache::disabled();
        let mut checks = WorkspaceChecks::new(&cache);
        let mut p = parser::parse(
            "record Seat\n    number as Integer\n\
             function fee(n as Integer) returns Integer\n    return n + 3\n\
             function total(seat as Seat) returns Integer\n    return fee(seat.number)\n\
             function invoice(seat as Seat) returns Integer\n    return total(seat)",
        )
        .expect("shared package");
        for name in ["fee", "total", "invoice"] {
            p.owners.insert(name.into(), "packages.pricing".into());
        }
        let mut compare = |p: &Program| {
            let shared = checks.analyze(p).expect("workspace");
            let fresh = analyze(p, &cache).expect("standalone");
            assert_eq!(shared.definitions, fresh.definitions);
            assert_eq!(shared.behavior, fresh.behavior);
            assert_eq!(shared.checked, fresh.checked);
            shared
        };
        let initial = compare(&p);
        compare(&p);
        // Keep the exact same caller syntax throughout. Changing a leaf body
        // changes transitive behavior, even across an unchanged signature.
        p.functions.extend(
            parser::parse("function fee(n as Integer) returns Integer\n    return n + 4")
                .expect("fee")
                .functions,
        );
        let edit = compare(&p);
        assert_eq!(edit.definitions["total"], initial.definitions["total"]);
        assert_ne!(edit.behavior["invoice"], initial.behavior["invoice"]);

        p.functions.extend(
            parser::parse("function fee(price as Integer) returns Integer\n    return price + 4")
                .expect("signature")
                .functions,
        );
        let renamed = compare(&p);
        assert_ne!(renamed.definitions["total"], edit.definitions["total"]);
        assert_eq!(renamed.definitions["invoice"], edit.definitions["invoice"]);

        p.records.extend(
            parser::parse("record Seat\n    number as Integer\n    row as Text")
                .expect("new layout")
                .records,
        );
        let resized = compare(&p);
        assert_ne!(resized.definitions["total"], renamed.definitions["total"]);
        assert_ne!(
            resized.definitions["invoice"],
            renamed.definitions["invoice"]
        );

        p.functions.extend(
            parser::parse(
                "function fee(price as Integer) returns Integer\n    needs clock\n    return unix_seconds()",
            )
            .expect("clock")
            .functions,
        );
        let fresh = analyze(&p, &cache).err().expect("undeclared clock");
        let shared = checks.analyze(&p).err().expect("undeclared clock");
        assert_eq!(fresh[0].id, "BYG2023");
        assert_eq!(shared[0].id, fresh[0].id);
    }
}
