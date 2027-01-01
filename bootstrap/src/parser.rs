use crate::model::{
    Action, Diagnostic, Expr, Function, Kind, Program, Record, Result, Statement, Type,
};

const RESERVED: &[&str] = &[
    "record", "true", "false", "function", "as", "returns", "return", "let", "require", "if",
    "else", "and", "or", "module", "take", "change", "read",
];
pub fn identifier(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
        && !RESERVED.contains(&name)
}

fn type_name(n: &str) -> bool {
    n.starts_with(|c: char| c.is_ascii_uppercase())
        && n.bytes().all(|c| c.is_ascii_alphanumeric())
        && !matches!(n, "Integer" | "Bool")
}

struct Tokens<'src> {
    tokens: Vec<(usize, &'src str)>,
    index: usize,
    line: usize,
    end: usize,
}
impl<'src> Tokens<'src> {
    fn new(line: usize, s: &'src str) -> Result<Self> {
        let mut tokens = Vec::new();
        let mut i = 0;
        while i < s.len() {
            let c = s.as_bytes()[i];
            if c == b' ' {
                i += 1;
                continue;
            }
            let start = i;
            i += 1;
            if c.is_ascii_alphanumeric() || c == b'_' {
                while i < s.len()
                    && (s.as_bytes()[i].is_ascii_alphanumeric() || s.as_bytes()[i] == b'_')
                {
                    i += 1
                }
            } else if b"<>=!".contains(&c) && s.as_bytes().get(i) == Some(&b'=') {
                i += 1
            } else if !b".(),+-*/<>=".contains(&c) {
                return Err(Diagnostic::new("BYG1001", "unexpected character").at(line, start + 1));
            }
            tokens.push((start + 1, &s[start..i]));
            if tokens.len() > 256 {
                return Err(
                    Diagnostic::new("BYG1002", "split this line into smaller expressions")
                        .at(line, start + 1),
                );
            }
        }
        Ok(Self {
            tokens,
            index: 0,
            line,
            end: s.len() + 1,
        })
    }
    fn current(&self) -> (usize, &'src str) {
        self.tokens
            .get(self.index)
            .copied()
            .unwrap_or((self.end, ""))
    }
    fn eat(&mut self, word: &str) -> bool {
        if self.current().1 == word {
            self.index += 1;
            true
        } else {
            false
        }
    }
    fn error(&self, msg: impl Into<String>) -> Diagnostic {
        Diagnostic::new("BYG1003", msg).at(self.line, self.current().0)
    }
    fn expect(&mut self, word: &str) -> Result<()> {
        if self.eat(word) {
            Ok(())
        } else {
            Err(self.error(format!("expected {word:?}, found {:?}", self.current().1)))
        }
    }
    fn finish(&self) -> Result<()> {
        if self.current().1.is_empty() {
            Ok(())
        } else {
            Err(self.error("unexpected trailing tokens"))
        }
    }
    fn name(&mut self) -> Result<String> {
        let n = self.current().1;
        if !identifier(n) {
            return Err(self.error("expected a lower_snake_case name"));
        }
        self.index += 1;
        Ok(n.to_owned())
    }
    fn ty(&mut self) -> Result<Type> {
        if self.eat("Integer") {
            Ok(Type::Integer)
        } else if self.eat("Bool") {
            Ok(Type::Bool)
        } else {
            let name = self.current().1;
            if !type_name(name) {
                return Err(self.error("expected Integer, Bool or a record name"));
            }
            self.index += 1;
            Ok(Type::Record(name.to_owned()))
        }
    }
    fn expr(&mut self, min: u8, depth: u8) -> Result<Expr> {
        if depth > 40 {
            return Err(self.error("expression nested too deeply"));
        }
        let (column, word) = self.current();
        let kind = if self.eat("(") {
            let inner = self.expr(1, depth + 1)?;
            self.expect(")")?;
            inner.kind
        } else if self.eat("true") {
            Kind::Boolean(true)
        } else if self.eat("false") {
            Kind::Boolean(false)
        } else if word.starts_with(|c: char| c.is_ascii_digit()) || word == "-" {
            let minus = self.eat("-");
            let number = self.current().1;
            let value = if minus {
                format!("-{number}")
            } else {
                number.to_owned()
            };
            let n = value
                .parse()
                .map_err(|_| self.error("expected a signed 64-bit integer literal"))?;
            self.index += 1;
            Kind::Number(n)
        } else if type_name(word) {
            self.index += 1;
            self.expect("(")?;
            let mut fields = Vec::new();
            loop {
                let name = self.name()?;
                self.expect("=")?;
                fields.push((name, self.expr(1, depth + 1)?));
                if self.eat(")") {
                    break;
                }
                self.expect(",")?;
            }
            Kind::Construct(word.to_owned(), fields)
        } else {
            let name = self.name()?;
            if self.eat("(") {
                let mut args = Vec::new();
                if !self.eat(")") {
                    loop {
                        args.push(self.expr(1, depth + 1)?);
                        if self.eat(")") {
                            break;
                        }
                        self.expect(",")?;
                    }
                }
                Kind::Call(name, args)
            } else {
                Kind::Name(name)
            }
        };
        let mut left = Expr { column, kind };
        while self.eat(".") {
            left = Expr {
                column: self.current().0,
                kind: Kind::Field(Box::new(left), self.name()?),
            };
        }
        loop {
            let (column, op) = self.current();
            let precedence = match op {
                "or" => 1,
                "and" => 2,
                "==" | "!=" | "<=" | ">=" => 3,
                "+" | "-" | "*" | "/" | "<" | ">" => crate::precedence::lookup(op.as_bytes()[0]),
                _ => break,
            };
            if precedence < min {
                break;
            }
            self.index += 1;
            let right = self.expr(precedence + 1, depth + 1)?;
            left = Expr {
                column,
                kind: Kind::Binary(op.to_owned(), Box::new(left), Box::new(right)),
            };
        }
        Ok(left)
    }
}

