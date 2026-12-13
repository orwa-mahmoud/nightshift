//! The history index's table of shifts: one row per `## ` entry, newest first, between the
//! history markers above the first entry. A field an entry does not record reads unavailable.

use std::collections::HashMap;

fn cell(s: &str) -> String {
    if s.is_empty() {
        "unavailable".to_owned()
    } else {
        s.replace('|', "\\|")
    }
}

/// GitHub's link to a heading: lower case, punctuation dropped, each space a hyphen, a repeat
/// numbered.
fn anchor(s: &str, used: &mut HashMap<String, usize>) -> String {
    let mut a = s.to_ascii_lowercase();
    for mark in ["—", "–", "·", "→", "…"] {
        a = a.replace(mark, "");
    }
    let a: String = a
        .chars()
        .filter(|c| !"[]!\"#$%&'()*+,./:;<=>?@\\^`{|}~".contains(*c))
        .map(|c| if c == ' ' { '-' } else { c })
        .collect();
    let seen = used.entry(a.clone()).or_insert(0);
    *seen += 1;
    if *seen > 1 {
        format!("{a}-{}", *seen - 1)
    } else {
        a
    }
}

fn title(s: &str) -> &str {
    s.find(" — ").map_or(s, |i| &s[i + " — ".len()..])
}

fn day_in(s: &str) -> Option<&str> {
    let b = s.as_bytes();
    (0..b.len().saturating_sub(9)).find_map(|i| {
        let w = &b[i..i + 10];
        let shape = w.iter().enumerate().all(|(j, c)| {
            if j == 4 || j == 7 {
                *c == b'-'
            } else {
                c.is_ascii_digit()
            }
        });
        shape.then(|| &s[i..i + 10])
    })
}

/// The history index with its table rewritten.
#[must_use]
pub fn table(text: &str) -> String {
    let mut page: Vec<&str> = Vec::new();
    let mut rows: Vec<(String, String)> = Vec::new();
    let mut used = HashMap::new();
    let mut old = OldTable::Outside;
    let mut first = None;
    let mut head: Option<String> = None;
    let mut values: HashMap<String, String> = HashMap::new();
    for raw in text.split_terminator('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if old.skips(line) {
            continue;
        }
        if let Some(rest) = line.strip_prefix("## ") {
            if let Some(h) = head.take() {
                insert_row(&mut rows, history_row(&h, &values, &mut used));
            }
            values.clear();
            first.get_or_insert(page.len());
            if !is_condensed_heading(rest) {
                head = Some(rest.to_owned());
            }
        } else if head.is_some() {
            read_value(line, &mut values);
        }
        page.push(raw);
    }
    if let Some(h) = head.take() {
        insert_row(&mut rows, history_row(&h, &values, &mut used));
    }
    with_table(&page, first, &rows)
}

/// Where a scan stands against the table an earlier rewrite wrote.
#[derive(Clone, Copy, PartialEq, Eq)]
enum OldTable {
    Outside,
    Inside,
    /// The table just closed; the blank line after it goes with it.
    Closed,
}

impl OldTable {
    /// Whether `line` belongs to the old table, which the rewrite drops.
    fn skips(&mut self, line: &str) -> bool {
        if line == "<!-- nightshift:history -->" {
            *self = Self::Inside;
            return true;
        }
        match self {
            Self::Outside => false,
            Self::Inside => {
                if line == "<!-- /nightshift:history -->" {
                    *self = Self::Closed;
                }
                true
            }
            Self::Closed => {
                *self = Self::Outside;
                line.is_empty()
            }
        }
    }
}

/// Whether a `## ` heading is the condensed history's, which is no shift.
fn is_condensed_heading(rest: &str) -> bool {
    rest.starts_with("Condensed history")
        && rest["Condensed history".len()..].chars().all(|c| c == ' ')
}

/// The first `name:` line of each field a row shows.
fn read_value(line: &str, values: &mut HashMap<String, String>) {
    for name in ["duration", "usage", "outcome", "ending"] {
        if let Some(rest) = line.strip_prefix(name).and_then(|r| r.strip_prefix(':')) {
            values
                .entry(name.to_owned())
                .or_insert_with(|| rest.trim_start_matches(' ').to_owned());
        }
    }
}

/// A shift's row, with the day it sorts by: from its duration, else its heading.
fn history_row(
    h: &str,
    values: &HashMap<String, String>,
    used: &mut HashMap<String, usize>,
) -> (String, String) {
    let get = |k: &str| values.get(k).cloned().unwrap_or_default();
    let day = day_in(&get("duration"))
        .or_else(|| day_in(h))
        .unwrap_or("")
        .to_owned();
    let row = format!(
        "| {} | [{}](#{}) | {} | {} | {} |",
        cell(&day),
        cell(title(h)),
        anchor(h, used),
        cell(&get("usage")),
        cell(&get("outcome")),
        cell(&get("ending"))
    );
    (day, row)
}

/// Inserts a row before the first row of its day or earlier, so the newest come first.
fn insert_row(rows: &mut Vec<(String, String)>, (day, row): (String, String)) {
    let at = rows
        .iter()
        .position(|(d, _)| *d <= day)
        .unwrap_or(rows.len());
    rows.insert(at, (day, row));
}

/// The page with the table written above its first shift heading, at line `first`.
fn with_table(page: &[&str], first: Option<usize>, rows: &[(String, String)]) -> String {
    let mut out = String::new();
    for (i, line) in page.iter().enumerate() {
        if Some(i) == first && !rows.is_empty() {
            out.push_str("<!-- nightshift:history -->\n| Date | Shift | Time and tokens | Outcome | Ending |\n| --- | --- | --- | --- | --- |\n");
            for (_, row) in rows {
                out.push_str(row);
                out.push('\n');
            }
            out.push_str("<!-- /nightshift:history -->\n\n");
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}
