//! One punch-list change as the shift log writes it, and as a later reading takes it back.

use crate::contract_history::Part;
use crate::own_parts::TEAM_RULE;
use crate::punch::ListChange;

/// Who a later reading records when nobody wrote the change through a command.
pub const HAND: &str = "hand";

/// What a change can be of besides an item.
const PARTS: [&str; 3] = [Part::Contract.key(), Part::Gates.key(), TEAM_RULE];

/// The mark between two changes on one log line.
const BETWEEN: &str = "; ";

/// Where a removed item went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WentTo {
    /// `draft` or `plan`.
    pub kind: String,
    pub id: String,
    pub name: String,
}

/// One change named on a `punch list changed:` line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Noted {
    pub kind: String,
    pub key: String,
    pub label: String,
    pub went_to: Option<WentTo>,
    pub who: String,
}

/// `text` in quotes, with `\` and `"` escaped so a later reading gives `text` back.
fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The log's words for one change, with who made it and, for a move away, where it went.
#[must_use]
pub fn written(change: &ListChange, who: &str, went_to: Option<&WentTo>) -> String {
    if PARTS.contains(&change.kind.as_str()) {
        return format!("the {} changed by {who}", change.kind);
    }
    let mut out = format!("{} {}", change.kind, quoted(&change.label));
    if !change.key.is_empty() && change.key != change.label {
        out.push_str(" (");
        out.push_str(&change.key);
        out.push(')');
    }
    if let Some(to) = went_to {
        out.push_str(" to ");
        out.push_str(&to.kind);
        out.push(' ');
        out.push_str(&to.id);
        out.push(' ');
        out.push_str(&quoted(&to.name));
    }
    out.push_str(" by ");
    out.push_str(who);
    out
}

/// The changes a log message names; empty when it is not a list change.
#[must_use]
pub fn read(message: &str) -> Vec<Noted> {
    let Some(rest) = message.strip_prefix("punch list changed: ") else {
        return Vec::new();
    };
    pieces(rest).into_iter().filter_map(part).collect()
}

/// `rest` split on [`BETWEEN`] outside a quoted title.
fn pieces(rest: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut from = 0;
    let mut at = 0;
    while let Some(c) = rest[at..].chars().next() {
        if c == '"' {
            at = past_quoted(rest, at);
        } else if rest[at..].starts_with(BETWEEN) {
            parts.push(&rest[from..at]);
            at += BETWEEN.len();
            from = at;
        } else {
            at += c.len_utf8();
        }
    }
    parts.push(&rest[from..]);
    parts
}

/// Where the quoted title that opens at `at` in `rest` is over: past its closing quote, or at the end.
fn past_quoted(rest: &str, at: usize) -> usize {
    let opens = at + 1;
    let mut is_escaped = false;
    for (nth, c) in rest[opens..].char_indices() {
        if c == '"' && !is_escaped {
            return opens + nth + 1;
        }
        is_escaped = c == '\\' && !is_escaped;
    }
    rest.len()
}

fn part(said: &str) -> Option<Noted> {
    if said == "the punch list is gone" {
        return None;
    }
    let changed = said
        .strip_prefix("the ")
        .and_then(|rest| rest.split_once(" changed"))
        .filter(|(part, _)| PARTS.contains(part));
    if let Some((part, who)) = changed {
        let who = who.strip_prefix(" by ").unwrap_or("").to_owned();
        return Some(Noted {
            kind: part.to_owned(),
            key: String::new(),
            label: String::new(),
            went_to: None,
            who,
        });
    }
    let (kind, rest) = said.split_once(' ')?;
    if !matches!(kind, "added" | "removed" | "reworded" | "moved") {
        return None;
    }
    let (label, rest) = take_label(rest)?;
    let rest = rest.trim_start();
    let (key, rest) = take_key(rest, &label);
    let rest = rest.trim_start();
    let (went_to, rest) = take_went(rest)?;
    let rest = rest.trim_start();
    let who = if rest.is_empty() {
        String::new()
    } else {
        rest.strip_prefix("by ")?.to_owned()
    };
    Some(Noted {
        kind: kind.to_owned(),
        key,
        label,
        went_to,
        who,
    })
}

/// The title at the start of `rest`, quoted or as an older line wrote it, and what follows.
fn take_label(rest: &str) -> Option<(String, &str)> {
    if rest.starts_with('"') {
        return take_quoted(rest);
    }
    let end = [" (", " to draft ", " to plan ", " by "]
        .into_iter()
        .filter_map(|mark| rest.find(mark))
        .min()
        .unwrap_or(rest.len());
    let label = rest[..end].trim_end();
    (!label.is_empty()).then(|| (label.to_owned(), &rest[end..]))
}

