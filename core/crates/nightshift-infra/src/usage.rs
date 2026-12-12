//! The usage records of a shift, under the run's `usage/` folder: the segment table, the marks,
//! and the item the running span is charged to.

use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use nightshift_domain::usage::{self as domain, Reading};
use nightshift_domain::{usage_read, usage_scan};

use crate::clock::epoch_now;
use crate::site::Site;
use crate::state_dir::is_plain_file;
use crate::write;

const SEGMENTS: &str = "segments.tsv";
const MARKS: &str = "marks.tsv";
const ACTIVE: &str = "active";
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
    let now = fs::read_to_string(&file).unwrap_or_default();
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
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join(MARKS))?;
    file.write_all(format!("{at}\t{label}\t{total}\t{kind}\t{hosts}\n").as_bytes())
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
/// `usage_read::claude` prints it. A transcript that shrank is read from its start, and the
/// carried identity goes with it. `None` when the transcript is not a plain file.
#[must_use]
pub fn read_claude(transcript: &Path, offset: &str, carry: &str) -> Option<String> {
    if !is_plain_file(transcript) {
        return None;
    }
    let bytes = fs::read(transcript).ok()?;
    let size = bytes.len();
    let mut from: usize = if !offset.is_empty() && offset.bytes().all(|b| b.is_ascii_digit()) {
        offset.parse().unwrap_or(0)
    } else {
        0
    };
    let mut carry = carry;
    if from > size {
        from = 0;
        carry = "";
    }
    if from == size {
        return Some(format!("\t{size}\t\t0\t{carry}"));
    }
    Some(usage_read::claude(
        &String::from_utf8_lossy(&bytes[from..]),
        &size.to_string(),
        carry,
    ))
}

/// The cumulative reading of a Codex rollout: its last token-count line, with the model the
/// rollout last named before it.
#[must_use]
pub fn read_codex(rollout: &Path) -> Option<String> {
    if !is_plain_file(rollout) {
        return None;
    }
    codex_text(&String::from_utf8_lossy(&fs::read(rollout).ok()?))
}

/// The Codex reading of a rollout's text.
fn codex_text(text: &str) -> Option<String> {
    let lines: Vec<&str> = text.split_terminator('\n').collect();
    let at = lines.iter().rposition(|l| l.contains("\"token_count\""))?;
    let named = lines[..=at]
        .iter()
        .rev()
        .find(|l| l.contains("\"model\":\""))
        .copied()
        .unwrap_or("");
    usage_read::codex(&format!("{named}\n{}\n", lines[at]))
}

/// The reading a Cursor stop payload carries.
#[must_use]
pub fn read_cursor(payload: &str) -> Option<String> {
    if payload.is_empty() {
        return None;
    }
    usage_read::cursor(payload)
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
    let mut out: Vec<PathBuf> = fs::read_dir(&sub)
        .map(|e| {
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
        })
        .unwrap_or_default();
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

fn plain_text(path: &Path) -> Option<String> {
    if !is_plain_file(path) {
        return None;
    }
    fs::read(path)
        .ok()
        .map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// The counter on the first `lines` lines of a transcript.
fn prefix_reading(text: &str, kind: &str, lines: usize) -> Option<String> {
    if lines == 0 {
        return None;
    }
    let prefix: String = text.split_inclusive('\n').take(lines).collect();
    let reading = match read_kind(kind)? {
        "rollout" => codex_text(&prefix)?,
        _ => usage_read::claude(&prefix, &prefix.len().to_string(), ""),
    };
    let fields = reading.split('\t').next().unwrap_or("").to_owned();
    (!fields.is_empty()).then_some(fields)
}

/// What a transcript records as spent after `start` and up through `end`: the file is cut at each
/// moment and the earlier reading taken off the later one. `None` when the file cannot be read or
/// the later moment has no counter.
#[must_use]
pub fn transcript_spent(path: &Path, kind: &str, start: i64, end: i64) -> Option<String> {
    let text = plain_text(path)?;
    read_kind(kind)?;
    let end_line = usage_scan::cut(&text, end);
    let later = prefix_reading(&text, kind, end_line)?;
    let earlier = prefix_reading(&text, kind, usage_scan::cut(&text, start)).unwrap_or_default();
    Some(domain::sub(&later, &earlier))
}

/// The latest stamp a transcript carries.
#[must_use]
pub fn last_epoch(path: &Path) -> Option<i64> {
    usage_scan::last(&plain_text(path)?)
}

/// The usage-limit pauses a transcript shows, one `failed\tnext` line each.
#[must_use]
pub fn limit_intervals(path: &Path, source: &str) -> String {
    match (read_kind(source), plain_text(path)) {
        (Some(kind), Some(text)) => usage_scan::intervals(&text, kind),
        _ => String::new(),
    }
}
