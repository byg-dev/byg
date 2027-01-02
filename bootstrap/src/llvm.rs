//! Direct LLVM lowering for checked, immutable SSA values.
use crate::check::Graph;
use crate::model::{
    Action, Diagnostic, Expr, Kind, Program, Projection, Result, Statement, Type, Update,
};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

#[derive(Clone)]
struct Value {
    ty: Type,
    operand: String,
}
impl std::fmt::Display for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", self.ty.llvm(), self.operand)
    }
}
// Checked access rules prevent a call from mutating a value while any
// argument reads it. Borrow aggregate storage for the duration of a call.
fn parameter_type(ty: &Type, access: crate::model::Access) -> String {
    if access == crate::model::Access::Change {
        format!("{}*", ty.llvm())
    } else if ty.scalar() {
        ty.llvm()
    } else {
        format!("{}* readonly", ty.llvm())
    }
}

fn return_type(f: &crate::model::Function) -> String {
    let ty = f.result.llvm();
    if f.fails.is_empty() {
        ty
    } else {
        format!("{{i32, {ty}}}")
    }
}

// On AArch64 at -O0, LLVM 14 can disagree about where large aggregate
// returns live. Pass a fresh result slot explicitly, including the status
// of fallible calls. The declaration and definition share this convention.
fn signature_result(f: &crate::model::Function, args: &mut Vec<String>) -> String {
    let ty = return_type(f);
    if f.result.scalar() {
        return ty;
    }
    args.insert(0, format!("{ty}* noalias %destination"));
    "void".into()
}

