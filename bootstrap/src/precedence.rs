//! Both compiler stages use the same Byg operator ranks and lexer tables.
use crate::cache::Cache;
use crate::interpreter::Interpreter;
use crate::model::Diagnostic;
use crate::{check, parser};
use std::collections::BTreeMap;
use std::sync::OnceLock;

static TABLE: OnceLock<BTreeMap<&'static str, u8>> = OnceLock::new();

pub fn lookup(operator: &str) -> u8 {
    if let Some(table) = TABLE.get() {
        return table.get(operator).copied().unwrap_or_default();
    }
    // Only equality and conjunction are needed to read the rank module.
    match operator {
        "==" => 2,
        "and" => 1,
        _ => 0,
    }
}

#[cfg(test)]
pub fn initialize_for_tests() {
    static INITIALIZE: std::sync::Once = std::sync::Once::new();
    INITIALIZE.call_once(|| initialize().expect("compiler tables"));
}

pub fn initialize() -> Result<(), Vec<Diagnostic>> {
    let p = parser::parse(include_str!(
        "../../compiler/packages/frontend/precedence.byg"
    ))?;
    check::analyze(&p, &Cache::disabled())?;
    let mut interpreter = Interpreter::new(&p);
    let mut table = BTreeMap::new();
    for op in [
        "or", "and", "==", "!=", "<=", ">=", "<", ">", "+", "-", "*", "/",
    ] {
        let rank = interpreter.operator_rank(op).map_err(|e| vec![e])?;
        if !(1..=5).contains(&rank) {
            return Err(vec![Diagnostic::new(
                "BYG9007",
                format!("invalid bootstrap operator rank for {op}"),
            )]);
        }
        table.insert(op, rank as u8);
    }
    TABLE.set(table).expect("initialize the parser once");
    initialize_lexer()
}

#[derive(Debug)]
pub struct Lexer {
    classes: [usize; 128],
    transitions: [[u8; 10]; 6],
}

static LEXER: OnceLock<Lexer> = OnceLock::new();
pub fn lexer() -> Option<&'static Lexer> {
    LEXER.get()
}

impl Lexer {
    pub fn next(&self, state: u8, byte: u8) -> u8 {
        let kind = self
            .classes
            .get(usize::from(byte))
            .copied()
            .unwrap_or_default();
        self.transitions[usize::from(state)][kind]
    }
}
fn initialize_lexer() -> Result<(), Vec<Diagnostic>> {
    let mut p = parser::parse(include_str!(
        "../../compiler/packages/frontend/characters.byg"
    ))?;
    let lexer = parser::parse(include_str!("../../compiler/packages/frontend/lexer.byg"))?;
    p.functions.extend(lexer.functions);
    p.records.extend(lexer.records);
    check::analyze(&p, &Cache::disabled())?;
    let mut interpreter = Interpreter::new(&p);
    let mut classes = [0; 128];
    for (byte, kind) in classes.iter_mut().enumerate() {
        let value = interpreter
            .call("byte_class", &[byte as i64])
            .map_err(|e| vec![e])?;
        if !(0..10).contains(&value) {
            return Err(vec![Diagnostic::new("BYG9007", "invalid lexer byte class")]);
        }
        *kind = value as usize;
    }
    let mut transitions = [[0; 10]; 6];
    for (state, row) in transitions.iter_mut().enumerate() {
        for (kind, action) in row.iter_mut().enumerate() {
            let value = interpreter
                .call("transition", &[state as i64, kind as i64])
                .map_err(|e| vec![e])?;
            if !(1..=10).contains(&value) || (state == 0 && value == 7) {
                return Err(vec![Diagnostic::new("BYG9007", "invalid lexer transition")]);
            }
            *action = value as u8;
        }
    }
    LEXER
        .set(Lexer {
            classes,
            transitions,
        })
        .expect("initialize the lexer once");
    Ok(())
}
