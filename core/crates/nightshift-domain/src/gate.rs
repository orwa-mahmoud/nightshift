//! The clock-out gate's bookkeeping of which closed items still need a tick mark. The gate does not
//! see a tick happen; it sees which boxes are closed when a stop is tried, and each completion gets
//! one mark. A box seen open again supersedes its earlier completions.

use crate::punch;

/// Short reminders in a row before the whole contract is sent again, when no rule says.
pub const DEFAULT_REMINDER_LIMIT: u64 = 10;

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
    let mut ignored = reopened_counts(reopened);
    let mut charged = charged_counts(marks);
    let added = if observe {
        observe_reopened(open, closed, &charged, &mut ignored)
    } else {
        Vec::new()
    };
    let mut out = Vec::new();
    for label in closed {
        let c = charged.get(label);
        if c > ignored.get(label) {
            charged.set(label, c - 1);
        } else {
            out.push(label.clone());
        }
    }
    (out, added)
}

/// A count per label, in the order the labels first came.
#[derive(Default)]
struct Counts(Vec<(String, i64)>);

impl Counts {
    fn get(&self, label: &str) -> i64 {
        self.0.iter().find(|(l, _)| l == label).map_or(0, |e| e.1)
    }

    fn set(&mut self, label: &str, n: i64) {
        match self.0.iter_mut().find(|(l, _)| l == label) {
            Some(e) => e.1 = n,
            None => self.0.push((label.to_owned(), n)),
        }
    }
}

/// The completions each label had when its box was last seen open again, from the
/// `count\tlabel` lines.
fn reopened_counts(reopened: &str) -> Counts {
    let mut ignored = Counts::default();
    for row in reopened.split_terminator('\n') {
        let f: Vec<&str> = row.split('\t').collect();
        if f.len() == 2 && !f[0].is_empty() && f[0].bytes().all(|b| b.is_ascii_digit()) {
            ignored.set(f[1], f[0].parse().unwrap_or(0));
        }
    }
    ignored
}

/// The tick marks each label carries; the arming line and marks of other kinds do not count.
fn charged_counts(marks: &str) -> Counts {
    let mut charged = Counts::default();
    for (i, row) in marks.split_terminator('\n').enumerate() {
        let f: Vec<&str> = row.split('\t').collect();
        let label = f.get(1).copied().unwrap_or("");
        if i == 0 && label == "arm" {
            continue;
        }
        if f.len() >= 4 && !f[3].is_empty() && f[3] != "tick" {
            continue;
        }
        charged.set(label, charged.get(label) + 1);
    }
    charged
}

/// The `count\tlabel` lines for open boxes whose marks outnumber their closed boxes beyond what
/// was already recorded, each recorded in `ignored`.
fn observe_reopened(
    open: &[String],
    closed: &[String],
    charged: &Counts,
    ignored: &mut Counts,
) -> Vec<String> {
    let count_closed =
        |label: &str| i64::try_from(closed.iter().filter(|c| *c == label).count()).unwrap_or(0);
    let mut added = Vec::new();
    let mut seen: Vec<&String> = Vec::new();
    for label in open {
        if seen.contains(&label) {
            continue;
        }
        seen.push(label);
        let count = charged.get(label) - count_closed(label);
        if count > ignored.get(label) {
            ignored.set(label, count);
            added.push(format!("{count}\t{label}"));
        }
    }
    added
}
