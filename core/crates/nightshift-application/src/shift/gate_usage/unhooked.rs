//! Spans no hook marked, closed from what the hosts' transcripts show.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use nightshift_domain::punch;

use super::row::session_row;
use super::{item_is_open, set_active};
use crate::host::usage;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::receipt::receipts_index;
use crate::shift::shift_log;
use crate::shift::shift_records as records;
use crate::system::agent_records;
use crate::system::lock::PidLock;

/// The running totals the last mark at or before `end` holds: `(total, host totals)`.
fn totals_at(marks: &str, end: i64) -> (String, String) {
    let mut out = (String::new(), String::new());
    for line in marks.split_terminator('\n') {
        let c: Vec<&str> = line.split('\t').collect();
        let at = c.first().copied().unwrap_or("");
        if !at.is_empty()
            && at.bytes().all(|b| b.is_ascii_digit())
            && at.parse::<i64>().is_ok_and(|a| a <= end)
        {
            out = (
                c.get(2).copied().unwrap_or("").to_owned(),
                c.get(4).copied().unwrap_or("").to_owned(),
            );
        }
    }
    out
}

fn readable_rows(site: &Site) -> Vec<PathBuf> {
    let Some(table) = usage::dir(site)
        .and_then(|d| fs::read_to_string(d.join(nightshift_domain::layout::SEGMENTS_FILE)).ok())
    else {
        return Vec::new();
    };
    let complete = table.rfind('\n').map_or("", |at| &table[..at]);
    complete
        .split('\n')
        .filter_map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            let (path, source) = (
                c.first().copied().unwrap_or(""),
                c.get(3).copied().unwrap_or(""),
            );
            (usage::read_kind(source).is_some() && agent_records::is_kept(Path::new(path)))
                .then(|| PathBuf::from(path))
        })
        .collect()
}

/// Close one span the transcripts account for with a mark at `end` charged to `label`, and record
/// it as a session ending `ended`. Returns the new running totals, or `None` when the transcripts
/// show no spend in it.
fn close_from_transcript(
    site: &Site,
    label: &str,
    kind: &str,
    ended: &str,
    (start, end): (i64, i64),
    last: &(String, String),
) -> Option<(String, String)> {
    let marks_before = super::marks_text(site);
    let window = usage::window(site, start, end)?;
    let mut cells = window.trim_end_matches('\n').splitn(2, '\t');
    let (spent, hosts) = (
        cells.next().unwrap_or("").to_owned(),
        cells.next().unwrap_or("").to_owned(),
    );
    if spent.is_empty() {
        return None;
    }
    let total = nightshift_domain::usage::add(&last.0, &spent);
    let host_totals = nightshift_domain::usage::merge_hosts(&last.1, &hosts);
    let lock = site.path("lock");
    let held = hold(site);
    if lock.is_some() && held.is_none() {
        return None;
    }
    // Reading takes long: Start may have gone on, or another process recorded this span.
    if started_again(site) || super::marks_text(site) != marks_before {
        return None;
    }
    if let Err(e) = usage::apply_limits(site, start, end) {
        eprintln!("ns: usage-limit pauses were not recorded: {e}");
    }
    usage::mark(
        site,
        label,
        kind,
        Some(end),
        Some(&total),
        Some(&host_totals),
    )
    .ok()?;
    shift_log::note(site, &format!("usage: \"{label}\" had no hook mark in its span; its time and tokens come from the session transcript"));
    session_row(site, label, ended);
    drop(held);
    Some((total, host_totals))
}

/// The site lock, waited for as a command a person asked for; `None` when another writer still holds it.
fn hold(site: &Site) -> Option<PidLock> {
    site.hold(crate::system::lock::LONG_WAIT)
}

/// Whether Start has gone on: the last mark is a resume.
fn started_again(site: &Site) -> bool {
    usage::dir(site)
        .and_then(|d| fs::read_to_string(d.join(nightshift_domain::layout::MARKS_FILE)).ok())
        .and_then(|marks| {
            marks
                .lines()
                .last()
                .map(|l| l.split('\t').nth(3) == Some("resume"))
        })
        .unwrap_or(false)
}

/// Read time and tokens from the host transcripts for every item worked after the last hook mark:
/// a tick a transcript shows closes that item, and an item still open runs to the transcript's
/// last line. A span that already holds a hook mark is left as recorded, and nothing is
/// estimated. Returns whether any span was written.
///
/// # Errors
/// A mark could not be written.
pub fn rebuild_unhooked(site: &Site) -> std::io::Result<bool> {
    rebuild_through(site, None)
}

