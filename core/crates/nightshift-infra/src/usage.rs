//! The usage records of a shift, under the run's `usage/` folder: the segment table, the marks,
//! and the item the running span is charged to.

use std::fs;
use std::io::{self, Write as _};
use std::path::PathBuf;

use nightshift_domain::usage::{self as domain, Reading};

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
