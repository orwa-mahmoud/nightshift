//! Changing single facts of an entry while every other line stays as it is written.

use super::entry::{facts, fence_line, Text};
use super::{CHECK_KEYS, COLOR};

/// The index of each line of `text` with its comments removed; a line inside a comment is left
/// out.
fn read_lines(text: &str) -> Vec<(usize, String)> {
    let mut t = Text::new();
    text.split('\n')
        .enumerate()
        .filter_map(|(n, raw)| t.line(raw).map(|line| (n, line)))
        .collect()
}

/// Set the line that `opens` with a fact's name to `given`: written over the one `headed` holds, or
/// added below the heading. With nothing given it stays, and goes when `goes` says so.
fn set_line(lines: &mut Vec<String>, headed: &str, opens: &str, given: Option<String>, goes: bool) {
    let held = read_lines(headed)
        .iter()
        .find(|(_, l)| l.starts_with(opens))
        .map(|(n, _)| *n);
    match (given, held) {
        (Some(v), Some(n)) => lines[n] = format!("{opens} {v}"),
        (Some(v), None) => lines
            .splice(1..1, [String::new(), format!("{opens} {v}")])
            .for_each(drop),
        (None, Some(n)) if goes => drop(lines.remove(n)),
        (None, _) => {}
    }
}

/// `text` with its heading and the facts its rule reads set from a form: the title and the
/// description go into the first H1 (with a shift's `ending` between them), a gate stack's
/// `match` into its `Match:` line, a label's `color` into its `Color:` line, and an evidence entry's `files`, `min` and `type` into its
/// check block. A part the text lacks is added; a fact left empty is left as the text has it. What
/// an entry may go without is taken out when the form empties it: a label's colour, a line of a profile, and
/// a check block whose three keys are all empty.
#[must_use]
pub fn revised(
    text: &str,
    rule: &str,
    title: &str,
    description: &str,
    given: &[(String, String)],
) -> String {
    let fact = |name: &str| {
        given
            .iter()
            .find(|(n, v)| n == name && !v.trim().is_empty())
            .map(|(_, v)| v.trim().to_owned())
    };
    let emptied = |name: &str| given.iter().any(|(n, v)| n == name && v.trim().is_empty());
    let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
    let ending = fact("ending").or_else(|| {
        facts(text, rule)
            .into_iter()
            .find(|(n, _)| *n == "ending")
            .map(|(_, v)| v)
    });
    let mut parts = vec![title.trim().to_owned()];
    if rule == "shift" {
        parts.push(ending.unwrap_or_default());
    }
    if !description.trim().is_empty() || rule == "shift" {
        parts.push(description.trim().to_owned());
    }
    let h1 = format!("# {}", parts.join(" — "));
    match read_lines(text).iter().find(|(_, l)| l.starts_with("# ")) {
        Some((n, _)) => lines[*n] = h1,
        None => lines.splice(0..0, [h1, String::new()]).for_each(drop),
    }
    let headed = lines.join("\n");
    match rule {
        "match" => set_line(&mut lines, &headed, "Match:", fact("match"), false),
        "label" => set_line(&mut lines, &headed, COLOR, fact("color"), emptied("color")),
        _ => {}
    }
    if let Some(lang) = rule.strip_prefix("fence:") {
        if CHECK_KEYS.iter().all(|name| emptied(name)) {
            drop_block(&mut lines, &headed, lang);
        } else {
            set_block(&mut lines, &headed, lang, &fact);
        }
    }
    if rule == crate::profile::RULE {
        let read = read_lines(&lines.join("\n"));
        let said = |name: &str| {
            let given = given.iter().find(|(n, _)| n == name);
            given.map(|(_, v)| v.trim().to_owned())
        };
        crate::profile::set_lines(&mut lines, &read, &said);
    }
    lines.join("\n")
}

/// Take an entry's check block out, with its fence lines, when it has one.
fn drop_block(lines: &mut Vec<String>, text: &str, lang: &str) {
    let read = read_lines(text);
    let Some(at) = read.iter().position(|(_, l)| fence_line(l, lang)) else {
        return;
    };
    let past = read[at + 1..]
        .iter()
        .find(|(_, l)| fence_line(l, ""))
        .map_or(lines.len(), |(n, _)| n + 1);
    lines.drain(read[at].0..past);
}

/// Set the keys of an entry's check block from a form, adding the block at the end when the text
/// has none and a key is given.
fn set_block(
    lines: &mut Vec<String>,
    text: &str,
    lang: &str,
    fact: &dyn Fn(&str) -> Option<String>,
) {
    let names = CHECK_KEYS;
    if names.iter().all(|n| fact(n).is_none()) {
        return;
    }
    let read = read_lines(text);
    let Some(open) = read.iter().position(|(_, l)| fence_line(l, lang)) else {
        while lines.last().is_some_and(String::is_empty) {
            lines.pop();
        }
        lines.push(String::new());
        lines.push(format!("```{lang}"));
        lines.extend(
            names
                .iter()
                .filter_map(|n| fact(n).map(|v| format!("{n}: {v}"))),
        );
        lines.push("```".to_owned());
        lines.push(String::new());
        return;
    };
    let close = read[open + 1..]
        .iter()
        .find(|(_, l)| fence_line(l, ""))
        .map_or(lines.len(), |(n, _)| *n);
    let mut at = close;
    for name in names {
        let Some(v) = fact(name) else { continue };
        let line = format!("{name}: {v}");
        let held = read[open + 1..]
            .iter()
            .take_while(|(n, _)| *n < close)
            .find(|(_, l)| l.split_once(':').is_some_and(|(k, _)| k == name));
        if let Some((n, _)) = held {
            lines[*n] = line;
        } else {
            lines.insert(at, line);
            at += 1;
        }
    }
}
