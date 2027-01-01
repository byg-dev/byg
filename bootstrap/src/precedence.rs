//! Bootstrap the single-character operator table from a Byg compiler module.
//! The seed parser recognizes logical operations and compound comparisons.
use crate::cache::Cache;
use crate::interpreter::Interpreter;
use crate::model::Diagnostic;
use crate::{check, parser};
use std::sync::OnceLock;

static TABLE: OnceLock<[u8; 128]> = OnceLock::new();

pub fn lookup(code: u8) -> u8 {
    TABLE.get().map_or(0, |t| t[usize::from(code)])
}
pub fn initialize() -> Result<(), Vec<Diagnostic>> {
    let p = parser::parse(include_str!("../../compiler/precedence.byg"))?;
    check::analyze(&p, &Cache::disabled())?;
    let mut interpreter = Interpreter::new(&p);
    let mut table = [0; 128];
    for &byte in b"+-*/<>" {
        let rank = interpreter
            .call("single_operator", &[i64::from(byte)])
            .map_err(|e| vec![e])?;
        if !(1..=5).contains(&rank) {
            return Err(vec![Diagnostic::new(
                "BYG9007",
                "invalid bootstrap operator rank",
            )]);
        }
        table[usize::from(byte)] = rank as u8;
    }
    TABLE.set(table).expect("initialize the parser once");
    initialize_words()
}

static WORD: OnceLock<[bool; 128]> = OnceLock::new();
pub fn word(byte: u8) -> bool {
    if !byte.is_ascii() {
        return false;
    }
    match WORD.get() {
        Some(table) => table[usize::from(byte)],
        None => byte.is_ascii_alphanumeric() || byte == b'_',
    }
}
fn initialize_words() -> Result<(), Vec<Diagnostic>> {
    let p = parser::parse(include_str!("../../compiler/characters.byg"))?;
    check::analyze(&p, &Cache::disabled())?;
    let mut interpreter = Interpreter::new(&p);
    let mut table = [false; 128];
    for (byte, accepted) in table.iter_mut().enumerate() {
        *accepted = interpreter
            .call("word_character", &[byte as i64])
            .map_err(|e| vec![e])?
            == 1;
    }
    WORD.set(table).expect("initialize the lexer once");
    Ok(())
}
