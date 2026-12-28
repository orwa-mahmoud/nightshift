//! Carrying what a shift leaves open to the project when the shift is filed: each unanswered
//! decision to the project's inbox, each unfinished item to a draft of its own, each open snag to
//! the project's snag log.
//!
//! One transfer is one record: written at its destination under an identity of its own, read back,
//! and only then replaced by a reference where it was. A transfer cut short between the two finds
//! its copy again by that identity, so trying again never makes a second one. A log or a list is
//! changed only while it reads as it did, so what is written to it meanwhile stays in it and is
//! carried by the next pass.

mod open_decisions;
mod open_items;
mod open_snags;

use crate::project::paths::file_name;
use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::collections::BTreeSet;
use std::fmt;
use std::path::{Path, PathBuf};

use nightshift_domain::carry;
use nightshift_domain::carry::{Block, Kind, Move, Snag};
use open_items::titled;
pub use open_items::{asked_in, drafts_made};

use crate::filing::filing_git;
use crate::filing::filing_links::{moving, place};
use crate::filing::shift_folder::tail;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::record::revise::{revise, Attempt, Revised};
use crate::shift::shift_page::REVIEW_DISPOSITIONS;
use crate::system::write;

/// A record, or a part of the shift's folder, that could not be filed: what it is and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unfiled {
    pub what: String,
    pub why: String,
}

impl Unfiled {
    pub fn new(what: impl Into<String>, why: impl Into<String>) -> Self {
        Self {
            what: what.into(),
            why: why.into(),
        }
    }
}

impl fmt::Display for Unfiled {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.what, self.why)
    }
}

/// What one pass carried, and what it could not.
#[derive(Debug, Default)]
pub struct Carried {
    /// One line for each record carried.
    pub lines: Vec<String>,
    pub failed: Vec<Unfiled>,
}

/// A record of a shift that is still open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenRecord {
    pub kind: Kind,
    /// What a choice about it names it by: an item's id, or its label when it has none; a decision's
    /// id. Empty for a snag.
    pub id: String,
    /// As a message names it.
    pub name: String,
    /// As a person reads it.
    pub title: String,
}

impl OpenRecord {
    fn item(block: &Block) -> Self {
        let id = if block.id.is_empty() {
            &block.label
        } else {
            &block.id
        };
        let title = titled(block).to_owned();
        Self {
            kind: Kind::Item,
            id: id.clone(),
            name: title.clone(),
            title,
        }
    }

    fn decision(file: &Path, text: &str) -> Self {
        let name = file_name(file);
        let read = nightshift_domain::plan_records::decision(&place(file), text);
        let (id, title) = read.map_or_else(|| (name.clone(), name.clone()), |d| (d.id, d.title));
        Self {
            kind: Kind::Decision,
            id,
            name,
            title,
        }
    }

    /// A decision typed as a bullet in the parking lot, which has no file yet.
    fn asked(bullet: &str) -> Self {
        let words = nightshift_domain::inbox::key(bullet);
        Self {
            kind: Kind::Decision,
            id: words.clone(),
            name: words.clone(),
            title: words,
        }
    }

    fn snag(title: String) -> Self {
        Self {
            kind: Kind::Snag,
            id: String::new(),
            name: title.clone(),
            title,
        }
    }
}

/// The shift whose open work is carried, and where its folder will be.
pub struct Shift<'a> {
    /// The site with the shift chosen.
    pub site: &'a Site,
    /// What tells this shift from every other: its id.
    pub id: &'a str,
    /// The shift as a person reads it.
    pub name: &'a str,
    /// The shift's folder where it is now: live, or filed already.
    pub live: &'a Path,
    /// The folder it is filed as.
    pub filed: &'a Path,
    /// The day the filing began.
    pub date: &'a str,
}

