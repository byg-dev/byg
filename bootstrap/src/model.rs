use crate::failure::Failure;
use serde::Serialize;
use std::collections::BTreeMap;
use std::rc::Rc;

#[derive(Debug, Serialize)]
pub struct Diagnostic {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<Box<serde_json::Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transport: Option<Box<serde_json::Value>>,
    #[serde(skip)]
    pub failure: Option<Failure>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<&'static str>,
    pub id: &'static str,
    pub message: String,
    pub line: usize,
    pub column: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<std::path::PathBuf>,
}
impl Diagnostic {
    pub fn new(id: &'static str, message: impl Into<String>) -> Self {
        Self {
            status: None,
            transport: None,
            failure: None,
            hint: crate::explain::guidance(id),
            id,
            message: message.into(),
            line: 0,
            column: 0,
            file: None,
        }
    }
    pub fn located(mut self, program: &Program, name: &str) -> Self {
        if self.file.is_none() {
            self.file = program.origins.get(name).cloned();
        }
        self
    }
    pub fn at(mut self, line: usize, column: usize) -> Self {
        self.line = line;
        self.column = column;
        self
    }
}
impl From<std::io::Error> for Diagnostic {
    fn from(error: std::io::Error) -> Self {
        Self::new("BYG9001", error.to_string())
    }
}
pub type Result<T> = std::result::Result<T, Diagnostic>;
#[derive(Clone, Debug, Default, Serialize)]
pub struct Program {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub admission: Option<crate::admission::Declaration>,
    #[serde(skip)]
    pub origins: BTreeMap<String, std::path::PathBuf>,
    pub imports: std::collections::BTreeSet<String>,
    #[serde(skip)]
    pub owners: BTreeMap<String, String>,
    #[serde(skip)]
    pub dependencies: BTreeMap<String, std::collections::BTreeSet<String>>,
    pub functions: BTreeMap<String, Rc<Function>>,
    pub records: BTreeMap<String, Rc<Record>>,
}
#[derive(Debug, Serialize)]
pub struct Record {
    #[serde(skip)]
    pub line: usize,
    pub fields: Vec<(String, Type)>,
    // For a variant, fields hold the private tag followed by payload slots.
    // The set marks alternatives without a payload.
    pub empty_cases: Option<std::collections::BTreeSet<String>>,
}
impl Record {
    pub fn declaration(&self, name: &str) -> String {
        if let Some(empty) = &self.empty_cases {
            let mut lines = vec![format!("variant {name}")];
            for (case, ty) in &self.fields[1..] {
                if empty.contains(case) {
                    lines.push(format!("    {case}"))
                } else {
                    lines.push(format!("    {case} as {ty}"))
                }
            }
            return lines.join("\n");
        }
        let mut lines = vec![format!("record {name}")];
        for (field, ty) in &self.fields {
            lines.push(format!("    {field} as {ty}"))
        }
        lines.join("\n")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum Type {
    Integer,
    Bool,
    Text,
    Array(Box<Type>, usize),
    List(Box<Type>),
    Record(String),
}
impl std::fmt::Display for Type {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Array(item, len) => write!(f, "Array of {item} length {len}"),
            Self::List(item) => write!(f, "List of {item}"),
            Self::Record(name) => f.write_str(name),
            _ => write!(f, "{self:?}"),
        }
    }
}
impl Type {
    pub fn scalar(&self) -> bool {
        matches!(self, Self::Integer | Self::Bool | Self::Text)
    }
    pub fn llvm(&self) -> String {
        match self {
            Self::Integer => "i64".into(),
            Self::Bool => "i1".into(),
            Self::Text => "%byg.text".into(),
            Self::Array(item, len) => format!("[{len} x {}]", item.llvm()),
            Self::List(item) => format!("{{{}*, i64}}", item.llvm()),
            Self::Record(n) => format!("%record.{n}"),
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum Access {
    Read,
    Change,
    Take,
}
impl Access {
    pub fn prefix(self) -> &'static str {
        match self {
            Self::Read => "",
            Self::Change => "change ",
            Self::Take => "take ",
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Function {
    #[serde(skip)]
    pub line: usize,
    pub needs_clock: bool,
    pub needs_input: bool,
    pub fails: std::collections::BTreeSet<Failure>,
    pub access: BTreeMap<String, Access>,
    pub params: Vec<(String, Type)>,
    pub result: Type,
    pub body: Vec<Statement>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum Update {
    Replace,
    Increase,
    Decrease,
}

#[derive(Debug, Serialize)]
pub enum Action {
    Let(String),
    Require(Option<Failure>),
    Ensure,
    Return,
    Variable(String),
    Set(String, Vec<Projection>, Update),
    If(Vec<Statement>, Vec<Statement>),
    For(Option<String>, String, Vec<Statement>),
    While(Vec<Statement>),
    Match(Vec<Arm>),
    Attempt(Vec<Arm>),
    Fail(Failure),
}
impl Action {
    pub fn indices(&self) -> impl Iterator<Item = &Expr> {
        let path: &[Projection] = match self {
            Self::Set(_, path, _) => path,
            _ => &[],
        };
        path.iter().filter_map(|step| match step {
            Projection::Index(index) => Some(index),
            Projection::Field(..) => None,
        })
    }
}
#[derive(Debug, Serialize)]
pub enum Projection {
    Field(String, #[serde(skip)] usize),
    Index(Expr),
}
impl Projection {
    pub fn column(&self) -> usize {
        match self {
            Self::Field(_, column) => *column,
            Self::Index(index) => index.column,
        }
    }
}
#[derive(Debug, Serialize)]
pub struct Arm {
    pub case: String,
    pub binding: Option<String>,
    pub body: Vec<Statement>,
}
#[derive(Debug, Serialize)]
pub struct Statement {
    #[serde(skip)]
    pub line: usize,
    pub action: Action,
    pub expr: Expr,
}
#[derive(Debug, Serialize)]
pub struct Expr {
    #[serde(skip)]
    pub column: usize,
    pub kind: Kind,
}
#[derive(Debug, Serialize)]
pub enum Kind {
    EmptyList(Type),
    Array(Vec<Expr>),
    Index(Box<Expr>, Box<Expr>),
    Text(String),
    Number(i64),
    Boolean(bool),
    Name(String),
    Access(Access, String),
    Variant(String, String, Option<Box<Expr>>),
    Construct(String, Vec<(String, Expr)>),
    Field(Box<Expr>, String),
    Call(String, Vec<Expr>),
    Binary(String, Box<Expr>, Box<Expr>),
}
impl Function {
    pub fn has_effects(&self) -> bool {
        self.needs_clock || self.needs_input
    }

    pub fn capabilities(&self) -> Vec<&'static str> {
        let mut names = Vec::new();
        if self.needs_clock {
            names.push("clock");
        }
        if self.needs_input {
            names.push("input");
        }
        names
    }

    pub fn signature(&self, name: &str) -> String {
        let params = self
            .params
            .iter()
            .map(|(n, t)| format!("{}{n} as {t}", self.access[n].prefix()))
            .collect::<Vec<_>>()
            .join(", ");
        let mut text = format!("function {name}({params}) returns {}", self.result);
        if self.has_effects() {
            text.push_str("\n    needs ");
            text.push_str(&self.capabilities().join(", "));
        }
        if !self.fails.is_empty() {
            let names = self
                .fails
                .iter()
                .map(|f| format!("{f:?}"))
                .collect::<Vec<_>>()
                .join(", ");
            text.push_str(&format!("\n    fails {names}"));
        }
        text
    }
}
