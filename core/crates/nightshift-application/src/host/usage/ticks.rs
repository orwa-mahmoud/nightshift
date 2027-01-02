//! When an item was ticked, read from the shift's marks.

use std::path::Path;

use nightshift_domain::usage as domain;
use nightshift_domain::usage_scan;

use super::transcripts::{of_lines, read_kind, transcript_spent};
use super::{host_totals, table, total};
use crate::project::site::Site;
use crate::system::agent_records;
use crate::system::clock::epoch_now;

/// A segment row's columns, as the table writes them.
pub(super) struct Row {
    pub(super) path: String,
    pub(super) host: String,
    model: String,
    pub(super) source: String,
    cur: String,
}

pub(super) fn rows(site: &Site) -> Option<Vec<Row>> {
    let text = table(site)?;
    // Only complete lines: a row still being written is read once it is whole.
    let complete = text.rfind('\n').map_or("", |at| &text[..at]);
    Some(
        complete
            .split('\n')
            .filter(|line| !line.is_empty())
            .map(|line| {
                let c: Vec<&str> = line.split('\t').collect();
                let cell = |n: usize| c.get(n).copied().unwrap_or("").to_owned();
                Row {
                    path: cell(0),
                    host: cell(1),
                    model: cell(2),
                    source: cell(3),
                    cur: cell(6),
                }
            })
            .collect(),
    )
}

/// The rows whose transcript can be read, each file once.
pub(super) fn readable(site: &Site) -> Vec<Row> {
    let mut seen: Vec<String> = Vec::new();
    rows(site)
        .unwrap_or_default()
        .into_iter()
        .filter(|row| {
            read_kind(&row.source).is_some() && agent_records::is_kept(Path::new(&row.path))
        })
        .filter(|row| {
            let fresh = !seen.contains(&row.path);
            seen.push(row.path.clone());
            fresh
        })
        .collect()
}

pub(super) fn key(row: &Row) -> String {
    format!(
        "{}/{}",
        row.host,
        if row.model.is_empty() {
            "-"
        } else {
            &row.model
        }
    )
}

/// The earliest line after `since` (or at it, when `inclusive`) that edits the item's box from open
/// to ticked; a line that only quotes the ticked box is not the edit.
fn first_tick(path: &Path, label: &str, since: i64, inclusive: bool) -> Option<i64> {
    let (ticked, open) = domain::boxes(label);
    of_lines(path, |lines| {
        lines
            .filter(|line| line.contains(&ticked) && line.contains(&open))
            .filter_map(|line| usage_scan::line_epoch(&line))
            .find(|at| if inclusive { *at >= since } else { *at > since })
    })?
}

/// The epoch of the earliest line after `since` in `path` that ticks the item's box.
#[must_use]
pub fn earliest_tick(path: &Path, label: &str, since: i64) -> Option<i64> {
    first_tick(path, label, since, false)
}

/// When a transcript shows the item ticked well before now and no hook recorded it:
/// `epoch\ttotal\thost-totals` for that moment, with what that session spent after it taken
/// back out. `None` when no transcript shows the edit or the tick is recent.
#[must_use]
pub fn late_tick(site: &Site, label: &str, since: i64) -> Option<String> {
    let mut best: Option<(i64, &Row)> = None;
    let all = rows(site)?;
    for row in all.iter().filter(|r| {
        matches!(
            r.source.as_str(),
            "rollout" | "transcript" | "transcript-incremental"
        )
    }) {
        let path = Path::new(&row.path);
        if row.cur.is_empty() || !agent_records::is_kept(path) {
            continue;
        }
        if let Some(at) = first_tick(path, label, since, true) {
            if best.is_none_or(|(b, _)| at < b) {
                best = Some((at, row));
            }
        }
    }
    let (at, row) = best?;
    if epoch_now() - at <= 120 {
        return None;
    }
    let reading = transcript_spent(Path::new(&row.path), &row.source, 0, at)?;
    let spent = domain::sub(&row.cur, &reading);
    let total = domain::sub(&total(site).unwrap_or_default(), &spent);
    let own = key(row);
    let hosts = host_totals(site)
        .unwrap_or_default()
        .split(';')
        .filter(|part| !part.is_empty())
        .map(|part| match part.split_once(':') {
            Some((k, rest)) if k == own => format!("{k}:{}", domain::sub(rest, &spent)),
            _ => part.to_owned(),
        })
        .collect::<Vec<_>>()
        .join(";");
    Some(format!("{at}\t{total}\t{hosts}\n"))
}