fn function(lines: &[(usize, &str)]) -> Result<(String, Function)> {
    let (line, header) = lines[0];
    let mut t = Tokens::new(line, header)?;
    t.expect("function")?;
    let name = t.name()?;
    t.expect("(")?;
    let mut params = Vec::new();
    if !t.eat(")") {
        loop {
            let param = t.name()?;
            if params.iter().any(|(n, _)| n == &param) {
                return Err(t.error("duplicate parameter"));
            }
            t.expect("as")?;
            params.push((param, t.ty()?));
            if t.eat(")") {
                break;
            }
            t.expect(",")?;
        }
    }
    t.expect("returns")?;
    let result = t.ty()?;
    t.finish()?;
    let mut body = Vec::new();
    let mut rest = lines[1..].iter();
    while let Some(&(row, s)) = rest.next() {
        let mut t = Tokens::new(row, s)?;
        if t.current().0 != 5 {
            return Err(t.error("indent function statements with four spaces"));
        }
        if matches!(
            body.last(),
            Some(Statement {
                action: Action::Return,
                ..
            })
        ) {
            return Err(t.error("unreachable statement after return"));
        }
        let action = if t.eat("let") {
            let n = t.name()?;
            t.expect("=")?;
            Action::Let(n)
        } else if t.eat("require") {
            Action::Require
        } else if t.eat("if") {
            let cond = t.expr(1, 0)?;
            t.finish()?;
            let &(next, text) = rest
                .next()
                .ok_or_else(|| t.error("expected an indented return"))?;
            t = Tokens::new(next, text)?;
            if t.current().0 != 9 {
                return Err(t.error("indent conditional return with eight spaces"));
            }
            t.expect("return")?;
            Action::When(row, Box::new(cond))
        } else {
            t.expect("return")?;
            Action::Return
        };
        let expr = t.expr(1, 0)?;
        t.finish()?;
        body.push(Statement {
            line: t.line,
            action,
            expr,
        });
    }
    if !matches!(
        body.last(),
        Some(Statement {
            action: Action::Return,
            ..
        })
    ) {
        return Err(t.error("end the function with a return"));
    }
    Ok((
        name,
        Function {
            line,
            params,
            result,
            body,
        },
    ))
}

