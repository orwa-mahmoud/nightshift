//! The usage records of a shift, under the shift's `usage/` folder: the segment table, the marks,
//! and the item the running span is charged to.

mod paused;
mod ticks;
mod transcripts;
mod turns;

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::usage::{self as domain, Reading};

use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::system::clock::epoch_now;
use crate::system::write;
use ticks::{key, readable, rows};

pub use paused::{
    apply_limits, last_pause, note_limit_pause, pause, pause_stands, paused_between, paused_since,
    pauses_by_reason, resume, SESSION_GONE,
};
pub(crate) use paused::{open_pause, recorded_moments, PAUSE_OPEN};
pub use ticks::{earliest_tick, late_tick};
pub use transcripts::{
    last_epoch, limit_intervals, read_claude, read_codex, read_cursor, read_kind, spent_until,
    transcript_id, transcript_spent,
};

/// The model a usage reading names, as a person reads it; empty when the reading names none.
#[must_use]
pub fn model_of_reading(reading: &str) -> String {
    let model =
        nightshift_domain::usage_read::known_model(reading.split('\t').nth(2).unwrap_or(""));
    if model.is_empty() {
        String::new()
    } else {
        nightshift_domain::model_names::shown(model)
    }
}

pub use turns::{cursor_turn, turn_covered, turn_note, turn_resolve, turns_for, turns_give};
pub(crate) use turns::{CURSOR_TURN, TURNS};

const SEGMENTS: &str = nightshift_domain::layout::SEGMENTS_FILE;
const MARKS: &str = nightshift_domain::layout::MARKS_FILE;
const ACTIVE: &str = nightshift_domain::layout::ACTIVE_FILE;
pub(crate) const ITEM_START: &str = "item-start";

fn missing() -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, "the site has no usage folder")
}

/// Where the readings live. Created on demand by the writers.
#[must_use]
pub fn dir(site: &Site) -> Option<PathBuf> {
    site.path("usage")
}

fn table(site: &Site) -> Option<String> {
    fs::read_to_string(dir(site)?.join(SEGMENTS)).ok()
}

/// What a usage record holds, for a change of it to start from; empty before the first one.
///
/// # Errors
/// It is there and cannot be read, so a change would lose the readings it holds.
fn held(file: &Path) -> io::Result<String> {
    write::text_to_change(file)
        .map_err(|e| io::Error::new(e.kind(), format!("{} cannot be read: {e}", file.display())))
}

/// Record one reading against its segment.
///
/// # Errors
/// The reading has no identity or fields, or the table could not be written.
pub fn record(site: &Site, reading: &Reading<'_>) -> io::Result<()> {
    if reading.id.is_empty() || reading.fields.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a reading needs an identity and fields",
        ));
    }
    let dir = dir(site).ok_or_else(missing)?;
    fs::create_dir_all(&dir)?;
    let file = dir.join(SEGMENTS);
    let now = held(&file)?;
    write::replace(&file, &domain::record(&now, reading, epoch_now()))
}

/// Whether the transcript `id` was read before.
#[must_use]
pub fn holds(site: &Site, id: &str) -> bool {
    segment_cell(site, id, 0).is_some()
}

/// Counts the segment `id` from where it had spent `before`; from nothing without it.
///
/// # Errors
/// The table could not be written.
pub fn count_from(site: &Site, id: &str, before: Option<&str>) -> io::Result<()> {
    change(site, |table| domain::count_from(table, id, before))
}

/// The readings on record, for [`leave_out_since`] to compare with.
#[must_use]
pub fn readings(site: &Site) -> String {
    table(site).unwrap_or_default()
}

/// Leaves out what the shift's conversations spent since the readings were `before`.
///
/// # Errors
/// The table could not be written.
pub fn leave_out_since(site: &Site, before: &str) -> io::Result<()> {
    change(site, |table| domain::leave_out_since(table, before))
}

/// Replaces the segment table with what `to` makes of it, when that differs.
fn change(site: &Site, to: impl FnOnce(&str) -> String) -> io::Result<()> {
    let file = dir(site).ok_or_else(missing)?.join(SEGMENTS);
    let now = held(&file)?;
    let next = to(&now);
    if next == now {
        return Ok(());
    }
    write::replace(&file, &next)
}

/// The conversations whose transcripts can be read again, each by its host and its file.
#[must_use]
pub fn conversations(site: &Site) -> Vec<(String, String)> {
    readable(site)
        .into_iter()
        .map(|row| (row.host, row.path))
        .collect()
}

