use crate::model::{Action, Diagnostic, Expr, Kind, Program, Result};
use std::collections::BTreeMap;

pub struct Interpreter<'a> {
    program: &'a Program,
    fuel: u64,
    depth: usize,
}
impl<'a> Interpreter<'a> {
    pub fn new(program: &'a Program) -> Self {
        Self {
            program,
            fuel: 1_000_000,
            depth: 0,
        }
    }
    pub fn call(&mut self, name: &str, args: &[i64]) -> Result<i64> {
        let f = &self.program[name];
        let mut vars: BTreeMap<_, _> = f
            .params
            .iter()
            .map(|(n, _)| n.as_str())
            .zip(args.iter().copied())
            .collect();
        for s in &f.body {
            if let Action::When(row, cond) = &s.action
                && self.eval(cond, &vars, *row)? == 0
            {
                continue;
            }
            let value = self.eval(&s.expr, &vars, s.line)?;
            match &s.action {
                Action::Let(n) => {
                    vars.insert(n, value);
                }
                Action::Require => {
                    if value == 0 {
                        return Err(Diagnostic::new("BYG3001", "precondition failed")
                            .at(s.line, s.expr.column));
                    }
                }
                Action::Return | Action::When(..) => return Ok(value),
            }
        }
        unreachable!("parser requires a final return")
    }
    fn eval(&mut self, e: &Expr, vars: &BTreeMap<&str, i64>, line: usize) -> Result<i64> {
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
    fn step(&mut self, e: &Expr, vars: &BTreeMap<&str, i64>, line: usize) -> Result<i64> {
        if self.fuel == 0 || crate::cancelled() {
            return Err(Diagnostic::new(
                "BYG9002",
                "evaluation interrupted or exceeded one million steps",
            )
            .at(line, e.column));
        }
        self.fuel -= 1;
        match &e.kind {
            Kind::Number(n) => Ok(*n),
            Kind::Boolean(b) => Ok(i64::from(*b)),
            Kind::Name(n) => Ok(vars[n.as_str()]),
            Kind::Call(n, args) => {
                let mut values = Vec::new();
                for arg in args {
                    values.push(self.eval(arg, vars, line)?)
                }
                self.call(n, &values)
            }
            Kind::Binary(op, a, b) => {
                let l = self.eval(a, vars, line)?;
                if (op == "and" && l == 0) || (op == "or" && l == 1) {
                    return Ok(l);
                }
                let r = self.eval(b, vars, line)?;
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
                .ok_or_else(|| {
                    Diagnostic::new("BYG3002", "integer overflow or division by zero")
                        .at(line, e.column)
                })
            }
        }
    }
}
