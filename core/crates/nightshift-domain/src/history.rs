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
    let (mut old, mut first) = (0, None);
    let mut head: Option<String> = None;
    let mut values: HashMap<String, String> = HashMap::new();
    let mut keep = |head: &mut Option<String>,
                    values: &HashMap<String, String>,
                    rows: &mut Vec<(String, String)>| {
        let Some(h) = head.take() else { return };
        let get = |k: &str| values.get(k).cloned().unwrap_or_default();
        let day = day_in(&get("duration"))
            .or_else(|| day_in(&h))
            .unwrap_or("")
            .to_owned();
        let row = format!(
            "| {} | [{}](#{}) | {} | {} | {} |",
            cell(&day),
            cell(title(&h)),
            anchor(&h, &mut used),
            cell(&get("usage")),
            cell(&get("outcome")),
            cell(&get("ending"))
        );
        let at = rows
            .iter()
            .position(|(d, _)| *d <= day)
            .unwrap_or(rows.len());
        rows.insert(at, (day, row));
    };
    for raw in text.split_terminator('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if line == "<!-- nightshift:history -->" {
            old = 1;
            continue;
        }
        if old == 1 {
            if line == "<!-- /nightshift:history -->" {
                old = 2;
            }
            continue;
        }
        if old == 2 {
            old = 0;
            if line.is_empty() {
                continue;
            }
        }
        if let Some(rest) = line.strip_prefix("## ") {
            keep(&mut head, &values, &mut rows);
            values.clear();
            first.get_or_insert(page.len());
            if !(rest.starts_with("Condensed history")
                && rest["Condensed history".len()..].chars().all(|c| c == ' '))
            {
                head = Some(rest.to_owned());
            }
        } else if head.is_some() {
            for name in ["duration", "usage", "outcome", "ending"] {
                if let Some(rest) = line.strip_prefix(name).and_then(|r| r.strip_prefix(':')) {
                    values
                        .entry(name.to_owned())
                        .or_insert_with(|| rest.trim_start_matches(' ').to_owned());
                }
            }
        }
        page.push(raw);
    }
    keep(&mut head, &values, &mut rows);
    let mut out = String::new();
    for (i, line) in page.iter().enumerate() {
        if Some(i) == first && !rows.is_empty() {
            out.push_str("<!-- nightshift:history -->\n| Date | Shift | Time and tokens | Outcome | Ending |\n| --- | --- | --- | --- | --- |\n");
            for (_, row) in &rows {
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
