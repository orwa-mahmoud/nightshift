//! The lists of filed shifts that hold their decisions as entries: each decision is written as a
//! file of its own, with the day, the shift and the answer it has, and its list becomes the page
//! that leads to those files.

use crate::system::fs;
use std::collections::BTreeSet;

use nightshift_domain::decision::file_id;
use nightshift_domain::layout::{shift_tail, LAYOUT_VERSION};
use nightshift_domain::migrate::Record;
use nightshift_domain::old_list::{self, shift_folder};
use nightshift_domain::punch::item_ids;

use super::steps::Step;
use super::Plan;
use crate::filing::filed_shift;
use crate::record::decision_pages::tables;
use crate::record::decisions_table::{paths, sources, Page, Source};
use crate::record::named_files;
use crate::record::trail;
use crate::rules::labels::{self, Labels, PRIORITIES};
use nightshift_domain::path_text::under;

/// The folder of a shift its receipts are kept in, in every layout.
const RECEIPTS: &str = "receipts";
/// The list whose items have ids of their own.
const ITEMS: &str = "punch-list.md";

/// The files the decisions of old lists and the snags of old logs go into.
#[derive(Default)]
pub(super) struct NewFiles {
    /// Every id a record has already, read when the first list needs one.
    pub(super) ids: Option<BTreeSet<String>>,
    /// Each new file after the list its record was in, named by its place before the moves.
    pub(super) made: Vec<(String, String)>,
}

/// A list as the plan reads it.
pub(super) struct List<'a> {
    /// Its place before the moves.
    pub(super) rel: &'a str,
    /// Its place once they are made.
    pub(super) now: &'a str,
    /// What it holds.
    pub(super) text: &'a str,
    /// The same with its links written for its new place.
    pub(super) linked: &'a str,
}

impl Plan<'_> {
    /// The step that makes `list` the page of its decisions, each of which `out` then names as a
    /// new file; `None` for a record that is no list of a filed shift, or holds no decision.
    /// `files` are the project's Markdown records.
    ///
    /// # Errors
    /// The records of the shift cannot be read.
    pub(super) fn old_list(
        &self,
        list: &List<'_>,
        files: &[String],
        new: &mut NewFiles,
        out: &mut Vec<Record>,
    ) -> Result<Option<Step>, String> {
        let archive = self.archive_root();
        let folders = (
            shift_folder(list.rel, old_list::LIST, &archive),
            shift_folder(list.now, old_list::LIST, &archive),
        );
        let (Some(was), Some(home)) = folders else {
            return Ok(None);
        };
        let (table, dir) = (self.site.table(), self.abs(was));
        let mut entries =
            filed_shift::unfiled(table, &dir, list.linked).map_err(|e| e.to_string())?;
        if entries.is_empty() {
            return Ok(None);
        }
        let parked = table
            .path_at(LAYOUT_VERSION, "parked")
            .and_then(shift_tail)
            .ok_or("the layout keeps no decisions in a shift")?;
        let mut records = sources(&dir, &paths(&dir, &[RECEIPTS, parked]));
        let ids = new.ids.get_or_insert_with(|| self.ids_in(files));
        let (from, to) = (
            list.now.rsplit_once('/').map_or("", |(folder, _)| folder),
            under(home, parked),
        );
        for entry in &mut entries {
            labels::set_keys(self.site, &mut entry.bullet);
            let id = entry
                .ids(list.now)
                .find(|id| ids.insert(id.clone()))
                .ok_or("no id is free for a decision")?;
            let name = named_files::file_name(&entry.bullet.title, &id);
            let text = trail::moved(self.site, &entry.record(), &self.abs(from), &self.abs(&to));
            let file = under(&to, &name);
            out.push(Record::Decision(file.clone(), text.clone()));
            new.made.push((list.rel.to_owned(), file));
            records.push(Source {
                path: under(parked, &name),
                text,
            });
        }
        records.sort_by(|a, b| a.path.cmp(&b.path));
        let page = if from == home {
            Page::Folder
        } else {
            Page::Run
        };
        let tables = tables(&records, page, &Labels::of(Some(self.site), PRIORITIES));
        let told_at: Vec<usize> = entries.iter().map(|entry| entry.line).collect();
        out.push(Record::Page(list.now.to_owned()));
        Ok(Some(Step::Page {
            file: list.now.to_owned(),
            was: nightshift_domain::digest::sha256_hex(list.text.as_bytes()),
            text: old_list::page(list.linked, &told_at, &tables),
        }))
    }

    /// Every id the records at `files` have: the one a file's name ends with, and those of items.
    pub(super) fn ids_in(&self, files: &[String]) -> BTreeSet<String> {
        let mut ids = BTreeSet::new();
        for rel in files {
            let name = rel.rsplit('/').next().unwrap_or(rel);
            ids.extend(file_id(name));
            if name == ITEMS {
                ids.extend(item_ids(
                    &fs::read_to_string(self.abs(rel)).unwrap_or_default(),
                ));
            }
        }
        ids
    }
}
