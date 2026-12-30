//! The turns a host reports on its own, kept until the item they belong to is known.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::io;
use std::path::PathBuf;

use nightshift_domain::usage_turns;

use super::{append, dir, held, marks_text, missing, refused, MARKS};
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::system::write;

pub(crate) const TURNS: &str = "turns.tsv";
pub(crate) const CURSOR_TURN: &str = "cursor-turn";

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
    if file.is_link() {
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

/// Make the session of `from` that closed at mark `mark` one of `to`.
///
/// # Errors
/// The ledger could not be rewritten.
pub fn turns_give(site: &Site, mark: usize, from: &str, to: &str) -> io::Result<()> {
    match ledger(site) {
        Some((file, text)) => write::replace(
            &file,
            &nightshift_domain::stretch::turns_given(&text, mark, from, to),
        ),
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
    if file.is_link() && fs::remove_file(&file).is_err() {
        return String::new();
    }
    let previous = fs::read_to_string(&file).unwrap_or_default();
    let (from, record) = usage_turns::turn_start(&previous, id, usage_turns::count(&marks));
    if fs::write(&file, record).is_err() {
        return String::new();
    }
    usage_turns::ticked_since(&marks, from)
}
