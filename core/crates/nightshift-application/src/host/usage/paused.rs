//! When a shift's work stood still: pauses, their ends, and the waits for a usage limit.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::io;
use std::path::Path;

use nightshift_domain::pauses;

use super::ticks::readable;
use super::transcripts::limit_intervals;
use super::{append, digits, dir, held, marks_text, missing, refused, MARKS};
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::system::clock::epoch_now;
use crate::system::write;

const PAUSES: &str = nightshift_domain::layout::PAUSES_FILE;
const RESUMES: &str = nightshift_domain::layout::RESUMES_FILE;

/// The marker of a pause nothing has worked since.
pub(crate) const PAUSE_OPEN: &str = "pause-open";

/// Why nobody worked while a session was gone, until another took its place.
pub const SESSION_GONE: &str = "the session ended and the shift was revived";

/// Whether the last pause recorded still stands: nothing has worked since.
#[must_use]
pub fn pause_stands(site: &Site) -> bool {
    dir(site).is_some_and(|d| d.join(PAUSE_OPEN).holds_file())
}

/// Record a gap that was not work, starting at `at` or now. A shift that is itself paused has no
/// gap to add: it is paused until something works on it.
///
/// # Errors
/// The records could not be written, or the open-pause marker is a link.
pub fn pause(site: &Site, reason: &str, at: Option<i64>) -> io::Result<()> {
    if crate::shift::shift_history::is_open(site) {
        return Ok(());
    }
    let reason = if reason.is_empty() { "paused" } else { reason };
    open_pause(site, reason, at.unwrap_or_else(epoch_now))?;
    if reason.contains("usage limit") {
        crate::shift::events::record(
            site,
            &crate::shift::events::writer("runtime"),
            crate::shift::events::note(nightshift_domain::events::Kind::UsageLimit, "", "", reason),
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
    if open.is_link() {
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
    if !crate::project::state_dir::is_plain_folder(&dir) {
        return Err(missing());
    }
    let (file, open) = (dir.join(RESUMES), dir.join(PAUSE_OPEN));
    if file.is_link() || open.is_link() {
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
    let resumes = dir(site).map(|d| d.join(RESUMES)).filter(|f| !f.is_link());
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

/// Every pause with a whole line, those that name no reason too.
const EVERY_WHOLE_LINE: pauses::Reading = pauses::Reading {
    partial_last: false,
    unnamed: None,
};

fn pause_records(site: &Site, how: pauses::Reading) -> Option<pauses::Records> {
    let dir = dir(site)?;
    let file = dir.join(PAUSES);
    if !is_plain_file(&file) {
        return None;
    }
    let read = |name: &str| {
        let path = dir.join(name);
        if path.is_link() {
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
    pause_records(site, EVERY_WHOLE_LINE)?.open_since()
}

/// The not-work inside a span, and the reason of the last pause counted: `seconds\treason`.
#[must_use]
pub fn paused_between(site: &Site, from: i64, to: i64) -> Option<String> {
    pause_records(site, EVERY_WHOLE_LINE)?.between(from, to)
}

/// The not-work inside a span, one `reason\tseconds` line per reason.
#[must_use]
pub fn pauses_by_reason(site: &Site, from: i64, to: i64) -> Option<String> {
    if !dir(site)?.join(MARKS).holds_file() {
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
    if file.is_link() {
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