struct Builder<'a> {
    test_clock: bool,
    indirect_result: bool,
    outcome: Option<String>,
    program: &'a Program,
    vars: BTreeMap<String, Value>,
    text: String,
    slots: BTreeMap<String, Value>,
    allocations: String,
    literals: String,
    next: usize,
    block: String,
}
impl Builder<'_> {
    fn fresh(&mut self) -> String {
        self.next += 1;
        format!("v{}", self.next)
    }
    fn label(&mut self, label: &str) {
        self.block = label.to_owned();
        writeln!(self.text, "{label}:").expect("write string");
    }
    fn emit(&mut self, instruction: String) -> String {
        let name = format!("%{}", self.fresh());
        writeln!(self.text, "  {name} = {instruction}").expect("write string");
        name
    }
    fn branch(&mut self, flag: &str, yes: &str, no: &str) {
        writeln!(self.text, "  br i1 {flag}, label %{yes}, label %{no}").expect("write string")
    }
    fn fail(&mut self, code: &str) {
        let ty = self.outcome.clone().expect("checked propagation");
        let value = self.emit(format!("insertvalue {ty} zeroinitializer, i32 {code}, 0"));
        self.finish(&ty, &value);
    }
    fn finish(&mut self, ty: &str, value: &str) {
        if self.indirect_result {
            writeln!(
                self.text,
                "  store {ty} {value}, {ty}* %destination\n  ret void"
            )
            .expect("write string");
        } else {
            writeln!(self.text, "  ret {ty} {value}").expect("write string");
        }
    }
    fn guard(&mut self, bad: &str) {
        let cont = self.fresh();
        self.branch(bad, "arithmetic", &cont);
        self.label(&cont);
    }
    // Allocate once in the entry block, even when indexed in a nested loop.
    fn snapshot(&mut self, array: &Value) -> String {
        let slot = format!("%{}", self.fresh());
        let ty = array.ty.llvm();
        writeln!(self.allocations, "  {slot} = alloca {ty}").expect("write string");
        writeln!(self.text, "  store {array}, {ty}* {slot}").expect("write string");
        slot
    }
    // Emit a counted fill, keeping IR size independent of the array length.
    fn repeat(&mut self, item: Value, len: usize) -> Value {
        let ty = Type::Array(Box::new(item.ty.clone()), len);
        let array = ty.llvm();
        let slot = format!("%{}", self.fresh());
        writeln!(self.allocations, "  {slot} = alloca {array}").expect("write string");
        let from = self.block.clone();
        let fill = self.fresh();
        let done = self.fresh();
        let next = self.fresh();
        self.jump(&fill);
        self.label(&fill);
        let index = self.emit(format!("phi i64 [0, %{from}], [%{next}, %{fill}]"));
        let target = self.emit(format!(
            "getelementptr {array}, {array}* {slot}, i64 0, i64 {index}"
        ));
        writeln!(self.text, "  store {item}, {}* {target}", item.ty.llvm()).expect("write string");
        writeln!(self.text, "  %{next} = add i64 {index}, 1").expect("write string");
        let more = self.emit(format!("icmp ult i64 %{next}, {len}"));
        self.branch(&more, &fill, &done);
        self.label(&done);
        Value {
            ty,
            operand: self.emit(format!("load {array}, {array}* {slot}")),
        }
    }
    fn append(&mut self, list: Value, value: Value) -> Value {
        let item = value.ty.llvm();
        let base = self.emit(format!("extractvalue {list}, 0"));
        let len = self.emit(format!("extractvalue {list}, 1"));
        let bytes = self.emit(format!("bitcast {item}* {base} to i8*"));
        let width =
            format!("ptrtoint ({item}* getelementptr ({item}, {item}* null, i64 1) to i64)");
        let grown = self.emit(format!(
            "call i8* @runtime.grow(i8* {bytes}, i64 {len}, i64 {width})"
        ));
        let data = self.emit(format!("bitcast i8* {grown} to {item}*"));
        let slot = self.emit(format!("getelementptr {item}, {item}* {data}, i64 {len}"));
        writeln!(self.text, "  store {value}, {item}* {slot}").expect("write string");
        let next = self.emit(format!("add i64 {len}, 1"));
        let ty = list.ty.llvm();
        let head = self.emit(format!("insertvalue {ty} undef, {item}* {data}, 0"));
        Value {
            ty: list.ty,
            operand: self.emit(format!("insertvalue {ty} {head}, i64 {next}, 1")),
        }
    }

    fn length(&mut self, collection: &Value) -> String {
        match &collection.ty {
            Type::Array(_, len) => len.to_string(),
            Type::List(_) => {
                let ty = collection.ty.llvm();
                let list = self.emit(format!("load {ty}, {ty}* {}", collection.operand));
                self.emit(format!("extractvalue {ty} {list}, 1"))
            }
            _ => unreachable!("checked collection"),
        }
    }

    fn checked_index(&mut self, collection: &Value, index: &Expr) -> String {
        let idx = self.expr(index);
        let len = self.length(collection);
        let valid = self.emit(format!("icmp ult {idx}, {len}"));
        let cont = self.fresh();
        self.branch(&valid, &cont, "bounds");
        self.label(&cont);
        idx.operand
    }
    fn element(&mut self, array: &Type, slot: &str, index: &str) -> Value {
        let address = self.element_address(array, slot, index);
        let kind = address.ty.llvm();
        Value {
            ty: address.ty,
            operand: self.emit(format!("load {kind}, {kind}* {}", address.operand)),
        }
    }
    fn element_address(&mut self, array: &Type, slot: &str, index: &str) -> Value {
        if let Type::List(item) = array {
            let ty = array.llvm();
            let list = self.emit(format!("load {ty}, {ty}* {slot}"));
            let data = self.emit(format!("extractvalue {ty} {list}, 0"));
            let kind = item.llvm();
            return Value {
                ty: *item.clone(),
                operand: self.emit(format!("getelementptr {kind}, {kind}* {data}, i64 {index}")),
            };
        }
        let Type::Array(item, _) = array else {
            unreachable!("checked array")
        };
        let ty = array.llvm();
        let pointer = self.emit(format!(
            "getelementptr {ty}, {ty}* {slot}, i64 0, i64 {index}"
        ));
        Value {
            ty: *item.clone(),
            operand: pointer,
        }
    }
    // Resolve the root before evaluating any index. A fallback to a temporary
    // must not replay side effects. A stored path only loads its final field.
    fn address(&mut self, e: &Expr) -> Option<Value> {
        match &e.kind {
            Kind::Name(name) | Kind::Access(_, name) => self.slots.get(name).cloned(),
            Kind::Field(base, name) => {
                let base = self.address(base)?;
                Some(self.field_address(&base, name))
            }
            Kind::Index(base, index) => {
                let base = self.address(base)?;
                let idx = self.checked_index(&base, index);
                Some(self.element_address(&base.ty, &base.operand, &idx))
            }
            _ => None,
        }
    }
    fn field_address(&mut self, base: &Value, name: &str) -> Value {
        let Type::Record(record) = &base.ty else {
            unreachable!("checked record")
        };
        let (index, (_, ty)) = self.program.records[record]
            .fields
            .iter()
            .enumerate()
            .find(|(_, (field, _))| field == name)
            .expect("checked field");
        let kind = base.ty.llvm();
        Value {
            ty: ty.clone(),
            operand: self.emit(format!(
                "getelementptr {kind}, {kind}* {}, i32 0, i32 {index}",
                base.operand
            )),
        }
    }

    fn borrow(&mut self, e: &Expr) -> Value {
        self.address(e).unwrap_or_else(|| {
            let value = self.expr(e);
            Value {
                operand: self.snapshot(&value),
                ty: value.ty,
            }
        })
    }

    fn call(&mut self, n: &str, args: &[Expr]) -> (String, String) {
        let mut args = args
            .iter()
            .zip(&self.program.functions[n].params)
            .map(|(arg, (_, ty))| {
                if !ty.scalar() || matches!(arg.kind, Kind::Access(crate::model::Access::Change, _))
                {
                    let slot = self.borrow(arg);
                    format!("{}* {}", ty.llvm(), slot.operand)
                } else {
                    self.expr(arg).to_string()
                }
            })
            .collect::<Vec<_>>();
        let f = &self.program.functions[n];
        let result = return_type(f);
        let call = if f.result.scalar() {
            self.emit(format!("call {result} @byg_{n}({})", args.join(", ")))
        } else {
            let slot = format!("%{}", self.fresh());
            writeln!(self.allocations, "  {slot} = alloca {result}").expect("write string");
            args.insert(0, format!("{result}* {slot}"));
            writeln!(self.text, "  call void @byg_{n}({})", args.join(", ")).expect("write string");
            self.emit(format!("load {result}, {result}* {slot}"))
        };
        (result, call)
    }
    fn expr(&mut self, e: &Expr) -> Value {
        match &e.kind {
            Kind::EmptyList(ty) => Value {
                ty: ty.clone(),
                operand: "zeroinitializer".into(),
            },
            Kind::Call(n, args) if n == "append" => {
                let list = self.expr(&args[0]);
                let value = self.expr(&args[1]);
                self.append(list, value)
            }
            Kind::Array(items) => {
                let first = self.expr(&items[0]);
                let ty = Type::Array(Box::new(first.ty.clone()), items.len());
                let mut operand = self.emit(format!("insertvalue {} undef, {first}, 0", ty.llvm()));
                for (i, item) in items.iter().enumerate().skip(1) {
                    let v = self.expr(item);
                    operand = self.emit(format!("insertvalue {} {operand}, {v}, {i}", ty.llvm()));
                }
                Value { ty, operand }
            }
            Kind::Index(array, index) => {
                let slot = self.borrow(array);
                let idx = self.checked_index(&slot, index);
                self.element(&slot.ty, &slot.operand, &idx)
            }
            Kind::Call(n, _) if n == "read_input" => Value {
                ty: Type::Text,
                operand: self.emit("call %byg.text @runtime.read_input()".into()),
            },
            Kind::Call(n, _) if n == "unix_seconds" => {
                let operand = if self.test_clock {
                    crate::TEST_EPOCH.to_string()
                } else {
                    let seconds = self.emit("call i64 @time(i64* null)".into());
                    let valid = self.emit(format!("icmp sge i64 {seconds}, 0"));
                    let next = self.fresh();
                    let unavailable = self.fresh();
                    self.branch(&valid, &next, &unavailable);
                    self.label(&unavailable);
                    self.text
                        .push_str("  call void @exit(i32 45)\n  unreachable\n");
                    self.label(&next);
                    seconds
                };
                Value {
                    ty: Type::Integer,
                    operand,
                }
            }
            Kind::Call(n, args) if n == "repeat" => {
                let item = self.expr(&args[0]);
                let Kind::Number(len) = args[1].kind else {
                    unreachable!("checked count")
                };
                self.repeat(item, len as usize)
            }
            Kind::Call(n, args) if n == "join" => {
                let array = self.borrow(&args[0]);
                let len = self.length(&array);
                let first = self.element_address(&array.ty, &array.operand, "0").operand;
                Value {
                    ty: Type::Text,
                    operand: self.emit(format!(
                        "call %byg.text @runtime.join(%byg.text* {first}, i64 {len})"
                    )),
                }
            }
            Kind::Call(n, args) if n == "count" => {
                let array = self.borrow(&args[0]);
                Value {
                    ty: Type::Integer,
                    operand: self.length(&array),
                }
            }
            Kind::Text(text) => {
                let symbol = self.fresh();
                let len = text.len() + 1;
                write!(
                    self.literals,
                    "@{symbol} = private unnamed_addr constant [{len} x i8] c\""
                )
                .expect("write string");
                for b in text.bytes() {
                    write!(self.literals, "\\{b:02X}").expect("write string")
                }
                self.literals.push_str("\\00\"\n");
                Value {
                    ty: Type::Text,
                    operand: format!(
                        "{{ i8* getelementptr ([{len} x i8], [{len} x i8]* @{symbol}, i64 0, i64 0), i64 {} }}",
                        text.len()
                    ),
                }
            }
            Kind::Number(n) => Value {
                ty: Type::Integer,
                operand: n.to_string(),
            },
            Kind::Boolean(b) => Value {
                ty: Type::Bool,
                operand: b.to_string(),
            },
            Kind::Name(n) | Kind::Access(_, n) => {
                if let Some(slot) = self.slots.get(n) {
                    let ty = slot.ty.clone();
                    let kind = ty.llvm();
                    Value {
                        ty,
                        operand: self.emit(format!("load {kind}, {kind}* {}", slot.operand)),
                    }
                } else {
                    self.vars[n].clone()
                }
            }
            Kind::Call(n, args) if n == "slice" => {
                let text = self.expr(&args[0]);
                let start = self.expr(&args[1]);
                let end = self.expr(&args[2]);
                let operand = self.emit(format!(
                    "call %byg.text @runtime.slice({text}, {start}, {end})"
                ));
                Value {
                    ty: Type::Text,
                    operand,
                }
            }
            Kind::Call(n, args) if matches!(n.as_str(), "byte_count" | "byte_at") => {
                let arguments = args
                    .iter()
                    .map(|arg| self.expr(arg).to_string())
                    .collect::<Vec<_>>()
                    .join(", ");
                Value {
                    ty: Type::Integer,
                    operand: self.emit(format!("call i64 @runtime.{n}({arguments})")),
                }
            }
            Kind::Call(n, args) => {
                let f = &self.program.functions[n];
                let ty = f.result.clone();
                let (result, call) = self.call(n, args);
                if f.fails.is_empty() {
                    return Value { ty, operand: call };
                }
                let code = self.emit(format!("extractvalue {result} {call}, 0"));
                let ok = self.emit(format!("icmp eq i32 {code}, 0"));
                let success = self.fresh();
                let failed = self.fresh();
                self.branch(&ok, &success, &failed);
                self.label(&failed);
                self.fail(&code);
                self.label(&success);
                Value {
                    ty,
                    operand: self.emit(format!("extractvalue {result} {call}, 1")),
                }
            }
            Kind::Variant(name, case, payload) => {
                let ty = Type::Record(name.clone());
                let index = self.program.records[name]
                    .fields
                    .iter()
                    .position(|(n, _)| n == case)
                    .expect("checked case");
                let mut operand = self.emit(format!(
                    "insertvalue {} zeroinitializer, i64 {index}, 0",
                    ty.llvm()
                ));
                if let Some(expr) = payload {
                    let value = self.expr(expr);
                    operand = self.emit(format!(
                        "insertvalue {} {operand}, {value}, {index}",
                        ty.llvm()
                    ));
                }
                Value { ty, operand }
            }
            Kind::Construct(n, fields) => {
                let ty = Type::Record(n.clone());
                let mut operand = "undef".to_owned();
                for (i, (_, expr)) in fields.iter().enumerate() {
                    let v = self.expr(expr);
                    operand = self.emit(format!("insertvalue {} {operand}, {v}, {i}", ty.llvm()));
                }
                Value { ty, operand }
            }
            Kind::Field(base, name) => {
                if let Some(slot) = self.address(e) {
                    let kind = slot.ty.llvm();
                    return Value {
                        ty: slot.ty,
                        operand: self.emit(format!("load {kind}, {kind}* {}", slot.operand)),
                    };
                }
                let base = self.expr(base);
                let Type::Record(n) = &base.ty else {
                    unreachable!("checked record")
                };
                let (index, (_, ty)) = self.program.records[n]
                    .fields
                    .iter()
                    .enumerate()
                    .find(|(_, (field, _))| field == name)
                    .expect("checked field");
                Value {
                    ty: ty.clone(),
                    operand: self.emit(format!("extractvalue {base}, {index}")),
                }
            }
            Kind::Binary(op, left, right) => {
                let l = self.expr(left);
                if op == "and" || op == "or" {
                    let from = self.block.clone();
                    let rhs = self.fresh();
                    let end = self.fresh();
                    if op == "and" {
                        self.branch(&l.operand, &rhs, &end)
                    } else {
                        self.branch(&l.operand, &end, &rhs)
                    }
                    self.label(&rhs);
                    let r = self.expr(right);
                    let last = self.block.clone();
                    writeln!(self.text, "  br label %{end}").expect("write string");
                    self.label(&end);
                    return Value {
                        ty: Type::Bool,
                        operand: self.emit(format!(
                            "phi i1 [ {}, %{from} ], [ {}, %{last} ]",
                            l.operand, r.operand
                        )),
                    };
                }
                let r = self.expr(right);
                if l.ty == Type::Text {
                    let cmp = self.emit(format!("call i32 @runtime.compare({l}, {r})"));
                    let pred = if op == "==" { "eq" } else { "ne" };
                    return Value {
                        ty: Type::Bool,
                        operand: self.emit(format!("icmp {pred} i32 {cmp}, 0")),
                    };
                }
                let operand = match op.as_str() {
                    "+" | "-" | "*" => {
                        let intrinsic = match op.as_str() {
                            "+" => "sadd",
                            "-" => "ssub",
                            _ => "smul",
                        };
                        self.checked_arithmetic(intrinsic, &l, &r)
                    }
                    "/" => {
                        let zero = self.emit(format!("icmp eq {r}, 0"));
                        let min = self.emit(format!("icmp eq {l}, -9223372036854775808"));
                        let negative = self.emit(format!("icmp eq {r}, -1"));
                        let overflow = self.emit(format!("and i1 {min}, {negative}"));
                        let invalid = self.emit(format!("or i1 {zero}, {overflow}"));
                        self.guard(&invalid);
                        self.emit(format!("sdiv {l}, {}", r.operand))
                    }
                    _ => {
                        let pred = match op.as_str() {
                            "==" => "eq",
                            "!=" => "ne",
                            "<" => "slt",
                            ">" => "sgt",
                            "<=" => "sle",
                            ">=" => "sge",
                            _ => unreachable!(),
                        };
                        return Value {
                            ty: Type::Bool,
                            operand: self.emit(format!("icmp {pred} {l}, {}", r.operand)),
                        };
                    }
                };
                Value {
                    ty: Type::Integer,
                    operand,
                }
            }
        }
    }
    fn checked_arithmetic(&mut self, intrinsic: &str, l: &Value, r: &Value) -> String {
        let pair = self.emit(format!(
            "call {{i64,i1}} @llvm.{intrinsic}.with.overflow.i64({l}, {r})"
        ));
        let overflow = self.emit(format!("extractvalue {{i64,i1}} {pair}, 1"));
        self.guard(&overflow);
        self.emit(format!("extractvalue {{i64,i1}} {pair}, 0"))
    }

    fn jump(&mut self, dest: &str) {
        writeln!(self.text, "  br label %{dest}").expect("write string")
    }
    fn store(&mut self, name: &str, v: &Value) {
        writeln!(
            self.text,
            "  store {v}, {}* {}",
            v.ty.llvm(),
            self.slots[name].operand
        )
        .expect("write string")
    }
    // A terminating block already emitted a return on every outgoing path.
    fn statements(&mut self, body: &[Statement], ensures: &[&Expr]) -> bool {
        let outer = self.vars.clone();
        let slots = self.slots.clone();
        let mut terminated = false;
        for s in body {
            if matches!(s.action, Action::Ensure) {
                continue;
            }
            if let Action::While(inner) = &s.action {
                let test = self.fresh();
                let start = self.fresh();
                let end = self.fresh();
                self.jump(&test);
                self.label(&test);
                let cond = self.expr(&s.expr);
                self.branch(&cond.operand, &start, &end);
                self.label(&start);
                if !self.statements(inner, ensures) {
                    self.jump(&test)
                }
                self.label(&end);
                continue;
            }
            if let Action::Attempt(arms) = &s.action {
                let Kind::Call(name, args) = &s.expr.kind else {
                    unreachable!("checked attempt")
                };
                let (result, call) = self.call(name, args);
                let tag = self.emit(format!("extractvalue {result} {call}, 0"));
                let invalid = self.fresh();
                writeln!(self.text, "  switch i32 {tag}, label %{invalid} [")
                    .expect("write string");
                let mut destinations = Vec::new();
                for arm in arms {
                    let code = if arm.case == "Success" {
                        0
                    } else {
                        crate::failure::Failure::from_name(&arm.case).expect("checked reason")
                            as i32
                    };
                    let label = self.fresh();
                    writeln!(self.text, "    i32 {code}, label %{label}").expect("write string");
                    destinations.push((label, arm));
                }
                self.text.push_str("  ]\n");
                self.label(&invalid);
                self.text.push_str("  unreachable\n");
                for (label, arm) in destinations {
                    self.label(&label);
                    if let Some(n) = &arm.binding {
                        let operand = self.emit(format!("extractvalue {result} {call}, 1"));
                        self.vars.insert(
                            n.clone(),
                            Value {
                                ty: self.program.functions[name].result.clone(),
                                operand,
                            },
                        );
                    }
                    self.statements(&arm.body, ensures);
                    if let Some(n) = &arm.binding {
                        self.vars.remove(n);
                    }
                }
                terminated = true;
                break;
            }
            if let Action::Set(name, path, update) = &s.action {
                let mut slot = self.slots[name].clone();
                for step in path {
                    slot = match step {
                        Projection::Field(field, _) => self.field_address(&slot, field),
                        Projection::Index(index) => {
                            let idx = self.checked_index(&slot, index);
                            self.element_address(&slot.ty, &slot.operand, &idx)
                        }
                    };
                }
                let v = match update {
                    Update::Replace => self.expr(&s.expr),
                    Update::Increase | Update::Decrease => {
                        let before = Value {
                            ty: Type::Integer,
                            operand: self.emit(format!("load i64, i64* {}", slot.operand)),
                        };
                        let amount = self.expr(&s.expr);
                        let intrinsic = if *update == Update::Increase {
                            "sadd"
                        } else {
                            "ssub"
                        };
                        Value {
                            ty: Type::Integer,
                            operand: self.checked_arithmetic(intrinsic, &before, &amount),
                        }
                    }
                };
                writeln!(self.text, "  store {v}, {}* {}", v.ty.llvm(), slot.operand)
                    .expect("write string");
                continue;
            }
            let v = self.expr(&s.expr);
            match &s.action {
                Action::Let(name) if v.ty.scalar() => {
                    self.vars.insert(name.clone(), v);
                }
                Action::Let(name) | Action::Variable(name) => {
                    let operand = format!("%{}", self.fresh());
                    writeln!(self.allocations, "  {operand} = alloca {}", v.ty.llvm())
                        .expect("write string");
                    self.slots.insert(
                        name.clone(),
                        Value {
                            ty: v.ty.clone(),
                            operand,
                        },
                    );
                    self.store(name, &v);
                }
                Action::Set(..) | Action::Attempt(_) => {
                    unreachable!("handled before expression evaluation")
                }
                Action::Fail(reason) => {
                    self.fail(&(*reason as i32).to_string());
                    terminated = true;
                    break;
                }
                Action::Require(reason) => {
                    let next = self.fresh();
                    if let Some(reason) = reason {
                        let failed = self.fresh();
                        self.branch(&v.operand, &next, &failed);
                        self.label(&failed);
                        self.fail(&(*reason as i32).to_string());
                    } else {
                        self.branch(&v.operand, &next, "precondition");
                    }
                    self.label(&next);
                }
                Action::Ensure => unreachable!(),
                Action::Return => {
                    if !ensures.is_empty() {
                        self.vars.insert("result".into(), v.clone());
                        for contract in ensures {
                            let ok = self.expr(contract);
                            let pass = self.fresh();
                            self.branch(&ok.operand, &pass, "postcondition");
                            self.label(&pass)
                        }
                    }
                    if let Some(outcome) = self.outcome.clone() {
                        let result =
                            self.emit(format!("insertvalue {outcome} zeroinitializer, {v}, 1"));
                        self.finish(&outcome, &result);
                    } else {
                        self.finish(&v.ty.llvm(), &v.operand);
                    }
                    terminated = true;
                    break;
                }
                Action::For(position, name, body) => {
                    let len = match &v.ty {
                        Type::Array(_, len) => len.to_string(),
                        Type::List(_) => self.emit(format!("extractvalue {v}, 1")),
                        _ => unreachable!("checked collection"),
                    };
                    let slot = self.snapshot(&v);
                    let from = self.block.clone();
                    let test = self.fresh();
                    let start = self.fresh();
                    let step = self.fresh();
                    let end = self.fresh();
                    let next = self.fresh();
                    self.jump(&test);
                    self.label(&test);
                    let index = self.emit(format!("phi i64 [0, %{from}], [%{next}, %{step}]"));
                    let valid = self.emit(format!("icmp ult i64 {index}, {len}"));
                    self.branch(&valid, &start, &end);
                    self.label(&start);
                    let item = self.element(&v.ty, &slot, &index);
                    if let Some(binding) = position {
                        self.vars.insert(
                            binding.clone(),
                            Value {
                                ty: Type::Integer,
                                operand: index.clone(),
                            },
                        );
                    }
                    self.vars.insert(name.clone(), item);
                    if !self.statements(body, ensures) {
                        self.jump(&step);
                    }
                    self.vars.remove(name);
                    if let Some(binding) = position {
                        self.vars.remove(binding);
                    }
                    self.label(&step);
                    writeln!(self.text, "  %{next} = add i64 {index}, 1").expect("write string");
                    self.jump(&test);
                    self.label(&end);
                }
                Action::Match(arms) => {
                    let Type::Record(name) = &v.ty else {
                        unreachable!("checked variant")
                    };
                    let record = &self.program.records[name];
                    let tag = self.emit(format!("extractvalue {v}, 0"));
                    let invalid = self.fresh();
                    let mut destinations = Vec::new();
                    writeln!(self.text, "  switch i64 {tag}, label %{invalid} [")
                        .expect("write string");
                    for arm in arms {
                        let index = record
                            .fields
                            .iter()
                            .position(|(n, _)| n == &arm.case)
                            .expect("checked case");
                        let label = self.fresh();
                        writeln!(self.text, "    i64 {index}, label %{label}")
                            .expect("write string");
                        destinations.push((label, index, arm));
                    }
                    self.text.push_str("  ]\n");
                    self.label(&invalid);
                    self.text.push_str("  unreachable\n");
                    for (label, i, arm) in destinations {
                        self.label(&label);
                        if let Some(n) = &arm.binding {
                            let ty = record.fields[i].1.clone();
                            let operand = self.emit(format!("extractvalue {v}, {i}"));
                            self.vars.insert(n.clone(), Value { ty, operand });
                        }
                        self.statements(&arm.body, ensures);
                        if let Some(n) = &arm.binding {
                            self.vars.remove(n);
                        }
                    }
                    terminated = true;
                    break;
                }
                Action::If(yes, no) => {
                    let then_label = self.fresh();
                    let else_label = self.fresh();
                    let end = self.fresh();
                    self.branch(&v.operand, &then_label, &else_label);
                    self.label(&then_label);
                    let left_returns = self.statements(yes, ensures);
                    if !left_returns {
                        self.jump(&end)
                    }
                    self.label(&else_label);
                    let right_returns = self.statements(no, ensures);
                    if !right_returns {
                        self.jump(&end)
                    }
                    if left_returns && right_returns {
                        terminated = true;
                        break;
                    }
                    self.label(&end)
                }
                Action::While(_) => unreachable!(),
            }
        }
        self.vars = outer;
        self.slots = slots;
        terminated
    }
    fn function(&mut self, n: &str, linkage: &str) {
        let f = &self.program.functions[n];
        let mut args = Vec::new();
        self.outcome = (!f.fails.is_empty()).then(|| return_type(f));
        self.indirect_result = !f.result.scalar();
        self.vars.clear();
        self.slots.clear();
        for (i, (name, ty)) in f.params.iter().enumerate() {
            let v = Value {
                ty: ty.clone(),
                operand: format!("%arg{i}"),
            };
            if !ty.scalar() || f.access[name] == crate::model::Access::Change {
                args.push(format!(
                    "{} {}",
                    parameter_type(ty, f.access[name]),
                    v.operand
                ));
                self.slots.insert(name.clone(), v);
            } else {
                args.push(v.to_string());
                self.vars.insert(name.clone(), v);
            }
        }
        writeln!(
            self.text,
            "define {linkage} {} @byg_{n}({}) {{",
            signature_result(f, &mut args),
            args.join(", ")
        )
        .expect("write string");
        self.label("entry");
        let entry = self.text.len();
        let ensures: Vec<_> = f
            .body
            .iter()
            .filter(|s| matches!(s.action, Action::Ensure))
            .map(|s| &s.expr)
            .collect();
        self.statements(&f.body, &ensures);
        self.text.insert_str(entry, &self.allocations);
        self.allocations.clear();
        self.text.push_str("postcondition:\n  call void @exit(i32 44)\n  unreachable\nbounds:\n  call void @exit(i32 43)\n  unreachable\nprecondition:\n  call void @exit(i32 41)\n  unreachable\narithmetic:\n  call void @exit(i32 42)\n  unreachable\n}\n");
    }
}

