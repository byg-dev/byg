use crate::model::{
    Action, Diagnostic, Expr, Kind, Program, Projection, Result, Statement, Type, Update,
};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

// Each list exposes an immutable prefix. Appending to the newest prefix may
// fill unused space. Branching from an older prefix needs a fresh buffer.
#[derive(Clone)]
struct List {
    items: Rc<RefCell<Vec<Value>>>,
    length: usize,
    capacity: usize,
    stride: usize,
}

impl List {
    fn append(&self, value: &Value, remaining: &mut usize) -> Result<Self> {
        let mut next = self.clone();
        if self.length == self.capacity || self.items.borrow().len() != self.length {
            next.capacity = (2 * self.length).max(4);
            let bytes = 16 + (next.capacity * self.stride).next_multiple_of(8);
            *remaining = remaining.checked_sub(bytes).ok_or_else(|| {
                Diagnostic::new("BYG3012", "list storage exceeded the bootstrap limit")
            })?;
            next.items = Rc::new(RefCell::new(self.items.borrow()[..self.length].to_vec()));
        }
        next.items.borrow_mut().push(value.clone());
        next.length += 1;
        Ok(next)
    }
}

// Natural alignment of the bootstrap's LLVM fields on all three 64-bit targets.
// Check the native allocation budget independently of the interpreter's Vec.
fn layout(ty: &Type, program: &Program) -> (usize, usize) {
    match ty {
        Type::Bool => (1, 1),
        Type::Integer => (8, 8),
        Type::Text | Type::List(_) => (16, 8),
        Type::Array(item, n) => {
            let (size, alignment) = layout(item, program);
            (size * n, alignment)
        }
        Type::Record(name) => {
            let mut size = 0usize;
            let mut alignment = 1;
            for (_, field) in &program.records[name].fields {
                let (width, align) = layout(field, program);
                size = size.next_multiple_of(align) + width;
                alignment = alignment.max(align);
            }
            (size.next_multiple_of(alignment), alignment)
        }
    }
}

#[derive(Clone)]
enum Value {
    List(List),
    Array(std::rc::Rc<[Value]>),
    Slot(std::rc::Rc<std::cell::RefCell<Value>>),
    Scalar(i64),
    Text(std::rc::Rc<str>),
    Variant(String, Option<Box<Value>>),
    Record(BTreeMap<String, Value>),
}
impl Value {
    fn count(&self) -> usize {
        match self {
            Self::List(list) => list.length,
            Self::Array(items) => items.len(),
            _ => unreachable!("checked collection"),
        }
    }

    fn item(&self, index: usize) -> Option<Self> {
        match self {
            Self::List(list) => (index < list.length).then(|| list.items.borrow()[index].clone()),
            Self::Array(items) => items.get(index).cloned(),
            _ => unreachable!("checked collection"),
        }
    }

