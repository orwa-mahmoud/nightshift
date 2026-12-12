//! The clock-out gate's bookkeeping of which closed items still need a tick mark. The gate does not
//! see a tick happen; it sees which boxes are closed when a stop is tried, and each completion gets
//! one mark. A box seen open again supersedes its earlier completions.

use crate::punch;

/// Every closed item's label, in list order; one whose label cannot be read is `item <n>`, n its
/// place among the closed.
#[must_use]
pub fn ticked_labels(text: &str) -> Vec<String> {
    punch::items_any(text)
        .into_iter()
        .filter(|(closed, _)| *closed)
        .enumerate()
        .map(|(n, (_, label))| {
            if label.is_empty() {
                format!("item {}", n + 1)
            } else {
                label
            }
        })
        .collect()
}

/// The closed items that still need a mark, in list order, and the reopened counts an observing
/// call adds (`count\tlabel` lines). `marks` and `reopened` are the files' text.
#[must_use]
pub fn uncharged(
    marks: &str,
    reopened: &str,
    open: &[String],
    closed: &[String],
    observe: bool,
) -> (Vec<String>, Vec<String>) {
    let mut ignored: Vec<(String, i64)> = Vec::new();
    let set = |list: &mut Vec<(String, i64)>, label: &str, n: i64| match list
        .iter_mut()
        .find(|(l, _)| l == label)
    {
        Some(e) => e.1 = n,
        None => list.push((label.to_owned(), n)),
    };
    let get = |list: &[(String, i64)], label: &str| {
        list.iter().find(|(l, _)| l == label).map_or(0, |e| e.1)
    };
    for row in reopened.split_terminator('\n') {
        let f: Vec<&str> = row.split('\t').collect();
        if f.len() == 2 && !f[0].is_empty() && f[0].bytes().all(|b| b.is_ascii_digit()) {
            set(&mut ignored, f[1], f[0].parse().unwrap_or(0));
        }
    }
    let mut charged: Vec<(String, i64)> = Vec::new();
    for (i, row) in marks.split_terminator('\n').enumerate() {
        let f: Vec<&str> = row.split('\t').collect();
        let label = f.get(1).copied().unwrap_or("");
        if i == 0 && label == "arm" {
            continue;
        }
        if f.len() >= 4 && !f[3].is_empty() && f[3] != "tick" {
            continue;
        }
        let n = get(&charged, label) + 1;
        set(&mut charged, label, n);
    }
    let count_closed =
        |label: &str| i64::try_from(closed.iter().filter(|c| *c == label).count()).unwrap_or(0);
    let mut added = Vec::new();
    if observe {
        let mut seen: Vec<&String> = Vec::new();
        for label in open {
            if seen.contains(&label) {
                continue;
            }
            seen.push(label);
            let count = get(&charged, label) - count_closed(label);
            if count <= get(&ignored, label) {
                continue;
            }
            set(&mut ignored, label, count);
            added.push(format!("{count}\t{label}"));
        }
    }
    let mut out = Vec::new();
    for label in closed {
        let c = get(&charged, label);
        if c > get(&ignored, label) {
            set(&mut charged, label, c - 1);
        } else {
            out.push(label.clone());
        }
    }
    (out, added)
}