pub fn lower(p: &Program, graph: &Graph, entry: &str) -> Result<String> {
    module(p, graph, entry, false)
}

pub fn object_ir(p: &Program, graph: &Graph, name: &str) -> Result<String> {
    module(p, graph, name, true)
}

fn builder(p: &Program) -> Builder<'_> {
    Builder {
        program: p,
        test_clock: false,
        indirect_result: false,
        outcome: None,
        vars: BTreeMap::new(),
        text: String::new(),
        next: 0,
        slots: BTreeMap::new(),
        allocations: String::new(),
        literals: String::new(),
        block: String::new(),
    }
}

fn arguments(text: &mut String, count: usize, needs_input: bool) -> Result<String> {
    if count > 0 || needs_input {
        let runtime = crate::parser::parse(include_str!("../../runtime/utf8.byg"))
            .map_err(|_| Diagnostic::new("BYG9007", "cannot parse the Byg runtime"))?;
        crate::check::analyze(&runtime, &crate::cache::Cache::disabled())
            .map_err(|_| Diagnostic::new("BYG9007", "invalid Byg runtime"))?;
        let mut b = builder(&runtime);
        b.function("utf8_step", "internal");
        // The dot keeps runtime symbols outside the user identifier grammar.
        text.push_str(&b.text.replace("@byg_", "@runtime."));
        text.push_str(
            r#"define internal i1 @runtime.valid(i8* %text) {
entry:
  br label %scan
scan:
  %current = phi i8* [ %text, %entry ], [ %next, %more ]
  %state = phi i64 [ 0, %entry ], [ %updated, %more ]
  %byte = load i8, i8* %current
  %end = icmp eq i8 %byte, 0
  br i1 %end, label %done, label %more
more:
  %code = zext i8 %byte to i64
  %updated = call i64 @runtime.utf8_step(i64 %state, i64 %code)
  %next = getelementptr i8, i8* %current, i64 1
  %invalid = icmp slt i64 %updated, 0
  br i1 %invalid, label %bad, label %scan
bad:
  ret i1 false
done:
  %complete = icmp eq i64 %state, 0
  ret i1 %complete
}
"#,
        );
    }
    writeln!(
        text,
        "define i32 @main(i32 %argc, i8** %argv) {{
  %arity = icmp eq i32 %argc, {}
  br i1 %arity, label %input0, label %usage
usage:
  ret i32 2
input0:",
        count + 1
    )
    .expect("write string");
    let mut args = Vec::new();
    for i in 1..=count {
        writeln!(
            text,
            "  %ptr{i} = getelementptr i8*, i8** %argv, i64 {i}
  %arg{i} = load i8*, i8** %ptr{i}
  %valid{i} = call i1 @runtime.valid(i8* %arg{i})
  br i1 %valid{i}, label %input{i}, label %usage
input{i}:"
        )
        .expect("write string");
        writeln!(
            text,
            "  %len{i} = call i64 @strlen(i8* %arg{i})
  %base{i} = insertvalue %byg.text undef, i8* %arg{i}, 0
  %text{i} = insertvalue %byg.text %base{i}, i64 %len{i}, 1"
        )
        .expect("write string");
        args.push(format!("%byg.text %text{i}"));
    }
    Ok(args.join(", "))
}