    fn scalar(self) -> i64 {
        match self {
            Self::Scalar(n) => n,
            Self::Slot(_)
            | Self::Array(_)
            | Self::List(_)
            | Self::Record(_)
            | Self::Text(_)
            | Self::Variant(..) => {
                unreachable!("checked scalar")
            }
        }
    }
}
pub struct Interpreter<'a> {
    program: &'a Program,
    input: Option<std::rc::Rc<str>>,
    test_clock: bool,
    text_remaining: usize,
    list_remaining: usize,
    fuel: u64,
    depth: usize,
}
impl<'a> Interpreter<'a> {
    pub fn new(program: &'a Program) -> Self {
        Self {
            program,
            input: Some("".into()),
            test_clock: false,
            text_remaining: crate::TEXT_REGION_BYTES,
            list_remaining: 8 * 1024 * 1024,
            fuel: 1_000_000,
            depth: 0,
        }
    }
    // Only the explicit interpret command may read from the user's stream.
    // Embedded generators, request handlers and test suites never inherit it.
    pub fn for_cli(program: &'a Program) -> Self {
        Self {
            input: None,
            // Explicit runs also interpret the compiler on complete modules.
            // Keep the smaller default for embedded programs and tests.
            fuel: 4_000_000,
            ..Self::new(program)
        }
    }
    pub fn for_test(program: &'a Program) -> Self {
        Self {
            test_clock: true,
            ..Self::new(program)
        }
    }
    fn read_input(&mut self) -> Result<Value> {
        use std::io::Read;
        use std::sync::mpsc::{self, RecvTimeoutError};
        use std::time::Duration;
        const LIMIT: usize = 1024 * 1024;
        if let Some(text) = &self.input {
            return Ok(Value::Text(text.clone()));
        }
        let invalid = || Diagnostic::new("BYG3009", "invalid or unavailable standard input");
        // A pipe can remain open indefinitely. Keep the one-shot CLI able
        // to report cancellation even when the OS restarts a blocking read.
        let (sender, receiver) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("byg-input".into())
            .spawn(move || {
                let mut text = String::new();
                let result = std::io::stdin()
                    .lock()
                    .take((LIMIT + 1) as u64)
                    .read_to_string(&mut text);
                let _ = sender.send(result.map(|_| text));
            })?;
        let text = loop {
            if crate::cancelled() {
                return Err(Diagnostic::new("BYG9006", "cancelled"));
            }
            match receiver.recv_timeout(Duration::from_millis(20)) {
                Ok(Ok(text)) => break text,
                Err(RecvTimeoutError::Timeout) => continue,
                _ => return Err(invalid()),
            }
        };
        if text.len() > LIMIT || text.contains('\0') {
            return Err(invalid());
        }
        let value = self.input.insert(text.into());
        Ok(Value::Text(value.clone()))
    }
    pub fn main_value(&mut self, inputs: &[String]) -> Result<serde_json::Value> {
        let values = inputs
            .iter()
            .map(|s| Value::Text(s.as_str().into()))
            .collect::<Vec<_>>();
        match self.invoke("main", &values)? {
            Value::Text(s) => Ok(s.as_ref().into()),
            Value::Scalar(n) => Ok(n.into()),
            Value::Slot(_)
            | Value::Array(_)
            | Value::List(_)
            | Value::Record(_)
            | Value::Variant(..) => {
                unreachable!("checked main result")
            }
        }
    }
    pub fn compiler_text(&mut self, name: &str) -> Result<String> {
        self.generate_text(name, &[])
    }
    pub fn generate_text(&mut self, name: &str, inputs: &[&str]) -> Result<String> {
        use crate::model::{Access, Type};
        let invalid = || {
            Diagnostic::new(
                "BYG9007",
                "expected a pure text generator matching the supplied parameters",
            )
        };
        let f = self.program.functions.get(name).ok_or_else(invalid)?;
        if f.params.len() != inputs.len()
            || f.params
                .iter()
                .any(|(name, ty)| *ty != Type::Text || f.access.get(name) != Some(&Access::Read))
            || f.has_effects()
            || !f.fails.is_empty()
            || f.result != crate::model::Type::Text
        {
            return Err(invalid());
        }
        let args = inputs
            .iter()
            .map(|text| Value::Text((*text).into()))
            .collect::<Vec<_>>();
        let Value::Text(value) = self.invoke(name, &args)? else {
            return Err(invalid());
        };
        Ok(value.to_string())
    }
    pub fn valid_resource_id(&mut self, id: &str) -> Result<bool> {
        self.invoke("valid_resource_id", &[Value::Text(id.into())])
            .map(|value| value.scalar() == 1)
    }
    pub fn valid_uuid4(&mut self, id: &str) -> Result<bool> {
        self.invoke("valid_uuid4", &[Value::Text(id.into())])
            .map(|value| value.scalar() == 1)
    }
    pub fn admission_allows(&mut self, used: bool, history: &str, action: &str) -> Result<bool> {
        let args = [
            Value::Scalar(i64::from(used)),
            Value::Text(history.into()),
            Value::Text(action.into()),
        ];
        self.invoke("admission_allows", &args)
            .map(|value| value.scalar() == 1)
    }
    pub fn admission_outcome(&mut self, used: bool, history: &str) -> Result<String> {
        let args = [
            Value::Scalar(i64::from(used)),
            Value::Variant(history.into(), None),
        ];
        match self.invoke("outcome", &args)? {
            Value::Text(action) => Ok(action.to_string()),
            _ => Err(Diagnostic::new("BYG9007", "invalid admission binding")),
        }
    }
    pub fn matches_resource(&mut self, name: &str, shape: &str) -> Result<bool> {
        self.invoke(
            "matches_resource",
            &[Value::Text(name.into()), Value::Text(shape.into())],
        )
        .map(|value| value.scalar() == 1)
    }
    pub fn operator_rank(&mut self, operator: &str) -> Result<i64> {
        self.invoke("rank", &[Value::Text(operator.into())])
            .map(Value::scalar)
    }
    pub fn call(&mut self, name: &str, args: &[i64]) -> Result<i64> {
        let values: Vec<_> = args.iter().copied().map(Value::Scalar).collect();
        self.invoke(name, &values).map(Value::scalar)
    }
    fn invoke(&mut self, name: &str, args: &[Value]) -> Result<Value> {
        self.invoke_body(name, args)
            .map_err(|error| error.located(self.program, name))
    }
    fn invoke_body(&mut self, name: &str, args: &[Value]) -> Result<Value> {
        let f = &self.program.functions[name];
        let mut vars: BTreeMap<_, _> = f
            .params
            .iter()
            .map(|(n, _)| n.clone())
            .zip(args.iter().cloned())
            .collect();
        let result = self
            .block(&f.body, &mut vars)?
            .ok_or_else(|| Diagnostic::new("BYG9009", "function fell through"))?;
        for s in &f.body {
            if matches!(s.action, Action::Ensure) {
                vars.insert("result".into(), result.clone());
                if self.eval(&s.expr, &vars, s.line)?.scalar() == 0 {
                    return Err(Diagnostic::new("BYG3006", "postcondition failed")
                        .at(s.line, s.expr.column));
                }
            }
        }
        Ok(result)
    }
    // Resolve each index once, in source order. Finish all bounds checks
    // before running the right side, and defer copy-on-write until it succeeds.
    fn assign(
        &mut self,
        name: &str,
        path: &[Projection],
        update: Update,
        statement: &Statement,
        vars: &BTreeMap<String, Value>,
    ) -> Result<()> {
        let Value::Slot(slot) = &vars[name] else {
            unreachable!("checked mutable binding")
        };
        // Allocate index storage only for paths with multiple subscripts.
        let mut first_index = None;
        let mut more_indices = Vec::new();
        let previous = if !path.is_empty() || update != Update::Replace {
            let root = slot.borrow();
            let mut current = &*root;
            for step in path {
                current = match (current, step) {
                    (Value::Record(fields), Projection::Field(field, _)) => &fields[field],
                    (Value::Array(items), Projection::Index(index)) => {
                        let pos = self.eval(index, vars, statement.line)?.scalar() as usize;
                        if first_index.is_none() {
                            first_index = Some(pos);
                        } else {
                            more_indices.push(pos);
                        }
                        items.get(pos).ok_or_else(|| {
                            Diagnostic::new("BYG3005", "array index outside bounds")
                                .at(statement.line, index.column)
                        })?
                    }
                    _ => unreachable!("checked assignment path"),
                };
            }
            match (update, current) {
                (Update::Replace, _) => None,
                (_, Value::Scalar(n)) => Some(*n),
                _ => unreachable!("checked integer target"),
            }
        } else {
            None
        };
        let mut value = self.eval(&statement.expr, vars, statement.line)?;
        if let Some(old) = previous {
            let amount = value.scalar();
            let adjusted = match update {
                Update::Increase => old.checked_add(amount),
                Update::Decrease => old.checked_sub(amount),
                Update::Replace => unreachable!("checked adjustment"),
            };
            value = Value::Scalar(adjusted.ok_or_else(|| {
                Diagnostic::new("BYG3002", "integer overflow")
                    .at(statement.line, statement.expr.column)
            })?);
        }
        let mut root = slot.borrow_mut();
        let mut target = &mut *root;
        let mut positions = first_index.into_iter().chain(more_indices);
        for step in path {
            target = match (target, step) {
                (Value::Record(fields), Projection::Field(field, _)) => {
                    fields.get_mut(field).expect("checked field")
                }
                (Value::Array(items), Projection::Index(_)) => {
                    &mut std::rc::Rc::make_mut(items)[positions.next().expect("checked index")]
                }
                _ => unreachable!("checked assignment path"),
            };
        }
        *target = value;
        Ok(())
    }

