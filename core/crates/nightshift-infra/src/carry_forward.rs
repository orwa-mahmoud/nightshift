//! Carrying what a shift leaves open to the project when the shift is filed: each unanswered
//! decision to the project's inbox, each unfinished item to a draft of its own, each open snag to
//! the project's snag log.
//!
//! One transfer is one record: written at its destination under an identity of its own, read back,
//! and only then replaced by a reference where it was. A transfer cut short between the two finds
//! its copy again by that identity, so trying again never makes a second one. A log or a list is
//! changed only while it reads as it did, so what is written to it meanwhile stays in it and is
//! carried by the next pass.

use std::collections::BTreeSet;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::carry::{self, Block, Copied, Kind, Move, Snag, SnagPlan};
use nightshift_domain::draft::{Draft, State};
use nightshift_domain::fence::Fences;
use nightshift_domain::punch::{item_number, ItemState};
use nightshift_domain::{item_order, record};

use crate::filing_links::{moving, place};
use crate::revise::{attempted, revise, Attempt, Revised};
use crate::shift_folder::tail;
use crate::shift_page::REVIEW_DISPOSITIONS;
use crate::site::Site;
use crate::state_dir::{is_plain_file, is_plain_folder};
use crate::{decisions, drafts, filing_git, named_files, receipts, write};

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

/// A decision of the shift that waits for an answer.
fn open_decision(text: &str) -> bool {
    if carry::is_reference(text) || nightshift_domain::decision::is_notice(text) {
        return false;
    }
    nightshift_domain::decision::standing(text).is_open()
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_default(|n| n.to_string_lossy().into_owned())
}

