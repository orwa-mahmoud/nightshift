//! The snag logs that hold their snags as entries: each snag is written as a file of its own beside
//! its log, and the log becomes the page that leads to those files. What is no entry stays in it.

use std::collections::BTreeSet;

use nightshift_domain::finding;
use nightshift_domain::inbox;
use nightshift_domain::migrate::Record;
use nightshift_domain::old_list::shift_folder;
use nightshift_domain::path_text::under;
use nightshift_domain::punch::id_from_words;
use nightshift_domain::snag::{self, Snag, FOLDER, LOG};

use super::old_lists::{List, NewFiles};
use super::steps::Step;
use super::Plan;
use crate::record::named_files;
use crate::record::snags::{self, Filed};
use crate::record::trail;

/// How much of a line that is no snag its note quotes.
const QUOTED: usize = 80;

/// The ids the snag `words` of the log at `log` may take, the same ones every time they are read.
fn ids(log: &str, words: &str) -> impl Iterator<Item = String> {
    let of = format!("{log}\n{words}");
    (0_u32..).map(move |turn| id_from_words(&format!("{of}\n{turn}")))
}

impl Plan<'_> {
    /// Whether the record at `now` is the log of a shift, live or filed, or the project's own.
    fn is_log(&self, now: &str) -> bool {
        self.is_kept_at(now, &["snag-log", "project-snag-log"])
            || shift_folder(now, LOG, &self.archive_root()).is_some()
    }

    /// The step that makes the log `list` the page of its snags, each of which `out` then names as a
    /// new file; `None` for a record that is no log, or holds no snag as an entry. A line of a log
    /// that is no snag is named too.
    ///
    /// # Errors
    /// The snags beside the log cannot be read.
    pub(super) fn old_log(
        &self,
        list: &List<'_>,
        files: &[String],
        new: &mut NewFiles,
        out: &mut Vec<Record>,
    ) -> Result<Option<Step>, String> {
        if !self.is_log(list.now) {
            return Ok(None);
        }
        let read = inbox::read(list.linked);
        for (line, stray) in read.strays() {
            if !snag::is_shipped(&stray) {
                let quoted: String = stray.chars().take(QUOTED).collect();
                out.push(Record::Note(format!(
                    "{} line {line} is no snag and stays in the log: {quoted}",
                    list.now
                )));
            }
        }
        let folder = list.now.rsplit_once('/').map_or("", |(folder, _)| folder);
        let (from, to) = (self.abs(folder), under(folder, FOLDER));
        let was = self.abs(list.rel);
        let known = snags::filed(&was).map_err(|e| format!("{}: {e}", list.rel))?;
        // The project's own log stands in the inbox of no shift.
        let shift = folder
            .strip_suffix("inbox")
            .unwrap_or(folder)
            .trim_end_matches('/');
        let shift = shift.rsplit('/').next().unwrap_or_default();
        let mut made: Vec<Filed> = Vec::new();
        let mut lines = BTreeSet::new();
        for (line, words) in read.placed() {
            let words = trail::moved(self.site, words, &from, &self.abs(&to));
            let mut snag = Snag::of_entry(&words);
            if snag.title.is_empty() {
                continue;
            }
            if let Some(number) = finding::item_named(&words).filter(|_| !shift.is_empty()) {
                snag.item = format!("Item {number}");
            }
            let text = snag.file(shift);
            if !snag::lost(&words, &text).is_empty() {
                out.push(Record::Note(format!(
                    "{} line {line} stays in the log: a file of its own would not hold every word of it",
                    list.now
                )));
                continue;
            }
            lines.insert(line);
            if known.iter().chain(&made).any(|one| one.snag.says(&snag)) {
                continue;
            }
            let taken = new.ids.get_or_insert_with(|| self.ids_in(files));
            let id = ids(list.now, &words)
                .find(|id| taken.insert(id.clone()))
                .ok_or("no id is free for a snag")?;
            let file = under(&to, &named_files::file_name(&snag.title, &id));
            out.push(Record::Snag(file.clone(), text));
            new.made.push((list.rel.to_owned(), file.clone()));
            made.push(Filed {
                file: self.abs(&file),
                id,
                snag,
            });
        }
        if lines.is_empty() {
            return Ok(None);
        }
        let table = snags::index(&was, &made).map_err(|e| format!("{}: {e}", list.rel))?;
        let lines: Vec<usize> = lines.into_iter().collect();
        out.push(Record::Page(list.now.to_owned()));
        Ok(Some(Step::Page {
            file: list.now.to_owned(),
            was: nightshift_domain::digest::sha256_hex(list.text.as_bytes()),
            text: snag::page(list.linked, &lines, &table),
        }))
    }
}