// Evaluate the checked, embedded Byg generator once per compiler process.
fn runtime_source(source: &str, name: &str) -> Option<String> {
    let program = crate::parser::parse(source).ok()?;
    crate::check::analyze(&program, &crate::cache::Cache::disabled()).ok()?;
    crate::interpreter::Interpreter::new(&program)
        .compiler_text(name)
        .ok()
}

fn text_runtime() -> Result<&'static str> {
    static TEXT: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    TEXT.get_or_init(|| {
        runtime_source(
            include_str!("../../compiler/packages/backend/text.byg"),
            "text_runtime",
        )
    })
    .as_deref()
    .ok_or_else(|| Diagnostic::new("BYG9007", "cannot generate the Byg text runtime"))
}

fn module_header(p: &Program) -> Result<Builder<'_>> {
    let mut b = builder(p);
    b.text = String::from(
        r#"declare {i64,i1} @llvm.sadd.with.overflow.i64(i64,i64)
declare {i64,i1} @llvm.ssub.with.overflow.i64(i64,i64)
declare {i64,i1} @llvm.smul.with.overflow.i64(i64,i64)
declare void @exit(i32) noreturn
declare i64 @time(i64*)
declare i64 @strlen(i8*)
declare i32 @printf(i8*, ...)
@fmt = private constant [6 x i8] c"%lld\0A\00"
"#,
    );
    b.text.push_str(text_runtime()?);
    for (name, r) in &p.records {
        let types = r
            .fields
            .iter()
            .map(|(_, ty)| ty.llvm())
            .collect::<Vec<_>>()
            .join(", ");
        writeln!(b.text, "%record.{name} = type {{ {types} }}").expect("write string");
    }

    Ok(b)
}