/// As [`rebuild_unhooked`], with figures taken only up through `until` when it is given. A stop
/// still closes the open item after the shift has ended, capped at that moment.
///
/// # Errors
/// A mark could not be written.
pub fn rebuild_through(site: &Site, until: Option<i64>) -> std::io::Result<bool> {
    let dir = usage::dir(site).ok_or_else(|| std::io::Error::other("no usage folder"))?;
    let marks_file = dir.join(nightshift_domain::layout::MARKS_FILE);
    if !records::receipts_enabled(site)
        || !is_plain_file(&marks_file)
        || fs::metadata(&marks_file)?.len() == 0
        || !dir
            .join(nightshift_domain::layout::SEGMENTS_FILE)
            .holds_file()
    {
        return Ok(false);
    }
    let text = crate::shift::punch_file::text(site);
    if text.is_empty() {
        return Ok(false);
    }
    let marks = fs::read_to_string(&marks_file)?;
    let last = marks.lines().last().unwrap_or("");
    let col = |n: usize| last.split('\t').nth(n).unwrap_or("").to_owned();
    let Ok(mut start) = col(0).parse::<i64>() else {
        return Ok(false);
    };
    let mut totals = (col(2), col(4));
    let paths = readable_rows(site);
    let mut events: Vec<(i64, String)> = punch::items(&text)
        .into_iter()
        .filter_map(|item| {
            paths
                .iter()
                .filter_map(|p| usage::earliest_tick(p, &item.label, start))
                .min()
                .map(|at| (at, item.label))
        })
        .collect();
    // The conversation may have gone on to other work since the shift ended.
    let ended = site
        .path("ended")
        .and_then(|file| crate::record::records::field(&file, "endedAt"))
        .and_then(|at| at.trim().parse().ok())
        .unwrap_or(i64::MAX);
    let cap = until.map_or(ended, |at| ended.min(at));
    events.retain(|(at, _)| *at <= cap);
    if until.is_some() {
        events.extend(ticked_unseen(site, &paths, &events, cap)?);
    }
    events.sort();
    let mut wrote = false;
    for (end, label) in events {
        if end <= start {
            continue;
        }
        if until.is_some_and(|at| crate::shift::gate_usage::went_on_after(site, at)) {
            return Ok(wrote);
        }
        wrote |= tick_span(site, &marks_file, &label, (start, end), &mut totals)?;
        start = end;
    }
    if until.is_some() || ended == i64::MAX {
        wrote |= pause_active(site, &marks_file, &paths, start, cap, &totals)?;
    }
    if wrote {
        if let Err(e) = receipts_index::write_index(site, false) {
            eprintln!("ns: the receipts index was not rewritten: {e}");
        }
        crate::receipt::morning::redraw(site);
    }
    Ok(wrote)
}

/// The items ticked after the last mark whose tick no transcript shows, as when a command ticked
/// them while the stop-work order already held the hooks back: each ends where the transcripts do,
/// at `cap` at the latest. `seen` are those the transcripts show.
///
/// # Errors
/// The marks could not be read.
fn ticked_unseen(
    site: &Site,
    paths: &[PathBuf],
    seen: &[(i64, String)],
    cap: i64,
) -> std::io::Result<Vec<(i64, String)>> {
    let Some(end) = paths.iter().filter_map(|p| usage::last_epoch(p)).max() else {
        return Ok(Vec::new());
    };
    Ok(super::uncharged_labels(site, false)?
        .into_iter()
        .filter(|label| !seen.iter().any(|(_, shown)| shown == label))
        .map(|label| (end.min(cap), label))
        .collect())
}

/// The span of a tick of `label` closed from the transcript unless the marks already hold it;
/// `totals` move to its end either way. Returns whether a span was written.
///
/// # Errors
/// The marks could not be read.
fn tick_span(
    site: &Site,
    marks_file: &Path,
    label: &str,
    (start, end): (i64, i64),
    totals: &mut (String, String),
) -> std::io::Result<bool> {
    let held = hold(site);
    let marks = fs::read_to_string(marks_file)?;
    if nightshift_domain::usage::span_marked(&marks, start, end) {
        *totals = totals_at(&marks, end);
        drop(held);
        return Ok(false);
    }
    drop(held);
    let ended = super::closed_word(site, label);
    let Some(next) = close_from_transcript(site, label, "tick", ended, (start, end), totals) else {
        return Ok(false);
    };
    if usage::active(site).as_deref() == Some(label) {
        set_active(site, None);
    }
    super::record_tick(site, label);
    *totals = next;
    Ok(true)
}

/// The open active item's span from `start` to the transcripts' last entry closed as a pause,
/// unless the marks already hold it. Returns whether a span was written.
///
/// # Errors
/// The marks could not be read.
fn pause_active(
    site: &Site,
    marks_file: &Path,
    paths: &[PathBuf],
    start: i64,
    cap: i64,
    totals: &(String, String),
) -> std::io::Result<bool> {
    let Some(active) = usage::active(site).filter(|a| item_is_open(site, a)) else {
        return Ok(false);
    };
    let end = paths
        .iter()
        .filter_map(|p| usage::last_epoch(p))
        .max()
        .map(|e| e.min(cap));
    let held = hold(site);
    let marks = fs::read_to_string(marks_file)?;
    drop(held);
    let Some(end) =
        end.filter(|e| *e > start && !nightshift_domain::usage::span_marked(&marks, start, *e))
    else {
        return Ok(false);
    };
    if close_from_transcript(site, &active, "pause", "paused", (start, end), totals).is_none() {
        return Ok(false);
    }
    let held = hold(site);
    set_active(site, None);
    drop(held);
    Ok(true)
}
