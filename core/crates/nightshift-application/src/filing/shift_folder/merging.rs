//! Two copies of one record put together, with nothing of either lost.

use nightshift_domain::carry::blocks;
use nightshift_domain::inbox::Piece;
use nightshift_domain::receipt_sessions::{authored, is_measured};
use nightshift_domain::{inbox, plan};

use super::ended;

/// The page two copies are when they differ only in what the runtime writes into it: the live one,
/// which it wrote to last, unless only the filed one holds what the runtime measured.
#[must_use]
pub(crate) fn one_page<'a>(live: &'a str, filed: &'a str) -> Option<&'a str> {
    (authored(live) == authored(filed)).then(|| {
        if is_measured(live) || !is_measured(filed) {
            live
        } else {
            filed
        }
    })
}

/// The path as a Git ignore pattern that names it alone.
pub(super) fn ignore_pattern(path: &str) -> String {
    let mut out = String::new();
    for c in path.chars() {
        if matches!(c, '\\' | '*' | '?' | '[' | ' ') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The list above its first item, without the blank lines that lead to it.
fn contract(text: &str) -> &str {
    let first = blocks(text).first().and_then(|b| text.find(&b.text));
    text[..first.unwrap_or(text.len())].trim_end()
}

/// The filed list with the live one's items it lacks; `None` when they are not one list: another
/// contract, or an item that reads differently on the two sides.
pub(super) fn merged_list(live: &str, filed: &str) -> Option<String> {
    if contract(live) != contract(filed) {
        return None;
    }
    let there = blocks(filed);
    let mut add = String::new();
    for item in blocks(live) {
        if there.iter().any(|b| b.text == item.text) {
            continue;
        }
        if there.iter().any(|b| {
            (&b.id, &b.label) == (&item.id, &item.label) || !b.id.is_empty() && b.id == item.id
        }) {
            return None;
        }
        add.push_str(&item.text);
        add.push('\n');
    }
    Some(if add.is_empty() {
        filed.to_owned()
    } else {
        plan::insert_items(filed, &add)
    })
}

/// The filed log with the lines the live one gained after it, which an earlier attempt may have
/// added already.
pub(crate) fn merged_log(live: &str, filed: &str) -> String {
    let body = live
        .split_once('\n')
        .filter(|(head, _)| head.starts_with("# "))
        .map_or(live, |(_, body)| body);
    let filed = ended(filed);
    let body = ended(body);
    if body.trim().is_empty() || filed.ends_with(&body) {
        return filed;
    }
    filed + &body
}

/// The filed log of entries with each entry, reference and line of the live one below its rule
/// that it lacks; a pointer to what was filed has nothing to point at any more.
pub(super) fn merged_entries(live: &str, filed: &str) -> String {
    let read = inbox::read(live);
    let rule = read.rule.unwrap_or(0);
    let mut out = ended(filed);
    let mut at = 0;
    for piece in &read.pieces {
        let (start, count, text) = match piece {
            Piece::Kept(text) => (at + 1, 1, text.as_str()),
            Piece::Entry { start, text } => (*start, text.split('\n').count(), text.as_str()),
        };
        at = start + count - 1;
        let text = text.trim_end();
        let dropped = start <= rule
            || text.is_empty()
            || text.starts_with("# ")
            || text.trim_start_matches("- ").starts_with("Filed:");
        if dropped || format!("\n{out}").contains(&format!("\n{text}\n")) {
            continue;
        }
        out.push_str(text);
        out.push('\n');
    }
    out
}
