//! The items a filed shift leaves unfinished, each carried to a draft of its own.

use crate::system::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::carry::{Block, Kind};
use nightshift_domain::draft::{Draft, State};
use nightshift_domain::fence::Fences;
use nightshift_domain::punch::{self, item_number, ItemState};
use nightshift_domain::{carry, item_order};

use super::{
    file_name, plain_store, put_list_over, take_back, text_of, Carried, Shift, Unfiled,
    KEEPS_CHANGING,
};
use crate::crew::agents;
use crate::crew::integration;
use crate::filing::filing_links::place;
use crate::planning::drafts;
use crate::project::site::Site;
use crate::project::state_dir::{is_plain_file, is_plain_folder};
use crate::receipt::receipts;
use crate::record::decisions;
use crate::record::revise::{attempted, Attempt};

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

/// The number after the word item in `words`, as `Item 11 — title` and `seen on item 3` name one.
pub(super) fn item_number_in(words: &str) -> &str {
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
pub(super) fn titled(block: &Block) -> &str {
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
pub(super) fn same_original(there: &str, now: &str, dest: &Path) -> Result<(), String> {
    if there == now {
        return Ok(());
    }
    Err(format!(
        "it changed after it was copied to {}; bring what differs into that copy, then delete its source: line there or the original here, and file the shift again",
        dest.display()
    ))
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
        .filter(|at| {
            punch::items(text)
                .get(*at)
                .is_some_and(|item| punch::item_is_open_work(text, *at, item))
        })
        .filter_map(|at| {
            let id = item_identity(shift, &all, at);
            let kept = open.iter().find(|k| carry::names(&k.draft.source, &id))?;
            Some((kept.clone(), all[at].id.clone()))
        })
        .collect()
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

impl Shift<'_> {
    pub(super) fn carry_items(&self, out: &mut Carried) {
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

    pub(super) fn item_identity(&self, all: &[Block], at: usize) -> String {
        item_identity(self.id, all, at)
    }

    /// One unfinished item carried to a draft: the draft's file, or nothing when the item was ticked
    /// meanwhile.
    pub(super) fn item(&self, list: &Path, id: &str) -> Result<Attempt<Option<PathBuf>>, String> {
        let text = crate::shift::punch_file::read(list)
            .map_err(|e| format!("the list cannot be read: {e}"))?;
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
        if !put_list_over(list, &text, &carry::with_note(&text, block, &line))? {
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
        let own = crate::shift::punch_file::item_file(list, &block.id);
        let place_in_file = if own == list { block.id.as_str() } else { "" };
        draft.from = self.from(dir, &own, item_number(&block.label), place_in_file);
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
        stood.extend(self.built(&block.id));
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

    /// Where the work an agent did on the item is, while it is not merged.
    fn built(&self, item: &str) -> Vec<String> {
        let shift = self.site.selected_shift().unwrap_or_default();
        let of_item =
            |agent: &String| self.site.layout().agent_field(agent, "item").as_deref() == Some(item);
        agents::of(self.site, &shift)
            .iter()
            .filter(|agent| of_item(agent))
            .flat_map(|agent| integration::waiting(self.site, agent))
            .map(|line| format!("- Built and not merged: {line}."))
            .collect()
    }

    /// The items an earlier archive of the shift filed already, which its live list has no more.
    fn filed_before(&self, live: &[Block]) -> Vec<Block> {
        let list = self.list().map(|l| self.filed_at(&l));
        let text = list
            .filter(|l| is_plain_file(l))
            .and_then(|l| crate::shift::punch_file::read(&l).ok())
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
}