/// When the run began, or last went on.
#[must_use]
pub fn began(site: &Site) -> Option<i64> {
    let marks = marks_text(site);
    let mut newest_first = marks.lines().rev().map(|line| line.split('\t'));
    newest_first.find_map(|mut cells| {
        let at = digits(cells.next()?)?;
        matches!(cells.nth(2)?, "arm" | "resume").then_some(at)
    })
}

/// The running total across every segment.
#[must_use]
pub fn total(site: &Site) -> Option<String> {
    domain::total(&table(site)?)
}

/// How many segments the shift has.
#[must_use]
pub fn segments(site: &Site) -> usize {
    table(site).map_or(0, |t| domain::segments(&t))
}

/// The hosts and models behind the readings.
#[must_use]
pub fn hosts(site: &Site) -> Option<String> {
    table(site).map(|t| domain::hosts(&t))
}

/// The running total per host and model.
#[must_use]
pub fn host_totals(site: &Site) -> Option<String> {
    domain::host_totals(&table(site)?)
}

/// One mark: the clock and the running totals at a moment, charged to `label`. A given total or
/// host totals stand for that moment instead of the running ones.
///
/// # Errors
/// The marks file could not be written.
pub fn mark(
    site: &Site,
    label: &str,
    kind: &str,
    at: Option<i64>,
    total: Option<&str>,
    hosts: Option<&str>,
) -> io::Result<()> {
    let dir = dir(site).ok_or_else(missing)?;
    fs::create_dir_all(&dir)?;
    let total = total
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
        .or_else(|| self::total(site))
        .unwrap_or_default();
    let hosts = hosts
        .filter(|h| !h.is_empty())
        .map(str::to_owned)
        .or_else(|| host_totals(site))
        .unwrap_or_default();
    let at = at.unwrap_or_else(epoch_now);
    append(
        &dir.join(MARKS),
        &format!("{at}\t{label}\t{total}\t{kind}\t{hosts}"),
    )?;
    // A paused shift is resumed by the first tool call, which records it.
    if kind == "resume" && !crate::shift::shift_history::is_open(site) {
        crate::shift::events::record(
            site,
            &crate::shift::events::writer("runtime"),
            crate::shift::events::note(
                nightshift_domain::events::Kind::Started,
                "",
                label,
                "the shift resumed",
            ),
        );
    }
    Ok(())
}

/// How many marks stand.
#[must_use]
pub fn mark_count(site: &Site) -> usize {
    dir(site)
        .and_then(|d| fs::read_to_string(d.join(MARKS)).ok())
        .map_or(0, |t| domain::segments(&t))
}

/// What was spent since the latest mark, and how many seconds ago that mark was.
#[must_use]
pub fn since_last_mark(site: &Site) -> (String, i64) {
    let now = epoch_now();
    let marks = dir(site)
        .and_then(|d| fs::read_to_string(d.join(MARKS)).ok())
        .unwrap_or_default();
    if marks.is_empty() {
        return (String::new(), 0);
    }
    let last = marks
        .strip_suffix('\n')
        .unwrap_or(&marks)
        .rsplit('\n')
        .next()
        .unwrap_or("");
    let mut cells = last.split('\t');
    let epoch = cells.next().unwrap_or("");
    let at = if nightshift_domain::words::is_digits(epoch) {
        epoch.parse().unwrap_or(now)
    } else {
        now
    };
    let then = cells.nth(1).unwrap_or("");
    (
        domain::sub(&total(site).unwrap_or_default(), then),
        now - at,
    )
}

/// The item the running span is charged to, when one is.
#[must_use]
pub fn active(site: &Site) -> Option<String> {
    let file = dir(site)?.join(ACTIVE);
    if !is_plain_file(&file) {
        return None;
    }
    let text = fs::read_to_string(file).ok()?;
    let line = text.split('\n').next().unwrap_or("");
    (!line.is_empty()).then(|| line.to_owned())
}

/// Charge the running span to `label` from here on; `None` clears it.
///
/// # Errors
/// The record could not be written.
pub fn set_active(site: &Site, label: Option<&str>) -> io::Result<()> {
    let dir = dir(site).ok_or_else(missing)?;
    let file = dir.join(ACTIVE);
    if file.is_link() {
        fs::remove_file(&file)?;
    }
    match label.filter(|l| !l.is_empty()) {
        None => match fs::remove_file(&file) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        },
        Some(label) => {
            fs::create_dir_all(&dir)?;
            fs::write(&file, format!("{label}\n"))
        }
    }
}

/// The file whose time says when the current item started: receipt writes newer than it may move
/// the active item.
#[must_use]
pub fn start_ref(site: &Site) -> Option<PathBuf> {
    dir(site).map(|d| d.join(ITEM_START))
}

