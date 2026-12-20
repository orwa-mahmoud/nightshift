//! Carrying what a shift leaves open to the project when the shift is filed: each unanswered
//! decision to the project's inbox, each unfinished item to a draft of its own, each open snag to
//! the project's snag log.
//!
//! One transfer is one record: written at its destination under an identity of its own, read back,
//! and only then replaced by a reference where it was. A transfer cut short between the two finds
//! its copy again by that identity, so trying again never makes a second one.

use std::fmt;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use nightshift_domain::carry::{self, Block, Kind, Move, Snag};
use nightshift_domain::draft::Draft;
use nightshift_domain::punch::{item_number, ItemState};
use nightshift_domain::{item_order, record};

use crate::filing_links::{moving, place};
use crate::shift_page::REVIEW_DISPOSITIONS;
use crate::site::Site;
use crate::state_dir::{is_plain_file, is_plain_folder};
use crate::{drafts, filing_git, named_files, receipts, write};

/// How often a record that changes while it is carried is read again.
const TRIES: u8 = 3;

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

/// The shift whose open work is carried, and where its folder will be.
pub struct Shift<'a> {
    /// The site with the shift chosen.
    pub site: &'a Site,
    /// What tells this shift from every other: its id.
    pub id: &'a str,
    /// The shift as a person reads it.
    pub name: &'a str,
    /// The shift's folder, live.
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
    nightshift_domain::decision::State::of(&record::get(text, "status")).is_open()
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

/// How a transfer met a source that changed while it was read.
enum Step<T> {
    Done(T),
    Again,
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

    fn list(&self) -> Option<PathBuf> {
        self.site.path("punch-list")
    }

    fn snag_log(&self) -> Option<PathBuf> {
        self.site.path("snag-log")
    }