fn join_runtime(text: &mut String, separate: bool) -> Result<()> {
    static JOIN: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    let source = JOIN
        .get_or_init(|| {
            runtime_source(
                include_str!("../../compiler/packages/backend/join.byg"),
                "join_runtime",
            )
        })
        .as_deref()
        .ok_or_else(|| Diagnostic::new("BYG9007", "cannot generate the Byg text runtime"))?;
    if separate {
        // Only the entry object owns storage for separately compiled calls.
        text.push_str(
            &source
                .replace(
                    "define internal %byg.text @runtime.join",
                    "define hidden %byg.text @runtime.join",
                )
                .replace(
                    "define internal i8* @runtime.grow",
                    "define hidden i8* @runtime.grow",
                ),
        );
    } else {
        text.push_str(source);
    }
    Ok(())
}

fn input_runtime(text: &mut String, separate: bool) -> Result<()> {
    static SOURCE: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    let source = SOURCE
        .get_or_init(|| {
            runtime_source(
                include_str!("../../compiler/packages/backend/input.byg"),
                "input_runtime",
            )
        })
        .as_deref()
        .ok_or_else(|| Diagnostic::new("BYG9007", "cannot generate the Byg input runtime"))?;
    if separate {
        text.push_str(&source.replace(
            "define internal %byg.text @runtime.read_input",
            "define hidden %byg.text @runtime.read_input",
        ));
    } else {
        text.push_str(source);
    }
    Ok(())
}

