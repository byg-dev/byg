use crate::model::{
    Access, Action, Arm, Diagnostic, Expr, Function, Kind, Program, Projection, Record, Result,
    Statement, Type, Update,
};

const RESERVED: &[&str] = &[
    "variant",
    "match",
    "ensure",
    "variable",
    "while",
    "set",
    "record",
    "true",
    "false",
    "function",
    "as",
    "returns",
    "return",
    "let",
    "require",
    "if",
    "else",
    "and",
    "or",
    "module",
    "use",
    "fail",
    "attempt",
    "needs",
    "fails",
    "otherwise",
    "for",
    "in",
    "take",
    "change",
    "read",
];
pub fn identifier(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
        && !RESERVED.contains(&name)
}

pub(crate) fn type_name(n: &str) -> bool {
    n.starts_with(|c: char| c.is_ascii_uppercase())
        && n.bytes().all(|c| c.is_ascii_alphanumeric())
        && !matches!(n, "Integer" | "Bool" | "Text" | "Array" | "List")
}

// Hashes inside quoted literals are data. Only an unquoted hash starts a comment.
fn separate_comment(line: &str) -> (&str, Option<&str>) {
    let mut quoted = false;
    let mut escaped = false;
    for (i, c) in line.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            '#' if !quoted => return (&line[..i], Some(&line[i + 1..])),
            _ => {}
        }
    }
    (line, None)
}

fn seed_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

struct Tokens<'src> {
    tokens: Vec<(usize, &'src str)>,
    index: usize,
    line: usize,
    end: usize,
}
impl<'src> Tokens<'src> {
    fn new(line: usize, s: &'src str) -> Result<Self> {
        let Some(lexer) = crate::precedence::lexer() else {
            return Self::seed(line, s);
        };
        let mut tokens = Vec::new();
        let mut state = 0;
        let mut start = 0;
        let mut i = 0;
        while i < s.len() || state != 0 {
            if state == 0 {
                start = i;
            }
            let action = match s.as_bytes().get(i) {
                Some(byte) => lexer.next(state, *byte),
                None => match state {
                    1 | 4 => 7,
                    2 | 3 => {
                        return Err(Diagnostic::new("BYG1006", "unterminated text literal")
                            .at(line, start + 1));
                    }
                    _ => 10,
                },
            };
            match action {
                1..=5 => {
                    state = action;
                    i += 1;
                }
                6 | 7 => {
                    if action == 6 {
                        i += 1;
                    }
                    let token = s.get(start..i).ok_or_else(|| {
                        Diagnostic::new("BYG1001", "invalid token boundary").at(line, start + 1)
                    })?;
                    tokens.push((start + 1, token));
                    if tokens.len() > 256 {
                        return Err(Diagnostic::new(
                            "BYG1002",
                            "split this line into smaller expressions",
                        )
                        .at(line, start + 1));
                    }
                    state = 0;
                }
                8 => i += 1,
                9 => break,
                _ => {
                    return Err(
                        Diagnostic::new("BYG1001", "unexpected character").at(line, start + 1)
                    );
                }
            }
        }
        Ok(Self {
            tokens,
            index: 0,
            line,
            end: s.len() + 1,
        })
    }

