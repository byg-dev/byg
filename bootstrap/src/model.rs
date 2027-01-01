use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Serialize)]
pub struct Diagnostic {
    pub id: &'static str,
    pub message: String,
    pub line: usize,
    pub column: usize,
}
impl Diagnostic {
    pub fn new(id: &'static str, message: impl Into<String>) -> Self {
        Self {
            id,
            message: message.into(),
            line: 0,
            column: 0,
        }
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
pub type Program = BTreeMap<String, Function>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Type {
    Integer,
    Bool,
}
impl Type {
    pub fn llvm(self) -> &'static str {
        match self {
            Self::Integer => "i64",
            Self::Bool => "i1",
        }
    }
}
#[derive(Debug, Serialize)]
pub struct Function {
    #[serde(skip)]
    pub line: usize,
    pub params: Vec<(String, Type)>,
    pub result: Type,
    pub body: Vec<Statement>,
}
#[derive(Debug, Serialize)]
pub enum Action {
    Let(String),
    Require,
    Return,
    When(#[serde(skip)] usize, Box<Expr>),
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
    Number(i64),
    Boolean(bool),
    Name(String),
    Call(String, Vec<Expr>),
    Binary(String, Box<Expr>, Box<Expr>),
}
impl Function {
    pub fn signature(&self, name: &str) -> String {
        let params = self
            .params
            .iter()
            .map(|(n, t)| format!("{n} as {t:?}"))
            .collect::<Vec<_>>()
            .join(", ");
        format!("function {name}({params}) returns {:?}", self.result)
    }
}