// All bootstrap tests are deterministic and have no external state. Compile
// the union of their dependencies once per profile. Output zero on success or
// the one-based index of the first unexpected native result.
pub fn suite(p: &Program, graph: &Graph, names: &[&String]) -> Result<String> {
    let mut b = module_header(p)?;
    b.test_clock = true;
    join_runtime(&mut b.text, false)?;
    let mut reachable = std::collections::BTreeSet::new();
    for name in names {
        reachable.extend(graph.reachable(name));
    }
    if names.iter().any(|name| p.functions[*name].needs_input) {
        b.text.push_str(
            "@empty.input = private constant i8 0\n\
             define internal %byg.text @runtime.read_input() {\n  ret %byg.text { i8* @empty.input, i64 0 }\n}\n",
        );
    }
    for name in reachable {
        b.function(name, "internal");
    }
    b.text.push_str(&b.literals);
    b.text.push_str("define i32 @main() {\n");
    for (i, &name) in names.iter().enumerate() {
        let f = &p.functions[name];
        if f.fails.is_empty() {
            writeln!(b.text, "  %ok{i} = call i1 @byg_{name}()").expect("write string");
        } else {
            let ty = return_type(f);
            writeln!(
                b.text,
                "  %test{i} = call {ty} @byg_{name}()
  %code{i} = extractvalue {ty} %test{i}, 0
  %success{i} = icmp eq i32 %code{i}, 0
  %value{i} = extractvalue {ty} %test{i}, 1
  %ok{i} = and i1 %success{i}, %value{i}"
            )
            .expect("write string");
        }
        writeln!(
            b.text,
            "  call void @runtime.clear()
  br i1 %ok{i}, label %next{i}, label %failed{i}
failed{i}:
  call i32 (i8*, ...) @printf(i8* getelementptr ([6 x i8], [6 x i8]* @fmt, i64 0, i64 0), i64 {})
  ret i32 0
next{i}:",
            i + 1
        )
        .expect("write string");
    }
    b.text.push_str("  call i32 (i8*, ...) @printf(i8* getelementptr ([6 x i8], [6 x i8]* @fmt, i64 0, i64 0), i64 0)\n  ret i32 0\n}\n");
    Ok(b.text)
}

