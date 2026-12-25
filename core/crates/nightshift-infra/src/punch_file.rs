//! A punch list on disk: its text, its boxes counted the way the gate counts it, and its items closed
//! without being worked.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use nightshift_domain::carry::{self, Block};
use nightshift_domain::item_closing::{self, Closing};
use nightshift_domain::punch::{self, ItemState};

use crate::revise::{attempted, revise, Attempt, Revised};
use crate::site::Site;

/// The boxes in `state` (`' '` open, `'x'` ticked, `'-'` stopped) under the file's `## Items`
/// heading: zero for a file that is not there, `None` for one [`unread`] tells of. A count that
/// failed is never zero.
#[must_use]
pub fn count(path: &Path, state: char) -> Option<usize> {
    match fs::read_to_string(path) {
        Ok(text) => {
            (punch::boxes_without_heading(&text) == 0).then(|| punch::count_boxes(&text, state))
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Some(0),
        Err(_) => None,
    }
}

/// Why a list that is there cannot be read, and how its items are kept while that is put right.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unread {
    pub why: String,
    pub repair: &'static str,
}

/// What keeps the list at `path` from being read; `None` for one that reads or is not there.
#[must_use]
pub fn unread(path: &Path) -> Option<Unread> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound => return None,
        Err(e) => {
            return Some(Unread {
                why: e.to_string(),
                repair: "make the file readable again, and write no new list in its place",
            })
        }
    };
    let good = match std::str::from_utf8(&bytes) {
        Ok(text) => return without_heading(text),
        Err(e) => e.valid_up_to(),
    };
    let line = bytes[..good].split(|byte| *byte == b'\n').count();
    Some(Unread {
        why: format!("line {line} holds bytes that are not UTF-8 text"),
        repair: "mend those bytes in place and leave every other line as it is, and write no new list in its place",
    })
}

/// The damage of a list whose open boxes stand under no `## Items` heading, so none is an item.
fn without_heading(text: &str) -> Option<Unread> {
    let boxes = punch::boxes_without_heading(text);
    (boxes > 0).then(|| Unread {
        why: format!("no `## Items` heading stands above its open boxes ({boxes})"),
        repair: "write the heading `## Items` on a line of its own above the first item",
    })
}

/// The list at `path` for a page or a count to show, damaged characters replaced; empty when it is
/// not there or cannot be opened, which [`unread`] tells apart. Never for a change of the list to
/// start from, or for deciding that nothing is left to do.
#[must_use]
pub fn shown(path: &Path) -> String {
    fs::read(path).map_or_default(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// The site's punch list as text; empty when the site has none or it cannot be read.
#[must_use]
pub fn text(site: &Site) -> String {
    site.path("punch-list")
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default()
}

/// The item of `all` that `want` names by its id, its number or its whole label; `None` when none
/// does.
fn named<'a>(all: &'a [Block], want: &str) -> Result<Option<&'a Block>, String> {
    let mut found = all.iter().filter(|b| punch::names(&b.label, &b.id, want));
    let first = found.next();
    if found.next().is_some() {
        return Err(format!(
            "{want} names more than one item of the list; name the item by its id"
        ));
    }
    Ok(first)
}

/// That `want` names one item of the list `text`.
///
/// # Errors
/// It names none, with the items there are, or more than one.
pub fn names_one(text: &str, want: &str) -> Result<(), String> {
    match named(&carry::blocks(text), want)? {
        Some(_) => Ok(()),
        None => Err(punch::no_item(text, want)),
    }
}

/// Close the item `want` names in the list at `path` without it being worked, as of the day `date`:
/// its label, or `None` when there is nothing to close, because the list has no such item any more or
/// the item is done or closed already.
///
/// # Errors
/// `want` names more than one item, or the list cannot be read or written.
pub fn close_item(
    path: &Path,
    want: &str,
    closing: Closing,
    date: &str,
) -> Result<Option<String>, String> {
    let failed = |e: std::io::Error| format!("{}: {e}", path.display());
    let gave_up = format!("{} changed each time it was read", path.display());
    attempted(gave_up, || {
        let text = fs::read_to_string(path).map_err(failed)?;
        let all = carry::blocks(&text);
        let open =
            named(&all, want)?.filter(|b| b.state != ItemState::Ticked && b.closing().is_none());
        let Some(block) = open else {
            return Ok(Attempt::Done(None));
        };
        let now = carry::with_note(&text, block, &item_closing::note(closing, date));
        match revise(path, text.as_bytes(), Some(now.as_bytes())).map_err(failed)? {
            Revised::Done => Ok(Attempt::Done(Some(block.label.clone()))),
            Revised::Changed => Ok(Attempt::Again),
        }
    })
}