    fn block(
        &mut self,
        body: &[Statement],
        vars: &mut BTreeMap<String, Value>,
    ) -> Result<Option<Value>> {
        let mut locals = Vec::new();
        for s in body {
            if matches!(s.action, Action::Ensure) {
                continue;
            }
            if let Action::While(inner) = &s.action {
                while self.eval(&s.expr, vars, s.line)?.scalar() != 0 {
                    if let Some(value) = self.block(inner, vars)? {
                        return Ok(Some(value));
                    }
                }
                continue;
            }
            if let Action::Attempt(arms) = &s.action {
                let Kind::Call(name, args) = &s.expr.kind else {
                    unreachable!("checked attempt")
                };
                let values = args
                    .iter()
                    .map(|arg| self.eval(arg, vars, s.line))
                    .collect::<Result<Vec<_>>>()?;
                let (case, result) = match self.invoke(name, &values) {
                    Ok(value) => ("Success".to_owned(), Some(value)),
                    Err(err) => match err.failure {
                        Some(reason) => (format!("{reason:?}"), None),
                        None => return Err(err),
                    },
                };
                let arm = arms
                    .iter()
                    .find(|arm| arm.case == case)
                    .expect("exhaustive attempt");
                if let (Some(n), Some(value)) = (&arm.binding, result) {
                    vars.insert(n.clone(), value);
                }
                return self.block(&arm.body, vars);
            }
            if let Action::Set(name, path, update) = &s.action {
                self.assign(name, path, *update, s, vars)?;
                continue;
            }
            let value = self.eval(&s.expr, vars, s.line)?;
            match &s.action {
                Action::Let(n) | Action::Variable(n) => {
                    locals.push(n);
                    let value = if matches!(s.action, Action::Variable(_)) {
                        Value::Slot(std::rc::Rc::new(std::cell::RefCell::new(value)))
                    } else {
                        value
                    };
                    vars.insert(n.clone(), value);
                }
                Action::If(yes, no) => {
                    let branch = if value.scalar() != 0 { yes } else { no };
                    if let Some(output) = self.block(branch, vars)? {
                        return Ok(Some(output));
                    }
                }
                Action::For(index, n, body) => {
                    for position in 0..value.count() {
                        if let Some(binding) = index {
                            vars.insert(binding.clone(), Value::Scalar(position as i64));
                        }
                        vars.insert(n.clone(), value.item(position).expect("loop bounds"));
                        if let Some(output) = self.block(body, vars)? {
                            return Ok(Some(output));
                        }
                    }
                    vars.remove(n);
                    if let Some(binding) = index {
                        vars.remove(binding);
                    }
                }
                Action::Match(arms) => {
                    let Value::Variant(case, payload) = value else {
                        unreachable!("checked variant")
                    };
                    let arm = arms
                        .iter()
                        .find(|a| a.case == case)
                        .expect("exhaustive match");
                    if let (Some(n), Some(payload)) = (&arm.binding, payload) {
                        vars.insert(n.clone(), *payload);
                    }
                    return self.block(&arm.body, vars);
                }
                Action::Fail(reason) => return Err(reason.diagnostic().at(s.line, s.expr.column)),
                Action::Set(..) | Action::Attempt(_) => {
                    unreachable!("handled before expression evaluation")
                }
                Action::Require(reason) => {
                    if value.scalar() == 0 {
                        if let Some(reason) = reason {
                            return Err(reason.diagnostic().at(s.line, s.expr.column));
                        }
                        return Err(Diagnostic::new("BYG3001", "precondition failed")
                            .at(s.line, s.expr.column));
                    }
                }
                Action::Return => return Ok(Some(value)),
                Action::Ensure | Action::While(_) => unreachable!(),
            }
        }
        for n in locals {
            vars.remove(n);
        }
        Ok(None)
    }
    fn eval(&mut self, e: &Expr, vars: &BTreeMap<String, Value>, line: usize) -> Result<Value> {
        if self.depth >= 256 {
            return Err(
                Diagnostic::new("BYG9002", "evaluation stack limit exceeded").at(line, e.column),
            );
        }
        self.depth += 1;
        let result = self.step(e, vars, line);
        self.depth -= 1;
        result
    }
    fn step(&mut self, e: &Expr, vars: &BTreeMap<String, Value>, line: usize) -> Result<Value> {
        if self.fuel == 0 || crate::cancelled() {
            return Err(Diagnostic::new(
                "BYG9002",
                "evaluation interrupted or exceeded the step limit",
            )
            .at(line, e.column));
        }
        self.fuel -= 1;
        match &e.kind {
            Kind::EmptyList(ty) => {
                let Type::List(item) = ty else {
                    unreachable!("list constructor")
                };
                Ok(Value::List(List {
                    items: Rc::default(),
                    length: 0,
                    capacity: 0,
                    stride: layout(item, self.program).0,
                }))
            }
            Kind::Array(items) => {
                let values = items
                    .iter()
                    .map(|item| self.eval(item, vars, line))
                    .collect::<Result<Vec<_>>>()?;
                Ok(Value::Array(values.into()))
            }
            Kind::Index(array, index) => {
                let items = self.eval(array, vars, line)?;
                let pos = self.eval(index, vars, line)?.scalar();
                items.item(pos as usize).ok_or_else(|| {
                    Diagnostic::new("BYG3005", "index outside bounds").at(line, e.column)
                })
            }
            Kind::Text(text) => Ok(Value::Text(text.as_str().into())),
            Kind::Number(n) => Ok(Value::Scalar(*n)),
            Kind::Boolean(b) => Ok(Value::Scalar(i64::from(*b))),
            Kind::Access(crate::model::Access::Change, n) => Ok(vars[n].clone()),
            Kind::Name(n) | Kind::Access(_, n) => match &vars[n] {
                Value::Slot(slot) => Ok(slot.borrow().clone()),
                value => Ok(value.clone()),
            },
            Kind::Variant(_, case, payload) => {
                let data = payload
                    .as_ref()
                    .map(|e| self.eval(e, vars, line).map(Box::new))
                    .transpose()?;
                Ok(Value::Variant(case.clone(), data))
            }
            Kind::Construct(_, fields) => {
                let mut values = BTreeMap::new();
                for (n, value) in fields {
                    values.insert(n.clone(), self.eval(value, vars, line)?);
                }
                Ok(Value::Record(values))
            }
            Kind::Field(base, n) => {
                let Value::Record(mut fields) = self.eval(base, vars, line)? else {
                    unreachable!("checked record")
                };
                Ok(fields.remove(n).expect("checked field"))
            }
            Kind::Call(n, args) => {
                let mut values = Vec::new();
                for arg in args {
                    values.push(self.eval(arg, vars, line)?)
                }
                match (n.as_str(), values.as_slice()) {
                    ("read_input", []) => self.read_input().map_err(|d| d.at(line, e.column)),
                    ("unix_seconds", []) => {
                        if self.test_clock {
                            return Ok(Value::Scalar(crate::TEST_EPOCH));
                        }
                        let elapsed = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map_err(|_| {
                                Diagnostic::new("BYG3007", "clock unavailable").at(line, e.column)
                            })?;
                        Ok(Value::Scalar(elapsed.as_secs() as i64))
                    }
                    ("repeat", [value, Value::Scalar(len)]) => {
                        Ok(Value::Array(vec![value.clone(); *len as usize].into()))
                    }
                    ("append", [Value::List(list), value]) => list
                        .append(value, &mut self.list_remaining)
                        .map(Value::List)
                        .map_err(|error| error.at(line, e.column)),
                    ("join", [items]) => {
                        let mut text = String::new();
                        let mut available = self.text_remaining;
                        for i in 0..items.count() {
                            let Some(Value::Text(part)) = items.item(i) else {
                                unreachable!("checked Text array")
                            };
                            if part.len() >= available {
                                return Err(Diagnostic::new(
                                    "BYG3008",
                                    "joined text exceeded the bootstrap limit",
                                )
                                .at(line, e.column));
                            }
                            available -= part.len();
                            text.push_str(&part);
                        }
                        self.text_remaining = available.checked_sub(1).ok_or_else(|| {
                            Diagnostic::new("BYG3008", "joined text exceeded the bootstrap limit")
                                .at(line, e.column)
                        })?;
                        Ok(Value::Text(text.into()))
                    }
                    ("count", [items]) => Ok(Value::Scalar(items.count() as i64)),
                    ("slice", [Value::Text(s), Value::Scalar(start), Value::Scalar(end)]) => s
                        .get(*start as usize..*end as usize)
                        .map(|part| Value::Text(part.into()))
                        .ok_or_else(|| {
                            Diagnostic::new(
                                "BYG3005",
                                "slice needs an ordered range on UTF-8 boundaries",
                            )
                            .at(line, e.column)
                        }),
                    ("byte_count", [Value::Text(s)]) => Ok(Value::Scalar(s.len() as i64)),
                    ("byte_at", [Value::Text(s), Value::Scalar(i)]) => s
                        .as_bytes()
                        .get(*i as usize)
                        .map(|b| Value::Scalar(i64::from(*b)))
                        .ok_or_else(|| {
                            Diagnostic::new("BYG3005", "text byte index outside bounds")
                                .at(line, e.column)
                        }),
                    _ => self.invoke(n, &values),
                }
            }
            Kind::Binary(op, a, b) => {
                let left = self.eval(a, vars, line)?;
                if let Value::Text(text) = left {
                    let Value::Text(other) = self.eval(b, vars, line)? else {
                        unreachable!("checked text comparison")
                    };
                    return Ok(Value::Scalar(i64::from((text == other) == (op == "=="))));
                }
                let l = left.scalar();
                if (op == "and" && l == 0) || (op == "or" && l == 1) {
                    return Ok(Value::Scalar(l));
                }
                let r = self.eval(b, vars, line)?.scalar();
                match op.as_str() {
                    "+" => l.checked_add(r),
                    "-" => l.checked_sub(r),
                    "*" => l.checked_mul(r),
                    "/" => l.checked_div(r),
                    "==" => Some(i64::from(l == r)),
                    "!=" => Some(i64::from(l != r)),
                    "<" => Some(i64::from(l < r)),
                    ">" => Some(i64::from(l > r)),
                    "<=" => Some(i64::from(l <= r)),
                    ">=" => Some(i64::from(l >= r)),
                    "and" | "or" => Some(r),
                    _ => unreachable!(),
                }
                .map(Value::Scalar)
                .ok_or_else(|| {
                    Diagnostic::new("BYG3002", "integer overflow or division by zero")
                        .at(line, e.column)
                })
            }
        }
    }
}