/// Where the subagent `id` of the session whose transcript is `transcript` writes its own.
#[must_use]
pub fn subagent_file(transcript: &Path, id: &str) -> PathBuf {
    transcript
        .with_extension("")
        .join("subagents")
        .join(format!("agent-{id}.jsonl"))
}

/// Leave the transcript `id` to the run that counts it from here on, as [`domain::hand_over`] does.
/// Nothing when it was left to one before.
///
/// # Errors
/// The table could not be written.
pub fn hand_over(site: &Site, id: &str) -> io::Result<()> {
    let dir = dir(site).ok_or_else(missing)?;
    let file = dir.join(SEGMENTS);
    let now = held(&file)?;
    if domain::handed_over(&now).any(|given| given == id) {
        return Ok(());
    }
    let marks = marks_text(site);
    let counted = marks
        .lines()
        .last()
        .and_then(|l| l.split('\t').nth(2))
        .unwrap_or("");
    fs::create_dir_all(&dir)?;
    write::replace(&file, &domain::hand_over(&now, id, counted))
}

/// The transcripts other runs count.
#[must_use]
pub fn handed_over(site: &Site) -> Vec<PathBuf> {
    domain::handed_over(&table(site).unwrap_or_default())
        .map(PathBuf::from)
        .collect()
}

/// The transcripts the run's readings came from.
#[must_use]
pub fn sources(site: &Site) -> Vec<PathBuf> {
    rows(site)
        .unwrap_or_default()
        .into_iter()
        .map(|r| PathBuf::from(r.path))
        .collect()
}

/// When the run's last mark was made.
#[must_use]
pub fn last_mark_at(site: &Site) -> Option<i64> {
    digits(marks_text(site).lines().last()?.split('\t').next()?)
}

/// The subagent transcripts beside a session transcript, a workflow's among them, in byte order.
#[must_use]
pub fn subagents(transcript: &Path) -> Vec<PathBuf> {
    let (Some(dir), Some(name)) = (transcript.parent(), transcript.file_name()) else {
        return Vec::new();
    };
    let name = name.to_string_lossy();
    let sub = dir
        .join(name.strip_suffix(".jsonl").unwrap_or(&name))
        .join("subagents");
    if fs::symlink_metadata(&sub).map_or(true, |m| !m.is_dir()) {
        return Vec::new();
    }
    let mut out = agent_transcripts(&sub);
    let workflows = fs::read_dir(sub.join("workflows"));
    for run in workflows.into_iter().flatten().filter_map(Result::ok) {
        if run
            .file_type()
            .is_ok_and(nightshift_domain::ports::files::Kind::is_dir)
        {
            out.extend(agent_transcripts(&run.path()));
        }
    }
    out.sort();
    out
}

/// The transcripts of agents that `dir` holds.
fn agent_transcripts(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir).map_or_default(|e| {
        e.filter_map(Result::ok)
            .filter(|e| {
                e.file_type()
                    .is_ok_and(nightshift_domain::ports::files::Kind::is_file)
            })
            .map(|e| e.path())
            .filter(|p| {
                p.extension().is_some_and(|x| x == "jsonl")
                    && p.file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with("agent-"))
            })
            .collect()
    })
}

fn refused(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, format!("{what} is a link"))
}

fn digits(value: &str) -> Option<i64> {
    nightshift_domain::words::is_digits(value).then(|| value.parse().unwrap_or(i64::MAX))
}

fn append(path: &Path, line: &str) -> io::Result<()> {
    crate::system::write::append(path, &format!("{line}\n"))
}

fn marks_text(site: &Site) -> String {
    dir(site)
        .and_then(|d| fs::read_to_string(d.join(MARKS)).ok())
        .unwrap_or_default()
}

/// The shift's accounting generation: the arm mark's sixth cell, else `fallback`, else the arm
/// mark's epoch.
#[must_use]
pub fn generation(site: &Site, fallback: Option<&str>) -> String {
    let marks = marks_text(site);
    let first = marks.split('\n').next().unwrap_or("");
    let cell = |n: usize| first.split('\t').nth(n).unwrap_or("").to_owned();
    let own = if first.contains('\t') {
        cell(5)
    } else {
        String::new()
    };
    if !own.is_empty() {
        return own;
    }
    match fallback {
        Some(f) => f.to_owned(),
        None if first.contains('\t') => cell(0),
        None => first.to_owned(),
    }
}