fn record(lines: &[(usize, &str)]) -> Result<(String, Record)> {
    let (line, header) = lines[0];
    let mut t = Tokens::new(line, header)?;
    t.expect("record")?;
    let name = t.current().1;
    if !type_name(name) {
        return Err(t.error("expected a PascalCase record name"));
    }
    t.index += 1;
    t.finish()?;
    if lines.len() == 1 {
        return Err(t.error("records require at least one field"));
    }
    let mut fields = Vec::new();
    for &(row, text) in &lines[1..] {
        let mut t = Tokens::new(row, text)?;
        if t.current().0 != 5 {
            return Err(t.error("indent fields with four spaces"));
        }
        let field = t.name()?;
        if fields.iter().any(|(n, _)| n == &field) {
            return Err(t.error(format!("duplicate field {field}")));
        }
        t.expect("as")?;
        fields.push((field, t.ty()?));
        t.finish()?;
    }
    Ok((name.to_owned(), Record { line, fields }))
}

pub fn parse(source: &str) -> std::result::Result<Program, Vec<Diagnostic>> {
    let mut errors = Vec::new();
    let mut lines = Vec::new();
    for (index, line) in source.lines().enumerate() {
        let text = line
            .split('#')
            .next()
            .unwrap_or_default()
            .trim_end_matches(' ');
        if text.is_empty() {
            continue;
        }
        lines.push((index + 1, text));
    }
    let mut rest = lines.as_slice();
    if let Some((_, first)) = rest.first()
        && first.starts_with("module ")
        && first[7..].split('.').all(identifier)
    {
        rest = &rest[1..]
    }
    let mut program = Program::default();
    while !rest.is_empty() {
        let end = rest
            .iter()
            .skip(1)
            .position(|(_, s)| !s.starts_with([' ', '\t']))
            .map_or(rest.len(), |i| i + 1);
        if rest[0].1.starts_with("record ") {
            match record(&rest[..end]) {
                Ok((name, r)) => {
                    if program.records.insert(name.clone(), r).is_some() {
                        errors.push(
                            Diagnostic::new("BYG1004", format!("duplicate record {name}"))
                                .at(rest[0].0, 8),
                        )
                    }
                }
                Err(e) => errors.push(e),
            }
            rest = &rest[end..];
            continue;
        }
        match function(&rest[..end]) {
            Ok((name, f)) => {
                let line = f.line;
                if program.functions.insert(name.clone(), f).is_some() {
                    errors.push(
                        Diagnostic::new("BYG1004", format!("duplicate function {name}"))
                            .at(line, 10),
                    )
                }
            }
            Err(e) => errors.push(e),
        }
        rest = &rest[end..];
    }
    if program.functions.is_empty() && program.records.is_empty() && errors.is_empty() {
        errors.push(Diagnostic::new("BYG1005", "expected a function or record").at(1, 1))
    }
    if errors.is_empty() {
        Ok(program)
    } else {
        Err(errors)
    }
}

/// Format token boundaries while preserving grouping, comments and block structure.
pub fn canonical(source: &str) -> Result<String> {
    let mut formatted = String::new();
    for (index, line) in source.lines().enumerate() {
        let (code, comment) = line
            .split_once('#')
            .map_or((line, None), |(code, text)| (code, Some(text)));
        let code = code.trim_end_matches(' ');
        let mut out = String::new();
        if code.starts_with("module ") {
            out.push_str(code)
        } else if !code.is_empty() {
            let tokens = Tokens::new(index + 1, code)?;
            out.push_str(&code[..code.len() - code.trim_start_matches(' ').len()]);
            let mut last = "";
            let mut negative = false;
            for (_, token) in tokens.tokens {
                let end_value = identifier(last)
                    || last == ")"
                    || matches!(last, "true" | "false")
                    || last.starts_with(|c: char| c.is_ascii_digit());
                if !(last.is_empty()
                    || negative
                    || last == "("
                    || last == "."
                    || token == "."
                    || matches!(token, ")" | ",")
                    || token == "(" && (identifier(last) || type_name(last)))
                {
                    out.push(' ')
                }
                negative = token == "-" && !end_value;
                out.push_str(token);
                last = token;
            }
        }
        if let Some(text) = comment {
            if out.is_empty() {
                out.push_str(code_prefix(line))
            } else {
                out.push(' ')
            }
            out.push('#');
            if !text.trim().is_empty() {
                out.push(' ');
                out.push_str(text.trim())
            }
        }
        formatted.push_str(&out);
        formatted.push('\n');
    }
    Ok(format!("{}\n", formatted.trim_end_matches('\n')))
}
fn code_prefix(line: &str) -> &str {
    &line[..line.len() - line.trim_start_matches(' ').len()]
}