    /// The decision files still open, in name order.
    fn decisions(&self) -> Result<Vec<PathBuf>, Unfiled> {
        let Some(dir) = self.site.path("parked") else {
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
        let mut out: Vec<String> = carry::blocks(&text_of(self.list().as_deref())?)
            .iter()
            .filter(|b| b.is_unfinished())
            .map(|b| format!("item {}", titled(b)))
            .collect();
        out.extend(
            self.decisions()?
                .iter()
                .map(|f| format!("decision {}", file_name(f))),
        );
        let log = text_of(self.snag_log().as_deref())?;
        out.extend(
            carry::open_snags(self.id, &log, REVIEW_DISPOSITIONS)
                .iter()
                .map(|s| format!("snag {}", s.title)),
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
            match retried(|| self.decision(&file, &name, &to)) {
                Ok(at) => out.lines.push(format!(
                    "carried the open decision {name} to {}",
                    self.site_name(&at)
                )),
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
            |rel| format!("{}/{}", nightshift_domain::layout::STATE_FOLDER, place(rel)),
        )
    }

    /// One decision carried into the folder `to`: where it is now.
    fn decision(&self, file: &Path, name: &str, to: &Path) -> Result<Step<PathBuf>, String> {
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
            None => (self.new_decision(file, name, to, (&text, &source))?, true),
        };
        if fs::read_to_string(file).ok().as_deref() != Some(text.as_str()) {
            return take_back(&dest, made);
        }
        let dir = file.parent().unwrap_or(file);
        let title = nightshift_domain::decision::shown_title(&text);
        let title = if title.is_empty() { name } else { &title };
        let line = carry::reference(
            title,
            &Self::link(&self.filed_at(dir), &dest),
            "open",
            self.date,
        );
        put(file, &format!("{line}\n"))?;
        Ok(Step::Done(dest))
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
            if !block.is_unfinished() {
                continue;
            }
            let id = self.item_identity(&all, at);
            match retried(|| self.item(&list, &id)) {
                Ok(kept) => out.lines.push(format!(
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

    /// What the item at `at` is told apart by: its id, else its words, and its place among the
    /// items that share them. A carried item stays in the list, so no other one changes its place.
    fn item_identity(&self, all: &[Block], at: usize) -> String {
        let named = |b: &Block| {
            if b.id.is_empty() {
                format!("{}\n", b.label)
            } else {
                b.id.clone()
            }
        };
        let what = named(&all[at]);
        let nth = all[..at].iter().filter(|b| named(b) == what).count() + 1;
        carry::identity(self.id, Kind::Item, &format!("{what}\n{nth}"))
    }

    /// One unfinished item carried to a draft: the draft's file.
    fn item(&self, list: &Path, id: &str) -> Result<Step<PathBuf>, String> {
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
            None => (self.new_draft(list, &dir, (&all, at), &source)?, true),
        };
        if fs::read_to_string(list).ok().as_deref() != Some(text.as_str()) {
            return take_back(&dest, made);
        }
        let line = carry::reference(
            &title_at(&dest),
            &Self::link(&self.filed_at(list.parent().unwrap_or(list)), &dest),
            block.status(),
            self.date,
        );
        put(list, &carry::with_reference(&text, block, &line))?;
        Ok(Step::Done(dest))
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
        let words = body
            .split('\n')
            .map(|l| item_order::of_shift(l, self.name))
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
        let folder = receipts::dir(self.site);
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
        let text = match text_of(Some(&log)) {
            Ok(text) => text,
            Err(e) => return out.failed.push(e),
        };
        let found = carry::open_snags(self.id, &text, REVIEW_DISPOSITIONS);
        let Some(to) = self.site.path("project-snag-log") else {
            for s in found {
                out.failed.push(Unfiled::new(
                    format!("snag {}", s.title),
                    "this layout keeps no project snag log",
                ));
            }
            return;
        };
        for snag in found {
            match retried(|| self.snag(&log, &snag, &to)) {
                Ok(()) => out.lines.push(format!(
                    "carried the open snag {} to {}",
                    snag.title,
                    self.site_name(&to)
                )),
                Err(why) => out
                    .failed
                    .push(Unfiled::new(format!("snag {}", snag.title), why)),
            }
        }
    }

    /// One open snag carried onto the project's log `to`.
    fn snag(&self, log: &Path, snag: &Snag, to: &Path) -> Result<Step<()>, String> {
        let text = fs::read_to_string(log).map_err(|e| format!("the log cannot be read: {e}"))?;
        let (here, there) = (log.parent().unwrap_or(log), to.parent().unwrap_or(to));
        let holds =
            |to: &Path| fs::read_to_string(to).is_ok_and(|t| carry::holds_snag(&t, &snag.identity));
        plain_store(self.site, to)?;
        if !holds(to) {
            self.exposed(log, to)?;
            let words = self
                .moving()
                .relink(&snag.text, &place(here), &place(there));
            let item = item_number_in(&snag.text);
            let from = self.from(there, log, item, &carry::anchor(&snag.identity));
            append(to, &format!("{words}\n  From: {from}\n"))
                .map_err(|e| format!("{} was not written: {e}", to.display()))?;
            if !holds(to) {
                return Err(format!("{} does not read back as written", to.display()));
            }
        }
        let line = carry::reference(
            &snag.title,
            &format!(
                "{}#{}",
                Self::link(&self.filed_at(here), to),
                carry::anchor(&snag.identity)
            ),
            "open",
            self.date,
        );
        let Some(now) = carry::retire_snag(&text, snag, REVIEW_DISPOSITIONS, &line) else {
            return Err(
                "it changed in the shift's log while it was carried; file the shift again".into(),
            );
        };
        if fs::read_to_string(log).ok().as_deref() != Some(text.as_str()) {
            return Ok(Step::Again);
        }
        put(log, &now)?;
        Ok(Step::Done(()))
    }
}

/// `step` again while its source changes under it.
fn retried<T>(step: impl Fn() -> Result<Step<T>, String>) -> Result<T, String> {
    for _ in 0..TRIES {
        if let Step::Done(done) = step()? {
            return Ok(done);
        }
    }
    Err("it changed each time it was read; file the shift again once nothing writes to it".into())
}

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
fn take_back<T>(dest: &Path, made: bool) -> Result<Step<T>, String> {
    if !made {
        return Ok(Step::Again);
    }
    fs::remove_file(dest).map_err(|e| {
        format!(
            "it changed while it was copied, and the copy {} could not be removed: {e}",
            dest.display()
        )
    })?;
    Ok(Step::Again)
}

/// Write `text` to `path` and read it back.
fn put(path: &Path, text: &str) -> Result<(), String> {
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
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?
        .write_all(add.as_bytes())
}

/// Refuse a destination reached through a link.
fn plain_store(site: &Site, path: &Path) -> Result<(), String> {
    match crate::filing_links::link_on_the_way(site.state().root(), path) {
        Some(link) => Err(format!(
            "{} is a link, and nothing is filed through one; replace it with a folder or file of its own",
            link.display()
        )),
        None => Ok(()),
    }
}