/// The text of a record the shift may not have: empty when there is none.
fn text_of(path: Option<&Path>) -> Result<String, Unfiled> {
    let Some(path) = path.filter(|p| p.is_named()) else {
        return Ok(String::new());
    };
    if !is_plain_file(path) {
        return Err(Unfiled::new(
            path.display().to_string(),
            "it is not a plain file, so what it leaves open cannot be read",
        ));
    }
    crate::shift::punch_file::read(path).map_err(|e| {
        Unfiled::new(
            path.display().to_string(),
            format!("it cannot be read: {e}"),
        )
    })
}

/// A snag's copy, and why it could not be brought up to date when it could not.
struct Ready {
    snag: Snag,
    failed: Option<String>,
}

impl Shift<'_> {
    fn moving(&self) -> Move {
        moving(self.live, self.filed)
    }

    /// Where a record of the shift will be once its folder is filed.
    fn filed_at(&self, live: &Path) -> PathBuf {
        live.strip_prefix(self.live)
            .map_or_else(|_| live.to_path_buf(), |rel| self.filed.join(rel))
    }

    /// The link from a record in the folder `dir` to `to`.
    fn link(dir: &Path, to: &Path) -> String {
        nightshift_domain::path_text::relative(&place(dir), &place(to)).replace(' ', "%20")
    }

    /// The shift, and the item when one is named, as a link from the folder `dir` to where the
    /// record was: `[night, item 3](…)`.
    fn from(&self, dir: &Path, record: &Path, item: &str, fragment: &str) -> String {
        let mut label = self.name.replace(['[', ']'], "");
        if !item.is_empty() {
            label.push_str(", item ");
            label.push_str(item);
        }
        let mut target = Self::link(dir, &self.filed_at(record));
        if !fragment.is_empty() {
            target.push('#');
            target.push_str(fragment);
        }
        format!("[{label}]({target})")
    }

    /// Where the shift's record `key` is.
    fn path(&self, key: &str) -> Option<PathBuf> {
        tail(self.site, key).map(|rel| self.live.join(rel))
    }

    fn list(&self) -> Option<PathBuf> {
        self.path("punch-list")
    }

    /// The snags carried from a part of the shift's log that is filed already, when this is
    /// another part.
    fn carried_before(&self) -> Result<BTreeSet<String>, Unfiled> {
        let filed = self.snag_log().map(|log| self.filed_at(&log));
        let part = filed.filter(|_| self.live != self.filed);
        Ok(carry::carried_snags(&text_of(part.as_deref())?))
    }

    /// Every record of the shift still to carry, as a message names it.
    ///
    /// # Errors
    /// A record that cannot be read, so what it leaves open is unknown.
    pub fn open_work(&self) -> Result<Vec<String>, Unfiled> {
        Ok(self
            .open_records()?
            .into_iter()
            .map(|r| format!("{} {}", r.kind.word(), r.name))
            .collect())
    }

    /// Every record of the shift still to carry: items first, then decisions, then snags.
    ///
    /// # Errors
    /// A record that cannot be read, so what it leaves open is unknown.
    pub fn open_records(&self) -> Result<Vec<OpenRecord>, Unfiled> {
        let all = carry::blocks(&text_of(self.list().as_deref())?);
        let mut out: Vec<OpenRecord> = (0..all.len())
            .filter(|at| all[*at].is_unfinished(&self.item_identity(&all, *at)))
            .map(|at| OpenRecord::item(&all[at]))
            .collect();
        for file in self.decisions()? {
            out.push(OpenRecord::decision(&file, &text_of(Some(&file))?));
        }
        let lot = text_of(self.path("parking-lot").as_deref())?;
        out.extend(
            asked_in(&lot)
                .iter()
                .map(|bullet| OpenRecord::asked(bullet)),
        );
        let log = text_of(self.snag_log().as_deref())?;
        let gone = self.carried_before()?;
        out.extend(
            carry::open_snags(self.id, &log, REVIEW_DISPOSITIONS, &gone)
                .into_iter()
                .map(|s| OpenRecord::snag(s.title)),
        );
        Ok(out)
    }

    /// Carry every open record. The caller holds the site lock. One that fails is named and stays
    /// where it is; the others are still carried.
    #[must_use]
    pub fn carry(&self) -> Carried {
        let mut out = Carried::default();
        self.carry_items(&mut out);
        self.carry_decisions(&mut out);
        self.carry_snags(&mut out);
        out
    }

    /// Whether Git would see at `to` what it does not see at `from`.
    fn exposed(&self, from: &Path, to: &Path) -> Result<(), String> {
        match filing_git::newly_visible(self.site, &[(from.to_path_buf(), to.to_path_buf())]) {
            Ok(seen) if seen.is_empty() => Ok(()),
            Ok(_) => Err(format!(
                "Git ignores it where it is and would see it in {}; ignore that folder too, or share the original",
                to.parent().unwrap_or(to).display()
            )),
            Err(why) => Err(why),
        }
    }

    /// A path as a message names it.
    fn site_name(&self, path: &Path) -> String {
        path.strip_prefix(self.site.state().root()).map_or_else(
            |_| path.display().to_string(),
            |rel| format!("{}/{}", self.site.records_name(), place(rel)),
        )
    }
}