    // Only the embedded Byg definitions are read before the lexer is ready.
    fn seed(line: usize, s: &'src str) -> Result<Self> {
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
            if c == b'"' {
                let mut escaped = false;
                let mut closed = false;
                while i < s.len() {
                    let b = s.as_bytes()[i];
                    i += 1;
                    if escaped {
                        escaped = false;
                        continue;
                    }
                    if b == b'\\' {
                        escaped = true
                    } else if b == b'"' {
                        closed = true;
                        break;
                    }
                }
                if !closed {
                    return Err(
                        Diagnostic::new("BYG1006", "unterminated text literal").at(line, start + 1)
                    );
                }
            } else if seed_word(c) {
                while i < s.len() && seed_word(s.as_bytes()[i]) {
                    i += 1
                }
            } else if b"<>=!".contains(&c) && s.as_bytes().get(i) == Some(&b'=') {
                i += 1
            } else if !b"[].(),+-*/<>=".contains(&c) {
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
    fn case(&mut self) -> Result<String> {
        let name = self.current().1;
        if !type_name(name) {
            return Err(self.error("expected a PascalCase case name"));
        }
        self.index += 1;
        Ok(name.to_owned())
    }
    fn access(&mut self) -> Access {
        if self.eat("change") {
            Access::Change
        } else if self.eat("take") {
            Access::Take
        } else {
            Access::Read
        }
    }
    fn failure(&mut self) -> Result<crate::failure::Failure> {
        let name = self.current().1;
        let failure = crate::failure::Failure::from_name(name)
            .ok_or_else(|| self.error(format!("unknown failure reason {name}")))?;
        self.index += 1;
        Ok(failure)
    }
    fn element_type(&mut self) -> Result<Type> {
        if matches!(self.current().1, "Array" | "List") {
            return Err(self.error("directly nested collections are unsupported"));
        }
        self.ty()
    }

    fn ty(&mut self) -> Result<Type> {
        if matches!(self.current().1, "Array" | "List") {
            let list = self.current().1 == "List";
            self.index += 1;
            let legacy = self.eat("<");
            if !legacy {
                self.expect("of")?;
            }
            let element = self.element_type()?;
            if list {
                if legacy {
                    self.expect(">")?;
                }
                return Ok(Type::List(Box::new(element)));
            }
            self.expect(if legacy { "," } else { "length" })?;
            let len = self
                .current()
                .1
                .parse::<usize>()
                .ok()
                .filter(|n| (1..=1024).contains(n))
                .ok_or_else(|| self.error("expected an array length from 1 to 1024"))?;
            self.index += 1;
            if legacy {
                self.expect(">")?;
            }
            Ok(Type::Array(Box::new(element), len))
        } else if self.eat("Text") {
            Ok(Type::Text)
        } else if self.eat("Integer") {
            Ok(Type::Integer)
        } else if self.eat("Bool") {
            Ok(Type::Bool)
        } else {
            let name = self.current().1;
            if !type_name(name) {
                return Err(self.error("expected Integer, Bool, Text or a record name"));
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
        let kind = if word.starts_with('"') {
            let text: String =
                serde_json::from_str(word).map_err(|_| self.error("invalid text escape"))?;
            if text.len() > i32::MAX as usize {
                return Err(self.error("text literal exceeds the native output limit"));
            }
            if text.contains('\0') {
                return Err(self.error("embedded NUL is unsupported in bootstrap Text"));
            }
            self.index += 1;
            Kind::Text(text)
        } else if self.eat("(") {
            let inner = self.expr(1, depth + 1)?;
            self.expect(")")?;
            inner.kind
        } else if self.eat("[") {
            let mut items = Vec::new();
            if self.current().1 == "]" {
                return Err(self.error("an array literal needs at least one element"));
            }
            loop {
                items.push(self.expr(1, depth + 1)?);
                if self.eat("]") {
                    break;
                }
                self.expect(",")?;
            }
            Kind::Array(items)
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
        } else if word == "empty"
            && self
                .tokens
                .get(self.index + 1)
                .is_some_and(|t| t.1 == "list")
        {
            self.index += 2;
            self.expect("of")?;
            Kind::EmptyList(Type::List(Box::new(self.element_type()?)))
        } else if word == "List" {
            if self.tokens.get(self.index + 1).is_none_or(|t| t.1 != "<") {
                return Err(
                    self.error("start a list with 'empty list of Integer' or another element type")
                );
            }
            let ty = self.ty()?;
            self.expect("(")?;
            self.expect(")")?;
            Kind::EmptyList(ty)
        } else if type_name(word) {
            self.index += 1;
            if self.eat(".") {
                let case = self.case()?;
                let payload = if self.eat("(") {
                    let value = self.expr(1, depth + 1)?;
                    self.expect(")")?;
                    Some(Box::new(value))
                } else {
                    None
                };
                Kind::Variant(word.to_owned(), case, payload)
            } else {
                self.expect("(")?;
                let mut fields = Vec::new();
                loop {
                    let name = self.name()?;
                    if !self.eat("=") {
                        self.expect("is")?;
                    }
                    fields.push((name, self.expr(1, depth + 1)?));
                    if self.eat(")") {
                        break;
                    }
                    self.expect(",")?;
                }
                Kind::Construct(word.to_owned(), fields)
            }
        } else {
            let name = self.name()?;
            if self.eat("(") {
                let mut args = Vec::new();
                if !self.eat(")") {
                    loop {
                        let column = self.current().0;
                        let mode = self.access();
                        if mode == Access::Read {
                            args.push(self.expr(1, depth + 1)?);
                        } else {
                            args.push(Expr {
                                column,
                                kind: Kind::Access(mode, self.name()?),
                            });
                        }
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
        loop {
            let column = self.current().0;
            let kind = if self.eat(".") {
                Kind::Field(Box::new(left), self.name()?)
            } else if self.eat("[") {
                let index = self.expr(1, depth + 1)?;
                self.expect("]")?;
                Kind::Index(Box::new(left), Box::new(index))
            } else {
                break;
            };
            left = Expr { column, kind };
        }
        loop {
            let (column, word) = self.current();
            // Only recognize phrases between operands. Their words remain legal names.
            let (op, width) = match &self.tokens[self.index..] {
                [(_, "plus"), ..] => ("+", 1),
                [(_, "minus"), ..] => ("-", 1),
                [(_, "times"), ..] => ("*", 1),
                [(_, "divided"), (_, "by"), ..] => ("/", 2),
                [(_, "equals"), ..] => ("==", 1),
                [(_, "does"), (_, "not"), (_, "equal"), ..] => ("!=", 3),
                [(_, "is"), (_, "above"), ..] => (">", 2),
                [(_, "is"), (_, "below"), ..] => ("<", 2),
                [(_, "is"), (_, "at"), (_, "least"), ..] => (">=", 3),
                [(_, "is"), (_, "at"), (_, "most"), ..] => ("<=", 3),
                _ => (word, 1),
            };
            let precedence = crate::precedence::lookup(op);
            if precedence < min {
                break;
            }
            self.index += width;
            let right = self.expr(precedence + 1, depth + 1)?;
            left = Expr {
                column,
                kind: Kind::Binary(op.to_owned(), Box::new(left), Box::new(right)),
            };
        }
        Ok(left)
    }
}

fn admission(lines: &[(usize, &str)]) -> Result<crate::admission::Declaration> {
    let (line, header) = lines[0];
    let mut t = Tokens::new(line, header)?;
    t.expect("admit")?;
    let resource = t.case()?;
    t.expect("from")?;
    let collection = t.current().1;
    if !collection.starts_with(|c: char| c.is_ascii_lowercase())
        || !collection.bytes().all(|b| b.is_ascii_alphanumeric())
    {
        return Err(t.error("expected a lower camel case collection name"));
    }
    t.index += 1;
    t.expect("once")?;
    t.expect("using")?;
    let policy = t.name()?;
    t.finish()?;
    if lines.len() > 1 {
        return Err(t.error("declare the admission policy in a separate function"));
    }
    Ok(crate::admission::Declaration {
        resource,
        collection: collection.into(),
        policy,
        line,
        file: None,
    })
}

fn function(lines: &[(usize, &str)]) -> Result<(String, Function)> {
    let (line, header) = lines[0];
    let mut t = Tokens::new(line, header)?;
    t.expect("function")?;
    let name = t.name()?;
    if matches!(
        name.as_str(),
        "byte_count"
            | "byte_at"
            | "slice"
            | "count"
            | "join"
            | "repeat"
            | "unix_seconds"
            | "read_input"
            | "append"
    ) {
        return Err(t.error("reserved built-in operation"));
    }
    t.expect("(")?;
    let mut params = Vec::new();
    let mut access = std::collections::BTreeMap::new();
    if !t.eat(")") {
        loop {
            let mode = t.access();
            let param = t.name()?;
            access.insert(param.clone(), mode);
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
    let mut index = 1;
    let mut needs_clock = false;
    let mut needs_input = false;
    if let Some(&(row, text)) = lines.get(index) {
        let mut declaration = Tokens::new(row, text)?;
        if declaration.current().0 == 5 && declaration.eat("needs") {
            needs_clock = declaration.eat("clock");
            if !needs_clock || declaration.eat(",") {
                declaration.expect("input")?;
                needs_input = true;
            }
            declaration.finish()?;
            index += 1;
        }
    }
    let mut fails = std::collections::BTreeSet::new();
    if let Some(&(row, text)) = lines.get(index) {
        let mut declaration = Tokens::new(row, text)?;
        if declaration.current().0 == 5 && declaration.eat("fails") {
            loop {
                let reason = declaration.failure()?;
                if !fails.insert(reason) {
                    return Err(declaration.error(format!("repeated failure {reason:?}")));
                }
                if !declaration.eat(",") {
                    break;
                }
            }
            declaration.finish()?;
            index += 1;
        }
    }
    let (body, returns) = block(lines, &mut index, 4)?;
    if index != lines.len() {
        return Err(Diagnostic::new("BYG1003", "unexpected indentation").at(lines[index].0, 1));
    }
    if !returns {
        return Err(t.error("every path through the function must return a value"));
    }
    Ok((
        name,
        Function {
            line,
            params,
            access,
            needs_clock,
            needs_input,
            fails,
            result,
            body,
        },
    ))
}

fn block(
    lines: &[(usize, &str)],
    index: &mut usize,
    indent: usize,
) -> Result<(Vec<Statement>, bool)> {
    let header = lines[*index - 1].0;
    if indent > 96 {
        return Err(Diagnostic::new("BYG1002", "block nesting exceeds 24 levels").at(header, 1));
    }
    let mut body = Vec::new();
    let mut returns = false;
    while let Some(&(row, text)) = lines.get(*index) {
        let mut t = Tokens::new(row, text)?;
        if t.current().0 <= indent && !body.is_empty() {
            break;
        }
        if t.current().0 != indent + 1 {
            return Err(t.error(format!("expected {indent} spaces")));
        }
        if returns {
            return Err(t.error("unreachable statement after return"));
        }
        *index += 1;
        let mut keyword = t.current().1;
        t.index += 1;
        let mut path = Vec::new();
        let mut loop_index = None;
        let binding = if declaration_name(keyword) && t.eat("is") {
            let name = keyword.to_owned();
            keyword = "let";
            Some(name)
        } else if keyword == "for" {
            let mut name = t.name()?;
            if t.eat(",") {
                loop_index = Some(name);
                name = t.name()?;
            }
            t.expect("in")?;
            Some(name)
        } else if matches!(
            keyword,
            "let" | "variable" | "set" | "increase" | "decrease"
        ) {
            let name = t.name()?;
            if matches!(keyword, "set" | "increase" | "decrease") {
                loop {
                    if t.eat("[") {
                        path.push(Projection::Index(t.expr(1, 0)?));
                        t.expect("]")?;
                    } else if t.eat(".") {
                        let column = t.current().0;
                        path.push(Projection::Field(t.name()?, column));
                    } else {
                        break;
                    }
                }
            }
            match keyword {
                "increase" | "decrease" => t.expect("by")?,
                "set" if t.eat("to") => {}
                "variable" if t.eat("is") => {}
                _ => t.expect("=")?,
            }
            Some(name)
        } else {
            None
        };
        let attempt = keyword == "match" && t.eat("attempt");
        if keyword == "fail" {
            let reason = t.failure()?;
            t.finish()?;
            returns = true;
            body.push(Statement {
                line: row,
                action: Action::Fail(reason),
                expr: Expr {
                    column: indent + 1,
                    kind: Kind::Boolean(false),
                },
            });
            continue;
        }
        let mut expr = t.expr(1, 0)?;
        if keyword == "add" {
            t.expect("to")?;
            let column = t.current().0;
            let name = t.name()?;
            t.finish()?;
            let list = Expr {
                column,
                kind: Kind::Name(name.clone()),
            };
            body.push(Statement {
                line: row,
                action: Action::Set(name, Vec::new(), Update::Replace),
                expr: Expr {
                    column: indent + 1,
                    kind: Kind::Call("append".to_owned(), vec![list, expr]),
                },
            });
            continue;
        }
        let reason = if keyword == "require" && t.eat("otherwise") {
            Some(t.failure()?)
        } else {
            None
        };
        t.finish()?;
        let action = match (keyword, binding) {
            ("let", Some(n)) => Action::Let(n),
            ("variable", Some(n)) => Action::Variable(n),
            ("increase", Some(n)) => Action::Set(n, path, Update::Increase),
            ("decrease", Some(n)) => Action::Set(n, path, Update::Decrease),
            ("set", Some(n)) => {
                // Normalize only simple self-updates. Repeated subscripts can have effects.
                let mut update = Update::Replace;
                if path.is_empty()
                    && let Kind::Binary(op, left, _) = &expr.kind
                    && matches!(op.as_str(), "+" | "-")
                    && matches!(&left.kind, Kind::Name(name) if name == &n)
                {
                    update = if op == "+" {
                        Update::Increase
                    } else {
                        Update::Decrease
                    };
                    let Kind::Binary(_, _, right) = expr.kind else {
                        unreachable!()
                    };
                    expr = *right;
                }
                Action::Set(n, path, update)
            }
            ("require", _) => Action::Require(reason),
            ("ensure", _) => {
                if indent != 4
                    || body.iter().any(|s: &Statement| {
                        !matches!(s.action, Action::Require(_) | Action::Ensure)
                    })
                {
                    return Err(Diagnostic::new(
                        "BYG1007",
                        "place ensure before the function body",
                    )
                    .at(row, indent + 1));
                }
                Action::Ensure
            }
            ("return", _) => {
                returns = true;
                Action::Return
            }
            ("match", _) => {
                let mut arms = Vec::new();
                while let Some(&(next_line, next)) = lines.get(*index) {
                    let mut arm = Tokens::new(next_line, next)?;
                    if arm.current().0 <= indent + 1 {
                        break;
                    }
                    if arm.current().0 != indent + 5 {
                        return Err(arm.error("indent match cases by four spaces"));
                    }
                    let case = arm.case()?;
                    let binding = if arm.eat("(") {
                        let n = arm.name()?;
                        arm.expect(")")?;
                        Some(n)
                    } else {
                        None
                    };
                    arm.finish()?;
                    *index += 1;
                    let (statements, done) = block(lines, index, indent + 8)?;
                    if !done {
                        return Err(arm.error("each match case must return a value"));
                    }
                    arms.push(Arm {
                        case,
                        binding,
                        body: statements,
                    });
                }
                if arms.is_empty() {
                    return Err(t.error("match needs cases"));
                }
                returns = true;
                if attempt {
                    Action::Attempt(arms)
                } else {
                    Action::Match(arms)
                }
            }
            ("for", Some(n)) => Action::For(loop_index, n, block(lines, index, indent + 4)?.0),
            ("while", _) => Action::While(block(lines, index, indent + 4)?.0),
            ("if", _) => {
                let (yes, yes_returns) = block(lines, index, indent + 4)?;
                let mut no = Vec::new();
                if let Some(&(_, next)) = lines.get(*index)
                    && next.trim_start_matches(' ') == "else"
                    && next.len() == indent + 4
                {
                    *index += 1;
                    let (other, no_returns) = block(lines, index, indent + 4)?;
                    no = other;
                    returns = yes_returns && no_returns;
                }
                Action::If(yes, no)
            }
            _ => {
                return Err(
                    Diagnostic::new("BYG1003", format!("unknown statement {keyword}"))
                        .at(row, indent + 1),
                );
            }
        };
        body.push(Statement {
            line: row,
            action,
            expr,
        });
    }
    if body.is_empty() {
        return Err(Diagnostic::new("BYG1003", "expected an indented statement").at(header, 1));
    }
    Ok((body, returns))
}

fn record(lines: &[(usize, &str)]) -> Result<(String, Record)> {
    let (line, header) = lines[0];
    let mut t = Tokens::new(line, header)?;
    let mut empty_cases = if t.eat("variant") {
        Some(std::collections::BTreeSet::new())
    } else {
        t.expect("record")?;
        None
    };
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
    if empty_cases.is_some() {
        fields.push(("$tag".to_owned(), Type::Integer))
    }
    for &(row, text) in &lines[1..] {
        let mut t = Tokens::new(row, text)?;
        if t.current().0 != 5 {
            return Err(t.error("indent fields with four spaces"));
        }
        let field = if empty_cases.is_some() {
            t.case()?
        } else {
            t.name()?
        };
        if fields.iter().any(|(n, _)| n == &field) {
            return Err(t.error(format!("duplicate field {field}")));
        }
        if let Some(empty) = &mut empty_cases
            && t.current().1.is_empty()
        {
            empty.insert(field.clone());
            fields.push((field, Type::Bool));
            continue;
        }
        t.expect("as")?;
        fields.push((field, t.ty()?));
        t.finish()?;
    }
    Ok((
        name.to_owned(),
        Record {
            line,
            fields,
            empty_cases,
        },
    ))
}

pub fn parse(source: &str) -> std::result::Result<Program, Vec<Diagnostic>> {
    let mut errors = Vec::new();
    let mut lines = Vec::new();
    for (index, line) in source.lines().enumerate() {
        let text = separate_comment(line).0.trim_end_matches(' ');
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
    while let Some(&(row, header)) = rest.first()
        && header.starts_with("use ")
    {
        let path = header[4..].trim_start_matches(' ');
        if !path.split('.').all(identifier) || !path.contains('.') {
            errors.push(
                Diagnostic::new("BYG1008", "expected a dotted module name after use").at(row, 5),
            );
        } else if !program.imports.insert(path.to_owned()) {
            errors.push(Diagnostic::new("BYG1008", format!("duplicate import {path}")).at(row, 5));
        }
        rest = &rest[1..];
    }
    while !rest.is_empty() {
        let end = rest
            .iter()
            .skip(1)
            .position(|(_, s)| !s.starts_with([' ', '\t']))
            .map_or(rest.len(), |i| i + 1);
        if rest[0].1.starts_with("admit ") {
            match admission(&rest[..end]) {
                Ok(binding) if program.admission.is_none() => program.admission = Some(binding),
                Ok(binding) => errors.push(binding.duplicate()),
                Err(e) => errors.push(e),
            }
            rest = &rest[end..];
            continue;
        }
        if rest[0].1.starts_with("record ") || rest[0].1.starts_with("variant ") {
            match record(&rest[..end]) {
                Ok((name, r)) => {
                    if program.records.insert(name.clone(), r.into()).is_some() {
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
                if program.functions.insert(name.clone(), f.into()).is_some() {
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
    if program.admission.is_none()
        && program.functions.is_empty()
        && program.records.is_empty()
        && errors.is_empty()
    {
        errors.push(Diagnostic::new("BYG1005", "expected a function or record").at(1, 1))
    }
    if errors.is_empty() {
        Ok(program)
    } else {
        Err(errors)
    }
}

fn declaration_name(name: &str) -> bool {
    identifier(name) && !matches!(name, "add" | "increase" | "decrease")
}

// Operate on complete tokens so text literals, comments and comparisons survive.
// The workspace formatter also reparses and compares both syntax trees.
fn readable_collections<'a>(mut tokens: &[&'a str]) -> Vec<&'a str> {
    let mut result = Vec::with_capacity(tokens.len());
    while let Some(&word) = tokens.first() {
        match tokens {
            ["List", "<", item, ">", "(", ")", rest @ ..] => {
                result.extend(["empty", "list", "of", item]);
                tokens = rest;
            }
            ["List", "<", item, ">", rest @ ..] => {
                result.extend(["List", "of", item]);
                tokens = rest;
            }
            ["Array", "<", item, ",", length, ">", rest @ ..] => {
                result.extend(["Array", "of", item, "length", length]);
                tokens = rest;
            }
            _ => {
                result.push(word);
                tokens = &tokens[1..];
            }
        }
    }
    // Only collapse an entire assignment back to the same simple binding.
    if let [
        "set",
        target,
        "=",
        "append",
        "(",
        source,
        ",",
        value @ ..,
        ")",
    ] = result.as_slice()
        && target == source
        && balanced_parentheses(value)
    {
        let mut addition = vec!["add"];
        addition.extend_from_slice(value);
        addition.extend(["to", target]);
        return addition;
    }
    result
}

fn balanced_parentheses(tokens: &[&str]) -> bool {
    let mut depth = 0;
    for token in tokens {
        match *token {
            "(" => depth += 1,
            ")" if depth == 0 => return false,
            ")" => depth -= 1,
            _ => {}
        }
    }
    depth == 0
}

fn ends_value(token: &str) -> bool {
    identifier(token)
        || matches!(token, ")" | "]" | "true" | "false")
        || token.starts_with(|c: char| c == '"' || c.is_ascii_digit())
}

// Only shorten a self-assignment when the right side is a single operand
// at additive precedence. In particular x - a - b must keep its grouping.
fn readable_statement<'a>(mut tokens: Tokens<'a>) -> Vec<&'a str> {
    if let [
        (_, "set"),
        (_, target),
        (_, "=" | "to"),
        (_, source),
        (_, op @ ("+" | "-" | "plus" | "minus")),
        ..,
    ] = tokens.tokens.as_slice()
        && target == source
    {
        let target = *target;
        let verb = if matches!(*op, "+" | "plus") {
            "increase"
        } else {
            "decrease"
        };
        tokens.index = 5;
        if tokens.expr(crate::precedence::lookup("+") + 1, 0).is_ok() && tokens.finish().is_ok() {
            let mut words = vec![verb, target, "by"];
            words.extend(tokens.tokens[5..].iter().map(|(_, word)| *word));
            return readable_collections(&words);
        }
    }
    let raw: Vec<_> = tokens.tokens.into_iter().map(|(_, word)| word).collect();
    let mut words = readable_collections(&raw);
    if let ["let", name, "=", ..] = words.as_slice()
        && declaration_name(name)
    {
        words.remove(0);
    }
    // A set target can itself contain a named constructor in a subscript.
    // Only the top-level separator belongs to the assignment.
    let mut depth = 0;
    for i in 0..words.len() {
        match words[i] {
            "(" | "[" => depth += 1,
            ")" | "]" => depth -= 1,
            "=" if depth == 0 && words[0] == "set" => words[i] = "to",
            "=" if depth != 0 || words[0] != "let" => words[i] = "is",
            _ => {}
        }
    }
    words
}

/// Format token boundaries while preserving grouping, comments and block structure.
pub fn canonical(source: &str) -> Result<String> {
    let mut formatted = String::new();
    for (index, line) in source.lines().enumerate() {
        let (code, comment) = separate_comment(line);
        let code = code.trim_end_matches(' ');
        let mut out = String::new();
        if code.starts_with("module ") {
            out.push_str(code)
        } else if !code.is_empty() {
            let tokens = Tokens::new(index + 1, code)?;
            out.push_str(&code[..code.len() - code.trim_start_matches(' ').len()]);
            let mut last = "";
            let mut negative = false;
            let words = readable_statement(tokens);
            let mut previous_value = false;
            for (i, &token) in words.iter().enumerate() {
                let declaration = matches!(
                    &words[..i],
                    [_, "is", "above" | "below"] | ["variable", _, "is", "above" | "below"]
                );
                let phrase = !declaration
                    && matches!(
                        &words[..i],
                        [.., "is", "above" | "below"]
                            | [.., "is", "at", "least" | "most"]
                            | [.., "does", "not", "equal"]
                            | ["add"]
                            | [.., "divided", "by"]
                            | ["increase" | "decrease", _, .., "by"]
                            | ["set", _, .., "to"]
                    )
                    || matches!(
                        last,
                        "equals" | "is" | "plus" | "minus" | "times" | "divided"
                    ) && previous_value;
                let end_value = !phrase && ends_value(last);
                if !(last.is_empty()
                    || negative
                    || matches!(last, "(" | "[")
                    || token == "[" && end_value
                    || token == "]"
                    || last == "."
                    || token == "."
                    || matches!(token, ")" | ",")
                    || token == "(" && !phrase && (identifier(last) || type_name(last)))
                {
                    out.push(' ')
                }
                negative = token == "-" && !end_value;
                out.push_str(match token {
                    "+" => "plus",
                    "-" if !negative => "minus",
                    "*" => "times",
                    "/" => "divided by",
                    _ => token,
                });
                previous_value = end_value;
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

#[cfg(test)]
mod tests {
    use super::{Tokens, separate_comment};

    #[test]
    fn generated_lexer_matches_seed_for_every_ascii_pair() {
        crate::precedence::initialize_for_tests();
        for (rank, operators) in [
            (0, &["", "=", "!", "(", "xor", "≤"][..]),
            (1, &["or"]),
            (2, &["and"]),
            (3, &["==", "!=", "<=", ">=", "<", ">"]),
            (4, &["+", "-"]),
            (5, &["*", "/"]),
        ] {
            for op in operators {
                assert_eq!(crate::precedence::lookup(op), rank, "{op}");
            }
        }
        for a in 0u8..=127 {
            for b in 0u8..=127 {
                let input = format!("{}{}", char::from(a), char::from(b));
                let code = separate_comment(&input).0;
                let seed = Tokens::seed(1, code)
                    .map(|t| t.tokens)
                    .map_err(|e| (e.id, e.column));
                let generated = Tokens::new(1, code)
                    .map(|t| t.tokens)
                    .map_err(|e| (e.id, e.column));
                assert_eq!(generated, seed, "{input:?}");
            }
        }
        for source in [
            include_str!("../../compiler/packages/frontend/lexer.byg"),
            include_str!("../../compiler/packages/frontend/characters.byg"),
            include_str!("../../runtime/utf8.byg"),
        ] {
            for (row, line) in source.lines().enumerate() {
                let code = separate_comment(line).0;
                let generated = Tokens::new(row + 1, code).expect("generated");
                let seed = Tokens::seed(row + 1, code).expect("seed");
                assert_eq!(generated.tokens, seed.tokens, "{line}");
            }
        }
    }
}