/// A quoted title and the text after its closing quote. `\\` and `\"` are the escapes written
/// now; any other backslash is kept, as an older line holds it.
fn take_quoted(text: &str) -> Option<(String, &str)> {
    let mut chars = text.char_indices();
    if chars.next()?.1 != '"' {
        return None;
    }
    let mut out = String::new();
    while let Some((at, c)) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some((_, n @ ('\\' | '"'))) => out.push(n),
                Some((_, n)) => {
                    out.push('\\');
                    out.push(n);
                }
                None => out.push('\\'),
            }
            continue;
        }
        if c == '"' {
            return Some((out, &text[at + 1..]));
        }
        out.push(c);
    }
    None
}

fn take_key<'a>(rest: &'a str, label: &str) -> (String, &'a str) {
    let Some(inner) = rest.strip_prefix('(') else {
        return (label.to_owned(), rest);
    };
    let Some((key, after)) = inner.split_once(')') else {
        return (label.to_owned(), rest);
    };
    if key.is_empty()
        || !key
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    {
        return (label.to_owned(), rest);
    }
    (key.to_owned(), after)
}

fn take_went(rest: &str) -> Option<(Option<WentTo>, &str)> {
    let Some(rest) = rest.strip_prefix("to ") else {
        return Some((None, rest));
    };
    let (kind, rest) = rest.split_once(' ')?;
    if kind != "draft" && kind != "plan" {
        return None;
    }
    let (id, rest) = rest.split_once(' ')?;
    if id.is_empty() {
        return None;
    }
    let (name, rest) = take_quoted(rest.trim_start())?;
    Some((
        Some(WentTo {
            kind: kind.to_owned(),
            id: id.to_owned(),
            name,
        }),
        rest,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::punch::ListChange;

    #[test]
    fn a_change_written_with_who_and_where_is_read_back() {
        let change = ListChange {
            kind: "removed".into(),
            key: "aa11".into(),
            label: "1. One.".into(),
        };
        let to = WentTo {
            kind: "plan".into(),
            id: "later".into(),
            name: "Later".into(),
        };
        let line = format!(
            "punch list changed: {}",
            written(&change, "hand", Some(&to))
        );
        let noted = read(&line);
        assert_eq!(noted.len(), 1);
        assert_eq!(noted[0].key, "aa11");
        assert_eq!(
            noted[0].went_to.as_ref().map(|w| w.id.as_str()),
            Some("later")
        );
        assert_eq!(noted[0].who, "hand");
    }

    #[test]
    fn an_older_line_without_who_still_names_the_item() {
        let noted = read("punch list changed: added \"3. Three.\"");
        assert_eq!(noted[0].kind, "added");
        assert_eq!(noted[0].label, "3. Three.");
        assert_eq!(noted[0].who, "");
    }

    #[test]
    fn a_title_is_read_back_whatever_it_holds() {
        for label in [
            "Fix A; B",
            "Say \"hello\"",
            "Time · later",
            "path\\to\\file",
        ] {
            let change = ListChange {
                kind: "reworded".into(),
                key: "aa11".into(),
                label: label.into(),
            };
            let to = WentTo {
                kind: "draft".into(),
                id: "d1d1".into(),
                name: label.into(),
            };
            let written_one = written(&change, "hand", Some(&to));
            let other = ListChange {
                kind: "added".into(),
                key: "bb22".into(),
                label: "plain".into(),
            };
            let line = format!(
                "punch list changed: {}{BETWEEN}{}",
                written_one,
                written(&other, "hand", None)
            );
            let noted = read(&line);
            assert_eq!(noted.len(), 2, "{line}");
            assert_eq!(noted[0].label, label, "{line}");
            assert_eq!(
                noted[0].went_to.as_ref().map(|w| w.name.as_str()),
                Some(label),
                "{line}"
            );
            assert_eq!(noted[1].key, "bb22", "{line}");
            let log = format!("2026-12-29 12:00:00 · {line}");
            let (_, message) = log.split_once(" · ").expect("the stamp");
            assert_eq!(read(message)[0].label, label, "{log}");
        }
    }

    #[test]
    fn an_older_quoted_title_keeps_a_backslash_and_a_middle_dot() {
        let noted = read("punch list changed: added \"path\\to · later\"");
        assert_eq!(noted[0].label, "path\\to · later");
    }
}