fn module(p: &Program, graph: &Graph, entry: &str, separate: bool) -> Result<String> {
    let f = p.functions.get(entry).ok_or_else(|| {
        Diagnostic::new(
            "BYG2007",
            format!("define function {entry}() to run a program"),
        )
    })?;
    let mut b = module_header(p)?;
    if separate && entry != "main" {
        b.text
            .push_str("declare i8* @runtime.grow(i8*, i64, i64)\n");
        b.text
            .push_str("declare %byg.text @runtime.join(%byg.text*, i64)\n");
        if f.needs_input {
            b.text.push_str("declare %byg.text @runtime.read_input()\n");
        }
    } else {
        join_runtime(&mut b.text, separate)?;
        if f.needs_input {
            input_runtime(&mut b.text, separate)?;
        }
    }
    if separate {
        for name in &graph.calls[entry] {
            let callee = &p.functions[name];
            let mut params = callee
                .params
                .iter()
                .map(|(param, ty)| parameter_type(ty, callee.access[param]))
                .collect::<Vec<_>>();
            writeln!(
                b.text,
                "declare {} @byg_{name}({})",
                signature_result(callee, &mut params),
                params.join(", ")
            )
            .expect("write string");
        }
        b.function(entry, "hidden");
    } else {
        for name in graph.reachable(entry) {
            b.function(name, "internal");
        }
    }
    b.text.push_str(&b.literals);
    if separate && entry != "main" {
        return Ok(b.text);
    }
    let args = arguments(&mut b.text, f.params.len(), f.needs_input)?;
    if f.fails.is_empty() {
        writeln!(
            b.text,
            "  %value = call {} @byg_{entry}({args})",
            f.result.llvm()
        )
        .expect("write string");
    } else {
        let ty = return_type(f);
        writeln!(
            b.text,
            "  %outcome = call {ty} @byg_{entry}({args})
  %code = extractvalue {ty} %outcome, 0
  %ok = icmp eq i32 %code, 0
  br i1 %ok, label %success, label %failed
failed:
  call void @runtime.clear()
  ret i32 %code
success:
  %value = extractvalue {ty} %outcome, 1"
        )
        .expect("write string");
    }
    let conversion = match f.result {
        Type::Text => {
            writeln!(b.text, "  %data = extractvalue %byg.text %value, 0
  %length = extractvalue %byg.text %value, 1
  %precision = trunc i64 %length to i32
  call i32 (i8*, ...) @printf(i8* getelementptr ([6 x i8], [6 x i8]* @textfmt, i64 0, i64 0), i32 %precision, i8* %data)
  call void @runtime.clear()
  ret i32 0\n}}")
                .expect("write string");
            return Ok(b.text);
        }
        Type::Array(..) | Type::List(_) | Type::Record(_) => unreachable!("checked main result"),
        Type::Bool => "zext i1 %value to i64",
        Type::Integer => "add i64 %value, 0",
    };
    writeln!(b.text,"  %result = {conversion}\n  call i32 (i8*, ...) @printf(i8* getelementptr ([6 x i8], [6 x i8]* @fmt, i64 0, i64 0), i64 %result)\n  call void @runtime.clear()\n  ret i32 0\n}}").expect("write string");
    Ok(b.text)
}