/// The span between the last two marks: `fields\tseconds\tlabel`.
#[must_use]
pub fn last_item(site: &Site) -> Option<String> {
    let marks = marks_text(site);
    let lines: Vec<&str> = marks.split_terminator('\n').collect();
    let two = &lines[lines.len().checked_sub(2)?..];
    if two.iter().any(|l| l.is_empty()) {
        return None;
    }
    let cell = |line: &str, n: usize| line.split('\t').nth(n).unwrap_or("").to_owned();
    let seconds =
        cell(two[1], 0).parse::<i64>().unwrap_or(0) - cell(two[0], 0).parse::<i64>().unwrap_or(0);
    Some(format!(
        "{}\t{seconds}\t{}",
        domain::sub(&cell(two[1], 2), &cell(two[0], 2)),
        cell(two[1], 1)
    ))
}

/// Tokens spent in `(start, end]` across every transcript, and the host totals of that spend
/// alone: `fields\thosts`. `None` when no transcript has a counter at the end.
#[must_use]
pub fn window(site: &Site, start: i64, end: i64) -> Option<String> {
    let (mut spent, mut hosts, mut any) = (String::new(), String::new(), false);
    for row in readable(site) {
        let Some(part) = transcript_spent(Path::new(&row.path), &row.source, start, end) else {
            continue;
        };
        any = true;
        spent = domain::add(&spent, &part);
        hosts = domain::hosts_add(&hosts, &key(&row), &part);
    }
    any.then(|| format!("{spent}\t{hosts}\n"))
}

/// Where an ended shift's readings go: `usage-<id>`, or with the clock when that is taken.
fn handover_dest(site: &Site, id: &str) -> Option<PathBuf> {
    let id = if id.is_empty() || id.contains('/') || id.starts_with('.') {
        crate::system::clock::utc_stamp()
    } else {
        id.to_owned()
    };
    let rel = site.layout().relative("usage-shift", &id)?;
    let dest = site.state().root().join(rel);
    if !dest.is_there() {
        return Some(dest);
    }
    let rel = site.layout().relative(
        "usage-shift",
        &format!("{id}-{}", crate::system::clock::epoch_now()),
    )?;
    Some(site.state().root().join(rel))
}

/// The usage folder of the shift of `site`, when it holds readings: the size Start keeps of the
/// conversation, alone there, is none.
fn live_readings(site: &Site) -> Option<PathBuf> {
    dir(site).filter(|d| {
        crate::project::state_dir::is_plain_folder(d)
            && !crate::host::conversation_size::is_alone_in(d)
    })
}

/// Move the live readings aside as the ended shift `id`'s. `None` when there are none.
///
/// # Errors
/// The folder could not be moved.
pub fn retire(site: &Site, id: &str) -> io::Result<Option<PathBuf>> {
    let Some(live) = live_readings(site) else {
        return Ok(None);
    };
    let dest = handover_dest(site, id)
        .ok_or_else(|| io::Error::other("no usage-shift path in this layout"))?;
    crate::system::fs::rename(&live, &dest)?;
    Ok(Some(dest))
}

/// Whether the readings already charged an item that is still open: the same work going on.
#[must_use]
pub fn carries_open(site: &Site, list: &str) -> bool {
    let open: Vec<String> = nightshift_domain::punch::items(list)
        .into_iter()
        .enumerate()
        .filter(|(nth, i)| nightshift_domain::punch::item_is_open_work(list, *nth, i))
        .map(|(_, i)| i)
        .map(|i| i.label)
        .collect();
    if open.is_empty() {
        return false;
    }
    if active(site).is_some_and(|a| open.contains(&a)) {
        return true;
    }
    dir(site)
        .map(|d| d.join(nightshift_domain::layout::MARKS_FILE))
        .filter(|f| crate::project::state_dir::is_plain_file(f))
        .and_then(|f| crate::system::fs::read_to_string(f).ok())
        .is_some_and(|t| {
            t.lines().any(|l| {
                l.split('\t')
                    .nth(1)
                    .is_some_and(|label| open.iter().any(|o| o == label))
            })
        })
}

fn segment_cell(site: &Site, id: &str, column: usize) -> Option<String> {
    table(site)?
        .lines()
        .find(|l| l.split('\t').next() == Some(id))
        .map(|l| l.split('\t').nth(column).unwrap_or("").to_owned())
}

/// The byte offset the transcript `id` was last read to; `0` for one never read.
#[must_use]
pub fn offset(site: &Site, id: &str) -> String {
    segment_cell(site, id, 4).unwrap_or_else(|| "0".to_owned())
}

/// The last response identity counted for the transcript `id`, handed back to the reader so a
/// response whose lines straddle two reads is counted once; empty for one never read.
#[must_use]
pub fn carry(site: &Site, id: &str) -> String {
    segment_cell(site, id, 7).unwrap_or_default()
}
