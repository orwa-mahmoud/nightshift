//! Small readings of a text that many records and commands share.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use regex::Regex;

/// Whether `c` is one of the six spaces of ASCII, as a POSIX shell's `[[:space:]]` has them.
#[must_use]
pub fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{b}' | '\u{c}')
}

/// Whether `text` is digits and nothing else, with at least one.
#[must_use]
pub fn is_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

/// `many` of what `one` names, in the singular for one: `1 file`, `3 files`.
#[must_use]
pub fn counted(many: impl std::fmt::Display, one: &str) -> String {
    let many = many.to_string();
    let end = if many == "1" { "" } else { "s" };
    format!("{many} {one}{end}")
}

/// The pattern `text`, one the program itself holds.
///
/// # Panics
/// The pattern does not compile.
#[must_use]
pub fn pattern(text: &str) -> Regex {
    Regex::new(text).expect("a fixed pattern compiles")
}

/// [`pattern`], compiled the first time it is asked for: for a text that is read many times over.
///
/// # Panics
/// As [`pattern`].
#[must_use]
pub fn held_pattern(text: &str) -> Arc<Regex> {
    static HELD: Mutex<Option<HashMap<String, Arc<Regex>>>> = Mutex::new(None);
    let mut held = HELD.lock().unwrap_or_else(PoisonError::into_inner);
    let held = held.get_or_insert_default();
    if let Some(compiled) = held.get(text) {
        return Arc::clone(compiled);
    }
    let compiled = Arc::new(pattern(text));
    held.insert(text.to_owned(), Arc::clone(&compiled));
    compiled
}

/// `n` as the signed number a page's layout and a timeline reckon with.
#[must_use]
pub fn signed(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}