/// Why a record that another writer never leaves alone is not carried.
const KEEPS_CHANGING: &str =
    "it changed each time it was read; file the shift again once nothing writes to it";

/// The original changed while it was copied: the copy just `made` goes, one from an earlier
/// attempt stays, and the record is read again.
fn take_back<T>(dest: &Path, made: bool) -> Result<Attempt<T>, String> {
    if !made {
        return Ok(Attempt::Again);
    }
    fs::remove_file(dest).map_err(|e| {
        format!(
            "it changed while it was copied, and the copy {} could not be removed: {e}",
            dest.display()
        )
    })?;
    Ok(Attempt::Again)
}

/// Write `now` over the record at `path`, which read `seen`: false when it was edited since. Lines
/// added to it stay, after the new text.
pub(crate) fn put_over(path: &Path, seen: &str, now: &str) -> Result<bool, String> {
    revise(path, seen.as_bytes(), Some(now.as_bytes()))
        .map(|revised| revised == Revised::Done)
        .map_err(|e| format!("{} was not written: {e}", path.display()))
}

/// As [`put_over`], for the list at `path`.
pub(crate) fn put_list_over(path: &Path, seen: &str, now: &str) -> Result<bool, String> {
    crate::shift::punch_file::revise(path, seen, now)
        .map(|revised| revised == Revised::Done)
        .map_err(|e| format!("{} was not written: {e}", path.display()))
}

/// Write `text` to `path` and read it back.
pub(crate) fn put(path: &Path, text: &str) -> Result<(), String> {
    write::replace(path, text).map_err(|e| format!("{} was not written: {e}", path.display()))?;
    if fs::read_to_string(path).ok().as_deref() == Some(text) {
        Ok(())
    } else {
        Err(format!("{} does not read back as written", path.display()))
    }
}

/// Add `entry` to the end of the log at `path`, which another writer may be adding to as well.
fn append(path: &Path, entry: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let have = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let mut add = String::new();
    if have.is_empty() {
        add.push_str("# Snag Log\n\n---\n\n");
    } else {
        if !have.ends_with('\n') {
            add.push('\n');
        }
        let last = have.lines().last().unwrap_or_default();
        if !last.trim().is_empty() && !last.starts_with([' ', '-']) {
            add.push('\n');
        }
    }
    add.push_str(entry);
    crate::system::write::append(path, &add)
}

/// Refuse a destination reached through a link.
pub(crate) fn plain_store(site: &Site, path: &Path) -> Result<(), String> {
    match crate::filing::filing_links::link_on_the_way(site.state().root(), path) {
        Some(link) => Err(format!(
            "{} is a link, and nothing is filed through one; replace it with a folder or file of its own",
            link.display()
        )),
        None => Ok(()),
    }
}
