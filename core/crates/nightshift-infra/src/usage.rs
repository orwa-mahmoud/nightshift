//! The usage records of a shift, under the shift's `usage/` folder: the segment table, the marks,
//! and the item the running span is charged to.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::usage::{self as domain, Reading};
use nightshift_domain::{pauses, usage_read, usage_scan, usage_turns};

use crate::clock::epoch_now;
use crate::site::Site;
use crate::state_dir::is_plain_file;
use crate::{growing_file, write};

const SEGMENTS: &str = nightshift_domain::layout::SEGMENTS_FILE;
const MARKS: &str = nightshift_domain::layout::MARKS_FILE;
const ACTIVE: &str = nightshift_domain::layout::ACTIVE_FILE;
const ITEM_START: &str = "item-start";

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
    if kind == "resume" && !crate::shift_history::is_open(site) {
        crate::events::record(
            site,
            &crate::events::writer("runtime"),
            crate::events::note(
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
    let at = if !epoch.is_empty() && epoch.bytes().all(|b| b.is_ascii_digit()) {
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
    if fs::symlink_metadata(&file).is_ok_and(|m| m.file_type().is_symlink()) {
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

/// One reading of the bytes a Claude Code transcript gained since `offset`, as
/// `usage_read::claude` prints it, up to its last finished line. A transcript that shrank is read
/// from its start, and the carried identity goes with it. `None` when the transcript is not a
/// plain file.
#[must_use]
pub fn read_claude(transcript: &Path, offset: &str, carry: &str) -> Option<String> {
    if !is_plain_file(transcript) {
        return None;
    }
    let size = fs::metadata(transcript).ok()?.len();
    let mut from: u64 = if !offset.is_empty() && offset.bytes().all(|b| b.is_ascii_digit()) {
        offset.parse().unwrap_or(0)
    } else {
        0
    };
    let mut carry = carry;
    if from > size {
        from = 0;
        carry = "";
    }
    let added = growing_file::added(transcript, from).ok()?;
    if added.is_empty() {
        return Some(format!("\t{from}\t\t0\t{carry}"));
    }
    let finished = &added[..added.len() - unfinished(&added)];
    Some(usage_read::claude(
        String::from_utf8_lossy(finished).split_terminator('\n'),
        &(from + finished.len() as u64).to_string(),
        carry,
    ))
}

/// How many bytes at the end of `appended` are a line its writer has not finished: the next read
/// takes it whole.
fn unfinished(appended: &[u8]) -> usize {
    let last = appended.rsplit(|b| *b == b'\n').next().unwrap_or_default();
    if last.ends_with(b"}") {
        0
    } else {
        last.len()
    }
}

/// The cumulative reading of a Codex rollout: its last token-count line, with the model the
/// rollout last named before it.
#[must_use]
pub fn read_codex(rollout: &Path) -> Option<String> {
    if !is_plain_file(rollout) {
        return None;
    }
    growing_file::last_to_first(rollout, |lines| codex_reading(lines)).ok()?
}

const TOKEN_COUNT: &str = "\"token_count\"";
const NAMED_MODEL: &str = "\"model\":\"";

/// The Codex reading of a rollout's lines, the last one first.
fn codex_reading(mut newest_first: impl Iterator<Item = String>) -> Option<String> {
    let count = newest_first.find(|line| line.contains(TOKEN_COUNT))?;
    let named = if count.contains(NAMED_MODEL) {
        count.clone()
    } else {
        newest_first
            .find(|line| line.contains(NAMED_MODEL))
            .unwrap_or_default()
    };
    usage_read::codex(&format!("{named}\n{count}\n"))
}

/// The reading a Cursor stop payload carries.
#[must_use]
pub fn read_cursor(payload: &str) -> Option<String> {
    if payload.is_empty() {
        return None;
    }
    usage_read::cursor(payload)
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

/// The subagent transcripts beside a session transcript, in byte order.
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
    let mut out: Vec<PathBuf> = fs::read_dir(&sub).map_or_default(|e| {
        e.filter_map(Result::ok)
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .map(|e| e.path())
            .filter(|p| {
                p.file_name().is_some_and(|n| {
                    let n = n.to_string_lossy();
                    n.starts_with("agent-")
                        && Path::new(n.as_ref())
                            .extension()
                            .is_some_and(|x| x == "jsonl")
                })
            })
            .collect()
    });
    out.sort();
    out
}

/// Which reader a segment's source uses: `rollout` or `transcript`.
#[must_use]
pub fn read_kind(source: &str) -> Option<&'static str> {
    match source {
        "rollout" => Some("rollout"),
        "transcript" | "transcript-incremental" => Some("transcript"),
        _ => None,
    }
}

/// What `read` makes of the lines of the transcript at `path`, one by one; `None` when it is not a
/// plain file or cannot be read.
fn of_lines<T>(path: &Path, read: impl FnOnce(&mut dyn Iterator<Item = String>) -> T) -> Option<T> {
    if !is_plain_file(path) {
        return None;
    }
    growing_file::first_to_last(path, read).ok()
}

/// The counter on the first `lines` lines of a transcript.
fn prefix_reading(path: &Path, kind: &str, lines: usize) -> Option<String> {
    if lines == 0 {
        return None;
    }
    let reading = match read_kind(kind)? {
        "rollout" => {
            let telling: Vec<String> = of_lines(path, |all| {
                all.take(lines)
                    .filter(|l| l.contains(TOKEN_COUNT) || l.contains(NAMED_MODEL))
                    .collect()
            })?;
            codex_reading(telling.into_iter().rev())?
        }
        _ => of_lines(path, |all| usage_read::claude(all.take(lines), "", ""))?,
    };
    let fields = reading.split('\t').next().unwrap_or("").to_owned();
    (!fields.is_empty()).then_some(fields)
}

/// What a transcript records as spent after `start` and up through `end`: the file is cut at each
/// moment and the earlier reading taken off the later one. `None` when the file cannot be read or
/// the later moment has no counter.
#[must_use]
pub fn transcript_spent(path: &Path, kind: &str, start: i64, end: i64) -> Option<String> {
    read_kind(kind)?;
    let until = |moment| of_lines(path, |lines| usage_scan::cut(lines, moment));
    let later = prefix_reading(path, kind, until(end)?)?;
    let earlier = prefix_reading(path, kind, until(start)?).unwrap_or_default();
    Some(domain::sub(&later, &earlier))
}

/// The latest stamp a transcript carries.
#[must_use]
pub fn last_epoch(path: &Path) -> Option<i64> {
    of_lines(path, |lines| usage_scan::last(lines))?
}

/// The usage-limit pauses a transcript shows, one `failed\tnext` line each.
#[must_use]
pub fn limit_intervals(path: &Path, source: &str) -> String {
    read_kind(source)
        .and_then(|kind| of_lines(path, |lines| usage_scan::intervals(lines, kind)))
        .unwrap_or_default()
}

const PAUSES: &str = nightshift_domain::layout::PAUSES_FILE;
const RESUMES: &str = nightshift_domain::layout::RESUMES_FILE;
/// The marker of a pause nothing has worked since.
pub(crate) const PAUSE_OPEN: &str = "pause-open";
/// Why nobody worked while a session was gone, until another took its place.
pub const SESSION_GONE: &str = "the session ended and the shift was revived";

fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

fn refused(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, format!("{what} is a link"))
}

fn digits(value: &str) -> Option<i64> {
    (!value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()))
        .then(|| value.parse().unwrap_or(i64::MAX))
}

fn append(path: &Path, line: &str) -> io::Result<()> {
    crate::write::append(path, &format!("{line}\n"))
}

/// Whether the last pause recorded still stands: nothing has worked since.
#[must_use]
pub fn pause_stands(site: &Site) -> bool {
    dir(site).is_some_and(|d| d.join(PAUSE_OPEN).is_file())
}

/// Record a gap that was not work, starting at `at` or now. A shift that is itself paused has no
/// gap to add: it is paused until something works on it.
///
/// # Errors
/// The records could not be written, or the open-pause marker is a link.
pub fn pause(site: &Site, reason: &str, at: Option<i64>) -> io::Result<()> {
    if crate::shift_history::is_open(site) {
        return Ok(());
    }
    let reason = if reason.is_empty() { "paused" } else { reason };
    open_pause(site, reason, at.unwrap_or_else(epoch_now))?;
    if reason.contains("usage limit") {
        crate::events::record(
            site,
            &crate::events::writer("runtime"),
            crate::events::note(nightshift_domain::events::Kind::UsageLimit, "", "", reason),
        );
    }
    Ok(())
}

/// Append the pause `line` says, from `at`, and leave it open until the next work.
pub(crate) fn open_pause(site: &Site, line: &str, at: i64) -> io::Result<()> {
    let dir = dir(site).ok_or_else(missing)?;
    fs::create_dir_all(&dir)?;
    append(&dir.join(PAUSES), &format!("{at}\t{line}"))?;
    let open = dir.join(PAUSE_OPEN);
    if is_link(&open) {
        return Err(refused("the open-pause marker"));
    }
    fs::write(open, "")
}

/// Work is under way again at `at` or now. The same moment twice is one resume.
///
/// # Errors
/// There is no usage folder, a record is a link, or a write failed.
pub fn resume(site: &Site, at: Option<i64>) -> io::Result<()> {
    let dir = dir(site).ok_or_else(missing)?;
    if !crate::state_dir::is_plain_folder(&dir) {
        return Err(missing());
    }
    let (file, open) = (dir.join(RESUMES), dir.join(PAUSE_OPEN));
    if is_link(&file) || is_link(&open) {
        return Err(refused("a resume record"));
    }
    let at = at.unwrap_or_else(epoch_now).to_string();
    let seen = fs::read_to_string(&file).is_ok_and(|t| t.lines().any(|l| l == at));
    if !seen {
        append(&file, &at)?;
    }
    match fs::remove_file(open) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Every moment the marks and the resumes name.
pub(crate) fn recorded_moments(site: &Site) -> impl Iterator<Item = i64> {
    let resumes = dir(site).map(|d| d.join(RESUMES)).filter(|f| !is_link(f));
    let text = marks_text(site)
        + "\n"
        + &resumes
            .and_then(|f| fs::read_to_string(f).ok())
            .unwrap_or_default();
    let all: Vec<i64> = text
        .lines()
        .filter_map(|l| digits(l.split('\t').next()?))
        .collect();
    all.into_iter()
}

/// The most recent recorded pause.
#[must_use]
pub fn last_pause(site: &Site) -> Option<i64> {
    let file = dir(site)?.join(PAUSES);
    if !is_plain_file(&file) {
        return None;
    }
    fs::read_to_string(file)
        .ok()?
        .split_terminator('\n')
        .filter_map(|l| digits(l.split('\t').next().unwrap_or("")))
        .max()
        .filter(|m| *m != 0)
}

fn pause_records(site: &Site, how: pauses::Reading) -> Option<pauses::Records> {
    let dir = dir(site)?;
    let file = dir.join(PAUSES);
    if !is_plain_file(&file) {
        return None;
    }
    let read = |name: &str| {
        let path = dir.join(name);
        if is_link(&path) {
            String::new()
        } else {
            fs::read_to_string(path).unwrap_or_default()
        }
    };
    Some(pauses::Records::read(
        &read(MARKS),
        &read(RESUMES),
        &fs::read_to_string(file).ok()?,
        how,
    ))
}

/// When the pause that has not ended began; `None` while work goes on.
#[must_use]
pub fn paused_since(site: &Site) -> Option<i64> {
    pause_records(
        site,
        pauses::Reading {
            partial_last: false,
            unnamed: None,
        },
    )?
    .open_since()
}

/// The not-work inside a span, and the reason of the last pause counted: `seconds\treason`.
#[must_use]
pub fn paused_between(site: &Site, from: i64, to: i64) -> Option<String> {
    pause_records(
        site,
        pauses::Reading {
            partial_last: false,
            unnamed: None,
        },
    )?
    .between(from, to)
}

/// The not-work inside a span, one `reason\tseconds` line per reason.
#[must_use]
pub fn pauses_by_reason(site: &Site, from: i64, to: i64) -> Option<String> {
    if !dir(site)?.join(MARKS).is_file() {
        return None;
    }
    Some(
        pause_records(
            site,
            pauses::Reading {
                partial_last: true,
                unnamed: Some("paused"),
            },
        )?
        .by_reason(from, to),
    )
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

/// Record the usage-limit pause a transcript shows, from the failed turn to the next one. An
/// estimated usage-limit pause already written inside that gap is the same pause and is replaced.
///
/// # Errors
/// The records could not be written.
pub fn note_limit_pause(site: &Site, failed: i64, next: Option<i64>) -> io::Result<()> {
    if next.is_some_and(|n| n <= failed) {
        return Ok(());
    }
    let dir = dir(site).ok_or_else(missing)?;
    fs::create_dir_all(&dir)?;
    let file = dir.join(PAUSES);
    if is_link(&file) {
        return Err(refused("the pauses record"));
    }
    let mut out = String::new();
    let mut kept = false;
    let failed_text = failed.to_string();
    for line in held(&file)?
        .split_terminator('\n')
        .filter(|l| !l.is_empty())
    {
        let mut cells = line.split('\t');
        let (at, reason) = (cells.next().unwrap_or(""), cells.next().unwrap_or(""));
        let inside = next.is_some_and(|n| digits(at).is_some_and(|a| a >= failed && a < n));
        if reason == "usage limit" && at != failed_text && inside {
            continue;
        }
        out.push_str(line);
        out.push('\n');
        kept |= at == failed_text && reason == "usage limit";
    }
    if !kept {
        out.push_str(&failed_text);
        out.push_str("\tusage limit\n");
    }
    write::replace(&file, &out)?;
    match next {
        Some(n) => resume(site, Some(n)),
        None => fs::write(dir.join(PAUSE_OPEN), ""),
    }
}

const TURNS: &str = "turns.tsv";
const CURSOR_TURN: &str = "cursor-turn";

fn ledger(site: &Site) -> Option<(PathBuf, String)> {
    let file = dir(site)?.join(TURNS);
    if !is_plain_file(&file) {
        return None;
    }
    let text = fs::read_to_string(&file).ok()?;
    Some((file, text))
}

/// Record one Cursor turn's reading. A turn read again keeps the items it was first found to
/// cover and takes the newer reading.
///
/// # Errors
/// The turn has no identity or reading, the ledger is a link, or a write failed.
pub fn turn_note(site: &Site, id: &str, fields: &str, covered: &str) -> io::Result<()> {
    if id.is_empty() || fields.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a turn needs an identity and a reading",
        ));
    }
    let dir = dir(site).ok_or_else(missing)?;
    fs::create_dir_all(&dir)?;
    let file = dir.join(TURNS);
    if is_link(&file) {
        return Err(refused("the turn ledger"));
    }
    let now = held(&file)?;
    if usage_turns::has_turn(&now, id) {
        return write::replace(&file, &usage_turns::reread(&now, id, fields));
    }
    let at = usage_turns::count(&marks_text(site));
    append(&file, &format!("{id}\t{at}\t{fields}\t{covered}"))
}

/// The covered list recorded for one turn.
#[must_use]
pub fn turn_covered(site: &Site, id: &str) -> String {
    ledger(site).map_or_default(|(_, text)| usage_turns::covered(&text, id))
}

/// Give the session of `label` that closed at mark `mark` the turns it covered.
///
/// # Errors
/// The ledger could not be rewritten.
pub fn turn_resolve(site: &Site, label: &str, mark: &str) -> io::Result<()> {
    match ledger(site) {
        Some((file, text)) => write::replace(&file, &usage_turns::resolve(&text, label, mark)),
        None => Ok(()),
    }
}

/// The turns covering the session of `label` that closed at mark `mark`.
#[must_use]
pub fn turns_for(site: &Site, label: &str, mark: &str) -> String {
    ledger(site).map_or_default(|(_, text)| usage_turns::turns_for(&text, label, mark))
}

/// The items ticked inside the Cursor turn `id` this reading belongs to, one `label\tmark` per
/// line, remembering where the turn began for a later reading of the same turn.
#[must_use]
pub fn cursor_turn(site: &Site, id: &str) -> String {
    let Some(dir) = dir(site) else {
        return String::new();
    };
    let Ok(marks) = fs::read_to_string(dir.join(MARKS)) else {
        return String::new();
    };
    let file = dir.join(CURSOR_TURN);
    // A link is never written through: it goes, and a link that will not go stops the reading.
    if is_link(&file) && fs::remove_file(&file).is_err() {
        return String::new();
    }
    let previous = fs::read_to_string(&file).unwrap_or_default();
    let (from, record) = usage_turns::turn_start(&previous, id, usage_turns::count(&marks));
    if fs::write(&file, record).is_err() {
        return String::new();
    }
    usage_turns::ticked_since(&marks, from)
}

/// A segment row's columns, as the table writes them.
struct Row {
    path: String,
    host: String,
    model: String,
    source: String,
    cur: String,
}

fn rows(site: &Site) -> Option<Vec<Row>> {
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
fn readable(site: &Site) -> Vec<Row> {
    let mut seen: Vec<String> = Vec::new();
    rows(site)
        .unwrap_or_default()
        .into_iter()
        .filter(|row| read_kind(&row.source).is_some() && is_plain_file(Path::new(&row.path)))
        .filter(|row| {
            let fresh = !seen.contains(&row.path);
            seen.push(row.path.clone());
            fresh
        })
        .collect()
}

fn key(row: &Row) -> String {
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
        if row.cur.is_empty() || !is_plain_file(path) {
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

/// Record every usage-limit pause the transcripts show inside `(start, end]`.
///
/// # Errors
/// A pause could not be recorded.
pub fn apply_limits(site: &Site, start: i64, end: i64) -> io::Result<()> {
    for row in readable(site) {
        for line in limit_intervals(Path::new(&row.path), &row.source).lines() {
            let (failed, next) = line.split_once('\t').unwrap_or((line, ""));
            let Some(failed) = digits(failed) else {
                continue;
            };
            if failed > start && failed <= end {
                note_limit_pause(site, failed, digits(next))?;
            }
        }
    }
    Ok(())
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
        crate::clock::utc_stamp()
    } else {
        id.to_owned()
    };
    let rel = site.layout().relative("usage-shift", &id)?;
    let dest = site.state().root().join(rel);
    if !dest.exists() {
        return Some(dest);
    }
    let rel = site.layout().relative(
        "usage-shift",
        &format!("{id}-{}", crate::clock::epoch_now()),
    )?;
    Some(site.state().root().join(rel))
}

fn live_readings(site: &Site) -> Option<PathBuf> {
    dir(site).filter(|d| crate::state_dir::is_plain_folder(d))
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
    std::fs::rename(&live, &dest)?;
    Ok(Some(dest))
}

/// Whether the readings already charged an item that is still open: the same work going on.
#[must_use]
pub fn carries_open(site: &Site, list: &str) -> bool {
    let open: Vec<String> = nightshift_domain::punch::items(list)
        .into_iter()
        .filter(|i| i.state == nightshift_domain::punch::ItemState::Open)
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
        .filter(|f| crate::state_dir::is_plain_file(f))
        .and_then(|f| std::fs::read_to_string(f).ok())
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

/// The name a run's table of readings keeps the transcript at `path` under: its path, spelled one way,
/// as Windows takes both `/` and `\\` between folders and a host may write either.
#[must_use]
pub fn transcript_id(path: &Path) -> String {
    path.components().collect::<PathBuf>().display().to_string()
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