/// The text of a record the shift may not have: empty when there is none.
fn text_of(path: Option<&Path>) -> Result<String, Unfiled> {
    let Some(path) = path.filter(|p| fs::symlink_metadata(p).is_ok()) else {
        return Ok(String::new());
    };
    if !is_plain_file(path) {
        return Err(Unfiled::new(
            path.display().to_string(),
            "it is not a plain file, so what it leaves open cannot be read",
        ));
    }
    fs::read_to_string(path).map_err(|e| {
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

/// What the item at `at` of the shift `shift` is told apart by: its id, else its words, and its
/// place among the items that share them. A carried item stays in the list, so no other one changes
/// its place.
fn item_identity(shift: &str, all: &[Block], at: usize) -> String {
    let named = |b: &Block| {
        if b.id.is_empty() {
            format!("{}\n", b.label)
        } else {
            b.id.clone()
        }
    };
    let what = named(&all[at]);
    let nth = all[..at].iter().filter(|b| named(b) == what).count() + 1;
    carry::identity(shift, Kind::Item, &format!("{what}\n{nth}"))
}

/// The open drafts an interrupted filing of the shift `shift` already made of the open items of its
/// list `text`, each with the item's id.
#[must_use]
pub fn drafts_made(site: &Site, shift: &str, text: &str) -> Vec<(drafts::Kept, String)> {
    let all = carry::blocks(text);
    let mut open = drafts::all(site);
    open.retain(|k| k.draft.state == State::Open && !k.draft.source.is_empty());
    if open.is_empty() {
        return Vec::new();
    }
    (0..all.len())
        .filter(|at| all[*at].state == ItemState::Open)
        .filter_map(|at| {
            let id = item_identity(shift, &all, at);
            let kept = open.iter().find(|k| carry::names(&k.draft.source, &id))?;
            Some((kept.clone(), all[at].id.clone()))
        })
        .collect()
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
        nightshift_domain::migrate::relative(&place(dir), &place(to)).replace(' ', "%20")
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

    fn snag_log(&self) -> Option<PathBuf> {
        self.path("snag-log")
    }

    /// The snags carried from a part of the shift's log that is filed already, when this is
    /// another part.
    fn carried_before(&self) -> Result<BTreeSet<String>, Unfiled> {
        let filed = self.snag_log().map(|log| self.filed_at(&log));
        let part = filed.filter(|_| self.live != self.filed);
        Ok(carry::carried_snags(&text_of(part.as_deref())?))
    }

    /// The decision files still open, in name order.
    fn decisions(&self) -> Result<Vec<PathBuf>, Unfiled> {
        let Some(dir) = self.path("parked") else {
            return Ok(Vec::new());
        };
        if fs::symlink_metadata(&dir).is_ok() && !is_plain_folder(&dir) {
            return Err(Unfiled::new(
                dir.display().to_string(),
                "it is not a plain folder, so the decisions in it cannot be read",
            ));
        }
        let mut out = Vec::new();
        for file in named_files::files(&dir) {
            if !file_name(&file).starts_with('.') && open_decision(&text_of(Some(&file))?) {
                out.push(file);
            }
        }
        Ok(out)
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

    fn carry_decisions(&self, out: &mut Carried) {
        let found = match self.decisions() {
            Ok(found) => found,
            Err(e) => return out.failed.push(e),
        };
        let Some(to) = self.site.path("project-decisions") else {
            for f in found {
                out.failed.push(Unfiled::new(
                    format!("decision {}", file_name(&f)),
                    "this layout keeps no project decisions",
                ));
            }
            return;
        };
        for file in found {
            let name = file_name(&file);
            match attempted(KEEPS_CHANGING.into(), || self.decision(&file, &name, &to)) {
                Ok(Some(at)) => out.lines.push(format!(
                    "carried the open decision {name} to {}",
                    self.site_name(&at)
                )),
                Ok(None) => {}
                Err(why) => out
                    .failed
                    .push(Unfiled::new(format!("decision {name}"), why)),
            }
        }
    }

    /// A path as a message names it.
    fn site_name(&self, path: &Path) -> String {
        path.strip_prefix(self.site.state().root()).map_or_else(
            |_| path.display().to_string(),
            |rel| format!("{}/{}", self.site.records_name(), place(rel)),
        )
    }

    /// One decision carried into the folder `to`: where it is now, or nothing when it was answered
    /// meanwhile and so stays with the shift.
    fn decision(
        &self,
        file: &Path,
        name: &str,
        to: &Path,
    ) -> Result<Attempt<Option<PathBuf>>, String> {
        let text = fs::read_to_string(file).map_err(|e| format!("it cannot be read: {e}"))?;
        let id = carry::identity(self.id, Kind::Decision, name);
        let source = carry::source_field(&id, &text);
        plain_store(self.site, to)?;
        fs::create_dir_all(to).map_err(|e| format!("{} cannot be made: {e}", to.display()))?;
        let known = named_files::files(to).into_iter().find_map(|f| {
            let there = record::get(&fs::read_to_string(&f).ok()?, carry::SOURCE);
            carry::names(&there, &id).then_some((f, there))
        });
        let (dest, made) = match known {
            Some((dest, there)) => {
                same_original(&there, &source, &dest)?;
                (dest, false)
            }
            None if !open_decision(&text) => return Ok(Attempt::Done(None)),
            None => (self.new_decision(file, name, to, (&text, &source))?, true),
        };
        let dir = file.parent().unwrap_or(file);
        let title = nightshift_domain::decision::shown_title(&text);
        let title = if title.is_empty() { name } else { &title };
        let line = carry::reference(
            title,
            &Self::link(&self.filed_at(dir), &dest),
            "open",
            self.date,
        );
        if !put_over(file, &text, &format!("{line}\n"))? {
            return take_back(&dest, made);
        }
        Ok(Attempt::Done(Some(dest)))
    }

    /// The decision `name` written as a new file in `to`, its links and its shift with it.
    fn new_decision(
        &self,
        file: &Path,
        name: &str,
        to: &Path,
        (text, source): (&str, &str),
    ) -> Result<PathBuf, String> {
        let dir = file.parent().unwrap_or(file);
        let mut dest = to.join(name);
        if fs::symlink_metadata(&dest).is_ok() {
            // Another decision has that name: this one gets a name of its own.
            dest = named_files::new_file(self.site, to, &nightshift_domain::decision::title(text))?;
        }
        self.exposed(file, &dest)?;
        let item = record::get(text, "item");
        let from = self.from(to, file, item_number_in(&item), "");
        let moved = self.moving().relink(text, &place(dir), &place(to));
        let text = record::set(&moved, nightshift_domain::draft::FROM, &from)
            .and_then(|t| record::set(&t, carry::SOURCE, source))
            .unwrap_or_else(|| {
                record::write(
                    &[
                        (nightshift_domain::draft::FROM, &from),
                        (carry::SOURCE, source),
                    ],
                    &moved,
                )
            });
        put(&dest, &text)?;
        Ok(dest)
    }

    fn carry_items(&self, out: &mut Carried) {
        let Some(list) = self.list() else { return };
        let text = match text_of(Some(&list)) {
            Ok(text) => text,
            Err(e) => return out.failed.push(e),
        };
        let all = carry::blocks(&text);
        for at in dependencies_first(&all) {
            let block = &all[at];
            let id = self.item_identity(&all, at);
            if !block.is_unfinished(&id) {
                continue;
            }
            match attempted(KEEPS_CHANGING.into(), || self.item(&list, &id)) {
                Ok(None) => {}
                Ok(Some(kept)) => out.lines.push(format!(
                    "carried item {} to {}",
                    titled(block),
                    self.site_name(&kept)
                )),
                Err(why) => out
                    .failed
                    .push(Unfiled::new(format!("item {}", titled(block)), why)),
            }
        }
    }

    fn item_identity(&self, all: &[Block], at: usize) -> String {
        item_identity(self.id, all, at)
    }

    /// One unfinished item carried to a draft: the draft's file, or nothing when the item was ticked
    /// meanwhile.
    fn item(&self, list: &Path, id: &str) -> Result<Attempt<Option<PathBuf>>, String> {
        let text = fs::read_to_string(list).map_err(|e| format!("the list cannot be read: {e}"))?;
        let all = carry::blocks(&text);
        let at = (0..all.len())
            .find(|at| self.item_identity(&all, *at) == id)
            .ok_or("it is no longer in the list; file the shift again")?;
        let block = &all[at];
        let source = carry::source_field(id, &block.text);
        let dir = drafts::folder(self.site).ok_or("this layout keeps no drafts")?;
        plain_store(self.site, &dir)?;
        let known = drafts::all(self.site)
            .into_iter()
            .find(|k| carry::names(&k.draft.source, id));
        let (dest, made) = match known {
            Some(kept) => {
                same_original(&kept.draft.source, &source, &kept.file)?;
                (kept.file, false)
            }
            None if !block.is_unfinished(id) => return Ok(Attempt::Done(None)),
            None => (self.new_draft(list, &dir, (&all, at), &source)?, true),
        };
        let line = carry::reference(
            &title_at(&dest),
            &format!(
                "{}#{}",
                Self::link(&self.filed_at(list.parent().unwrap_or(list)), &dest),
                carry::anchor(id)
            ),
            block.status(),
            self.date,
        );
        if !put_over(list, &text, &carry::with_note(&text, block, &line))? {
            return take_back(&dest, made);
        }
        Ok(Attempt::Done(Some(dest)))
    }

    /// The item `block` of the list written as a new draft, with where it stood.
    fn new_draft(
        &self,
        list: &Path,
        dir: &Path,
        (all, at): (&[Block], usize),
        source: &str,
    ) -> Result<PathBuf, String> {
        let block = &all[at];
        let (head, body) = block.text.split_once('\n').unwrap_or((&block.text, ""));
        let lines: Vec<&str> = body.split('\n').collect();
        let fences = Fences::of(&lines);
        let words = lines
            .iter()
            .enumerate()
            .map(|(at, l)| {
                if fences.covers(at) {
                    (*l).to_owned()
                } else {
                    item_order::of_shift(l, self.name)
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        let entry = format!("- [ ]{}\n{words}", head.get(5..).unwrap_or_default());
        let mut draft = Draft::of_entry(&entry).ok_or("it has no title to name a draft by")?;
        let here = list.parent().unwrap_or(list);
        draft.title = self
            .moving()
            .relink(&draft.title, &place(here), &place(dir));
        draft.body = self.moving().relink(&draft.body, &place(here), &place(dir));
        draft.from = self.from(dir, list, item_number(&block.label), &block.id);
        source.clone_into(&mut draft.source);
        let filed = self.filed_before(all);
        let known: Vec<Block> = all.iter().chain(&filed).cloned().collect();
        let (waits, after) = self.waits(&known, at, dir);
        draft.after = after;
        let mut stood = vec![format!(
            "- Carried forward from {}, {} when filed on {}.",
            draft.from,
            block.status(),
            self.date
        )];
        stood.extend(self.progress(block, dir));
        if !waits.is_empty() {
            stood.push(format!("- Waited for: {}.", waits.join("; ")));
        }
        if !draft.body.is_empty() {
            draft.body.push_str("\n\n");
        }
        draft.body.push_str(&stood.join("\n"));
        self.exposed(list, &dir.join("draft.md"))?;
        let kept = drafts::add(self.site, &draft)?;
        let back = fs::read_to_string(&kept.file)
            .map_err(|e| format!("{} cannot be read back: {e}", kept.file.display()))?;
        if back != kept.draft.text() {
            return Err(format!(
                "{} does not read back as written",
                kept.file.display()
            ));
        }
        Ok(kept.file)
    }

    /// The line that links the item's receipt and the files beside it, when it has any.
    fn progress(&self, block: &Block, dir: &Path) -> Option<String> {
        let id = (!block.id.is_empty()).then_some(block.id.as_str());
        let base = receipts::base(self.site, &block.label, id);
        let folder = self.path("receipts")?;
        let (receipt, files) = (folder.join(format!("{base}.md")), folder.join(&base));
        let mut links = Vec::new();
        if is_plain_file(&receipt) {
            links.push(format!(
                "[receipt]({})",
                Self::link(dir, &self.filed_at(&receipt))
            ));
        }
        if is_plain_folder(&files) {
            links.push(format!(
                "[evidence]({}/)",
                Self::link(dir, &self.filed_at(&files))
            ));
        }
        (!links.is_empty()).then(|| format!("- Progress so far: {}.", links.join(", ")))
    }

    /// The items an earlier archive of the shift filed already, which its live list has no more.
    fn filed_before(&self, live: &[Block]) -> Vec<Block> {
        let list = self.list().map(|l| self.filed_at(&l));
        let text = list
            .filter(|l| is_plain_file(l))
            .and_then(|l| fs::read_to_string(l).ok())
            .unwrap_or_default();
        let mut filed = carry::blocks(&text);
        filed.retain(|b| !live.iter().any(|l| l.id == b.id && l.label == b.label));
        filed
    }

    /// The items the one at `at` comes after, each with how it stood, and the drafts of those carried.
    fn waits(&self, all: &[Block], at: usize, dir: &Path) -> (Vec<String>, Vec<String>) {
        let drafts = drafts::all(self.site);
        let (mut waits, mut after) = (Vec::new(), Vec::new());
        for place in comes_after(&all[at], all) {
            let on = &all[place];
            let id = self.item_identity(all, place);
            let carried = drafts.iter().find(|k| carry::names(&k.draft.source, &id));
            if let Some(kept) = carried.filter(|_| on.state != ItemState::Ticked) {
                after.push(kept.draft.id.clone());
                waits.push(format!(
                    "{} (carried forward as [{}]({}))",
                    titled(on),
                    kept.draft.title.replace(['[', ']'], ""),
                    Self::link(dir, &kept.file)
                ));
            } else {
                waits.push(format!("{} ({} when filed)", titled(on), on.status()));
            }
        }
        (waits, after)
    }

    fn carry_snags(&self, out: &mut Carried) {
        let Some(log) = self.snag_log() else { return };
        let gave_up = Unfiled::new(log.display().to_string(), KEEPS_CHANGING);
        match attempted(gave_up, || self.snags(&log)) {
            Ok(carried) => {
                out.lines.extend(carried.lines);
                out.failed.extend(carried.failed);
            }
            Err(e) => out.failed.push(e),
        }
    }

    /// Every open snag of the log carried onto the project's: the copies are brought up to date
    /// first, then all the references written at once.
    fn snags(&self, log: &Path) -> Result<Attempt<Carried>, Unfiled> {
        let text = text_of(Some(log))?;
        let gone = self.carried_before()?;
        let open = carry::open_snags(self.id, &text, REVIEW_DISPOSITIONS, &gone);
        let mut out = Carried::default();
        if text.is_empty() {
            return Ok(Attempt::Done(out));
        }
        let none = |open: Vec<Snag>, why: &str| {
            open.into_iter()
                .map(|s| Unfiled::new(format!("snag {}", s.title), why))
                .collect()
        };
        let Some(to) = self.site.path("project-snag-log") else {
            out.failed = none(open, "this layout keeps no project snag log");
            return Ok(Attempt::Done(out));
        };
        let project = plain_store(self.site, &to)
            .and_then(|()| text_of(Some(&to)).map_err(|e| e.to_string()));
        let project = match project {
            Ok(project) => project,
            Err(why) => {
                out.failed = none(open, &why);
                return Ok(Attempt::Done(out));
            }
        };
        let (here, there) = (log.parent().unwrap_or(log), to.parent().unwrap_or(&to));
        let shown = |words: &str| self.moving().relink(words, &place(here), &place(there));
        let back = moving(self.filed, self.live);
        let target = Self::link(there, &self.filed_at(log));
        let copies = carry::copied_snags(self.id, &project, &target, |words| {
            back.relink(words, &place(there), &place(here))
        });
        let plan = carry::settle_snags(&text, open, &copies, (REVIEW_DISPOSITIONS, &gone), shown);
        for copy in &plan.closed {
            out.lines.push(format!(
                "took the snag {} out of {}: it was closed in the shift's log after it was copied",
                nightshift_domain::inbox::key(&copy.text),
                self.site_name(&to)
            ));
        }
        let Some(ready) = self.copy_snags(plan, (log, &to), &project, shown) else {
            return Ok(Attempt::Again);
        };
        let mut lines = Vec::new();
        for Ready { snag, failed } in ready {
            if let Some(why) = failed {
                out.failed
                    .push(Unfiled::new(format!("snag {}", snag.title), why));
                continue;
            }
            let at = format!(
                "{}#{}",
                Self::link(&self.filed_at(here), &to),
                carry::anchor(&snag.identity)
            );
            let line = carry::reference(&snag.title, &at, "open", self.date);
            out.lines.push(format!(
                "carried the open snag {} to {}",
                snag.title,
                self.site_name(&to)
            ));
            lines.push((snag, line));
        }
        if !lines.is_empty() {
            let failed = |why| Unfiled::new(log.display().to_string(), why);
            if !put_over(log, &text, &carry::with_references(&text, &lines)).map_err(failed)? {
                return Ok(Attempt::Again);
            }
        }
        Ok(Attempt::Done(out))
    }

    /// Bring the project's log `to`, which read `project`, up to date with `plan`: each snag with
    /// why it is not there when it is not; `None` when the log changed meanwhile.
    fn copy_snags(
        &self,
        plan: SnagPlan,
        (log, to): (&Path, &Path),
        project: &str,
        shown: impl Fn(&str) -> String,
    ) -> Option<Vec<Ready>> {
        let there = to.parent().unwrap_or(to);
        let entry = |snag: &Snag| {
            let item = item_number_in(&snag.text);
            let from = self.from(there, log, item, &carry::anchor(&snag.identity));
            carry::carried_entry(&shown(&snag.text), &from)
        };
        let new = plan
            .open
            .iter()
            .any(|(_, step)| matches!(step, carry::Step::Add | carry::Step::Instead(_)));
        let mut written = if new { self.exposed(log, to) } else { Ok(()) };
        let mut changes: Vec<(Copied, Option<String>)> =
            plan.closed.into_iter().map(|copy| (copy, None)).collect();
        let mut adds = String::new();
        let mut ready = Vec::new();
        for (snag, step) in plan.open {
            let also = |copy: &Copied| {
                format!(
                    "{} already has \"{}\" from this shift",
                    self.site_name(to),
                    nightshift_domain::inbox::key(&copy.text)
                )
            };
            let failed = match step {
                carry::Step::There => None,
                carry::Step::Add => {
                    adds.push_str(&entry(&snag));
                    adds.push('\n');
                    None
                }
                carry::Step::Instead(copy) => {
                    changes.push((copy, Some(entry(&snag))));
                    None
                }
                carry::Step::Both(copy) => Some(format!(
                    "{}, and both were edited since it was copied; bring what matters into that copy and delete this one, then file the shift again",
                    also(&copy)
                )),
                carry::Step::Unsure(copy) => Some(format!(
                    "{}, which is no longer in the shift's log; if this is the same snag, or that one is settled, delete that copy, then file the shift again",
                    also(&copy)
                )),
            };
            ready.push(Ready { snag, failed });
        }
        if written.is_ok() && !changes.is_empty() {
            match put_over(to, project, &carry::with_copies(project, &changes)) {
                Ok(true) => {}
                Ok(false) => return None,
                Err(why) => written = Err(why),
            }
        }
        if written.is_ok() && !adds.is_empty() {
            written =
                append(to, &adds).map_err(|e| format!("{} was not written: {e}", to.display()));
        }
        let now = fs::read_to_string(to).unwrap_or_default();
        for one in ready.iter_mut().filter(|r| r.failed.is_none()) {
            if !carry::holds_snag(&now, &one.snag.identity) {
                one.failed =
                    Some(written.clone().err().unwrap_or_else(|| {
                        format!("{} does not read back as written", to.display())
                    }));
            }
        }
        Some(ready)
    }
}

/// The bullets typed into the parking lot `text` that ask for a decision and have no file yet.
#[must_use]
pub fn asked_in(text: &str) -> Vec<String> {
    nightshift_domain::inbox::read_lot(text)
        .below()
        .filter(|entry| decisions::asks(entry))
        .map(str::to_owned)
        .collect()
}

/// Why a record that another writer never leaves alone is not carried.
const KEEPS_CHANGING: &str =
    "it changed each time it was read; file the shift again once nothing writes to it";

/// The number after the word item in `words`, as `Item 11 — title` and `seen on item 3` name one.
fn item_number_in(words: &str) -> &str {
    let low = words.to_ascii_lowercase();
    low.match_indices("item ")
        .find_map(|(at, word)| {
            let rest = &words[at + word.len()..];
            let end = rest
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(rest.len());
            (end > 0).then(|| &rest[..end])
        })
        .unwrap_or_default()
}

/// An item's number and title, as a sentence names it.
fn titled(block: &Block) -> &str {
    block.label.trim_end_matches('.')
}

/// The places in `all` of the items `block` says it comes after.
fn comes_after(block: &Block, all: &[Block]) -> Vec<usize> {
    item_order::in_body(&block.body())
        .iter()
        .filter_map(|n| {
            all.iter()
                .position(|b| item_number(&b.label) == n.to_string())
        })
        .collect()
}

/// The places of the items in an order that puts each one behind those it comes after.
fn dependencies_first(all: &[Block]) -> Vec<usize> {
    fn visit(at: usize, all: &[Block], seen: &mut [bool], out: &mut Vec<usize>) {
        if std::mem::replace(&mut seen[at], true) {
            return;
        }
        for on in comes_after(&all[at], all) {
            visit(on, all, seen, out);
        }
        out.push(at);
    }
    let (mut seen, mut out) = (vec![false; all.len()], Vec::new());
    for at in 0..all.len() {
        visit(at, all, &mut seen, &mut out);
    }
    out
}

/// The title of the draft at `file`.
fn title_at(file: &Path) -> String {
    let name = file_name(file);
    fs::read_to_string(file)
        .ok()
        .and_then(|t| Draft::read(&name, &t))
        .map_or(name, |d| d.title)
}

/// A copy found by its identity is the record's own only while the original still reads as it did
/// when the copy was made.
fn same_original(there: &str, now: &str, dest: &Path) -> Result<(), String> {
    if there == now {
        return Ok(());
    }
    Err(format!(
        "it changed after it was copied to {}; bring what differs into that copy, then delete its source: line there or the original here, and file the shift again",
        dest.display()
    ))
}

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
    crate::write::append(path, &add)
}

/// Refuse a destination reached through a link.
pub(crate) fn plain_store(site: &Site, path: &Path) -> Result<(), String> {
    match crate::filing_links::link_on_the_way(site.state().root(), path) {
        Some(link) => Err(format!(
            "{} is a link, and nothing is filed through one; replace it with a folder or file of its own",
            link.display()
        )),
        None => Ok(()),
    }
}
