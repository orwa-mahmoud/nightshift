//! The record of a shift's contract and gates as they change: the texts the shift begins with, then each
//! change with who made it. It is written with the punch list's own notes, under the same lock, and is
//! filed with the shift. A shift that began before there was such a record has none. Each change of an
//! item stands in it too.

use std::io;
use std::path::Path;

use nightshift_domain::calendar::{utc_epoch, utc_text};
use nightshift_domain::contract_history::{last, line, read, History, Kept, Part};
use nightshift_domain::item_history;
use nightshift_domain::list_files::split;
use nightshift_domain::list_note::HAND;
use nightshift_domain::own_parts::GATES_FILE;

use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::system::fs::OnDisk as _;
use crate::system::{clock, fs, write};

/// The layout key of the record.
pub const RECORD: &str = "contract-history";

/// The two parts as the list `text` has them.
fn texts(text: &str) -> [(Part, String); 2] {
    let files = split(text);
    let gates = files.own.unwrap_or_default().gates;
    [
        (Part::Contract, files.contract.trim().to_owned()),
        (Part::Gates, gates.trim().to_owned()),
    ]
}

fn kept(site: &Site) -> Option<Vec<Kept>> {
    let file = site.path(RECORD).filter(|p| is_plain_file(p))?;
    match fs::read_to_string(&file) {
        Ok(text) => Some(read(&text)),
        Err(e) => {
            eprintln!("ns: {} was not read: {e}", file.display());
            None
        }
    }
}

/// The parts of the list `text` that differ from the last ones `kept`.
fn moved(kept: &[Kept], text: &str) -> Vec<(Part, String)> {
    texts(text)
        .into_iter()
        .filter(|(part, now)| last(kept, *part).is_none_or(|was| was.text != *now))
        .collect()
}

fn add(site: &Site, all: &[Kept]) -> io::Result<()> {
    let Some(file) = site.path(RECORD).filter(|_| !all.is_empty()) else {
        return Ok(());
    };
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    write::append(&file, &all.iter().map(line).collect::<String>())
}

/// Begin the record with the list `text`, as the shift starts.
///
/// # Errors
/// The record cannot be written.
pub(super) fn begin(site: &Site, text: &str) -> io::Result<()> {
    if site.path(RECORD).is_none_or(|file| file.is_named()) {
        return Ok(());
    }
    add(site, &as_they_are(texts(text)))
}

fn as_they_are(texts: impl IntoIterator<Item = (Part, String)>) -> Vec<Kept> {
    texts
        .into_iter()
        .map(|(part, text)| Kept {
            part,
            text,
            change: None,
        })
        .collect()
}

/// Whether the record, where there is one, holds the parts as the list `text` has them.
pub(super) fn is_noted(site: &Site, text: &str) -> bool {
    kept(site).is_none_or(|kept| moved(&kept, text).is_empty())
}

/// Keep what changed in the list `text` as changed by `who`; the parts that did, or `None` for a
/// shift without the record.
///
/// # Errors
/// The record cannot be written.
pub(super) fn note(site: &Site, text: &str, who: &str) -> io::Result<Option<Vec<Part>>> {
    let Some(kept) = kept(site) else {
        return Ok(None);
    };
    let moved = moved(&kept, text);
    let parts = moved.iter().map(|(part, _)| *part).collect();
    let all: Vec<Kept> = moved
        .into_iter()
        .map(|(part, text)| Kept {
            change: Some((who.to_owned(), utc_text(made_at(site, &kept, part, who)))),
            part,
            text,
        })
        .collect();
    add(site, &all)?;
    Ok(Some(parts))
}

/// Keep how the items moved from the view `before` to the view `now`, as changed by `who`; `None` when
/// Nightshift itself wrote them another way. A shift without the record keeps none.
///
/// # Errors
/// The record cannot be written.
pub(super) fn note_items(
    site: &Site,
    before: &[String],
    now: &[String],
    who: Option<&str>,
) -> io::Result<()> {
    let Some(file) = site.path(RECORD).filter(|p| is_plain_file(p)) else {
        return Ok(());
    };
    let made = who.map(|who| (who.to_owned(), utc_text(clock::epoch_now())));
    let steps = item_history::steps(before, now, made.as_ref());
    if steps.is_empty() {
        return Ok(());
    }
    let lines: String = steps.iter().map(item_history::line).collect();
    write::append(&file, &lines)
}

/// Keep the parts of the list `text` as they are now, with no change noted: Nightshift itself wrote
/// them another way.
///
/// # Errors
/// The record cannot be written.
pub(super) fn settle(site: &Site, text: &str) -> io::Result<()> {
    kept(site).map_or(Ok(()), |kept| add(site, &as_they_are(moved(&kept, text))))
}

/// When the change was made: now, or for one made by hand and seen later, when its file was written.
fn made_at(site: &Site, kept: &[Kept], part: Part, who: &str) -> i64 {
    let now = clock::epoch_now();
    if who != HAND {
        return now;
    }
    let before = last(kept, part)
        .and_then(|k| utc_epoch(&k.change.as_ref()?.1))
        .unwrap_or(0);
    site.path("punch-list")
        .and_then(|list| {
            let gates = list.with_file_name(GATES_FILE);
            let is_apart = part == Part::Gates && gates.holds_file();
            fs::written_at(if is_apart { gates } else { list })
        })
        .map_or(now, |written| written.clamp(before.min(now), now))
}

/// What the record at `file` tells of the contract and the gates; `None` when there is no record.
///
/// # Errors
/// The record cannot be read.
pub fn of(file: &Path) -> io::Result<Option<History>> {
    if !is_plain_file(file) {
        return Ok(None);
    }
    Ok(Some(History::of(&read(&fs::read_to_string(file)?))))
}