pub fn compile(ir: &str, path: &Path, optimization: &str) -> Result<()> {
    use std::io::Write;
    let mut input = tempfile::Builder::new().suffix(".ll").tempfile()?;
    input.write_all(ir.as_bytes())?;
    let output = Command::new("clang")
        .args(["-Wno-override-module", optimization, "-x", "ir"])
        .arg(input.path())
        .arg("-o")
        .arg(path)
        .output()
        .map_err(|e| {
            Diagnostic::new("BYG9003", format!("install Clang to compile LLVM IR ({e})"))
        })?;
    if !output.status.success() {
        return Err(Diagnostic::new(
            "BYG9003",
            String::from_utf8_lossy(&output.stderr),
        ));
    }
    Ok(())
}
pub fn execute(path: &Path, ty: &Type, inputs: &[String]) -> Result<serde_json::Value> {
    execute_until(path, ty, inputs, None)
}

pub fn execute_until(
    path: &Path,
    ty: &Type,
    inputs: &[String],
    deadline: Option<std::time::Instant>,
) -> Result<serde_json::Value> {
    use std::io::{Read, Seek};
    use std::process::Stdio;
    // A file avoids blocking a child that writes more than the pipe capacity.
    let mut stdout = tempfile::tempfile()?;
    let mut child = Command::new(path)
        .args(inputs)
        .stdout(stdout.try_clone()?)
        .stderr(Stdio::null())
        .spawn()?;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if deadline.is_some_and(|end| std::time::Instant::now() >= end) {
            let _ = child.kill();
            child.wait()?;
            return Err(Diagnostic::new(
                "BYG9010",
                "native handler exceeded the loopback deadline",
            ));
        }
        if crate::cancelled() {
            let _ = child.kill();
            child.wait()?;
            return Err(Diagnostic::new("BYG9006", "cancelled"));
        }
        std::thread::sleep(std::time::Duration::from_millis(3));
    };
    stdout.rewind()?;
    let mut bytes = Vec::new();
    stdout.read_to_end(&mut bytes)?;
    if let Some(reason) = status.code().and_then(crate::failure::Failure::from_exit) {
        return Err(reason.diagnostic());
    }
    match status.code() {
        Some(48) => Err(Diagnostic::new(
            "BYG3012",
            "list storage exceeded the bootstrap limit",
        )),
        Some(47) => Err(Diagnostic::new(
            "BYG3009",
            "invalid or unavailable standard input",
        )),
        Some(46) => Err(Diagnostic::new(
            "BYG3008",
            "joined text exceeded the bootstrap limit",
        )),
        Some(45) => Err(Diagnostic::new("BYG3007", "clock unavailable")),
        Some(44) => Err(Diagnostic::new("BYG3006", "postcondition failed")),
        Some(43) => Err(Diagnostic::new("BYG3005", "index outside bounds")),
        Some(0) if *ty == Type::Text => {
            let value = std::str::from_utf8(&bytes)
                .ok()
                .and_then(|s| s.strip_suffix('\n'))
                .ok_or_else(|| Diagnostic::new("BYG9004", "invalid text output"))?;
            Ok(value.into())
        }
        Some(0) => String::from_utf8_lossy(&bytes)
            .trim()
            .parse::<i64>()
            .map(Into::into)
            .map_err(|_| Diagnostic::new("BYG9004", "invalid native result")),
        Some(41) => Err(Diagnostic::new("BYG3001", "precondition failed")),
        Some(42) => Err(Diagnostic::new(
            "BYG3002",
            "integer overflow or division by zero",
        )),
        _ => Err(Diagnostic::new("BYG9004", "native execution failed")),
    }
}

#[cfg(test)]
mod tests {
    use crate::{cache::Cache, check, model::Type, parser};

    #[test]
    fn native_suite_reports_first_unexpected_result_even_after_success() {
        for failure in ["return false", "fail NotAvailable"] {
            let program=parser::parse(&format!("function test_first() returns Bool\n    return true\nfunction test_second() returns Bool\n    fails NotAvailable\n    {failure}\nfunction test_third() returns Bool\n    return false")).expect("parse");
            let graph = check::analyze(&program, &Cache::disabled()).expect("check");
            let tests = program.functions.keys().collect::<Vec<_>>();
            let ir = super::suite(&program, &graph, &tests).expect("emit suite");
            let dir = tempfile::tempdir().expect("workspace");
            for opt in ["-O0", "-O3"] {
                let exe = dir.path().join(format!("suite{opt}"));
                super::compile(&ir, &exe, opt).expect("compile");
                assert_eq!(super::execute(&exe, &Type::Integer, &[]).expect("run"), 2);
            }
        }
    }
}
