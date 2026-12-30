//! The decisions and the snags a filed shift leaves open, each a file, carried to the project's
//! inbox.

use crate::record::snags;
use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use nightshift_domain::carry::Kind;
use nightshift_domain::snag::Snag;
use nightshift_domain::{carry, decision, record};

use super::open_items::{item_number_in, same_original};
use super::{
    file_name, plain_store, put, put_over, take_back, text_of, Carried, Shift, Unfiled,
    KEEPS_CHANGING,
};
use crate::filing::filing_links::place;
use crate::project::state_dir::is_plain_folder;
use crate::record::named_files;
use crate::record::revise::{attempted, Attempt, Changes};

/// The records of one kind that have a file each: where a shift keeps them, and the project.
pub(super) struct Sort {
    kind: Kind,
    /// Their folder in a shift, and the project's.
    from: &'static str,
    to: &'static str,
    /// Whether the file with this text waits for the owner.
    is_open: fn(&str) -> bool,
    title: fn(&str) -> String,
    /// The words by which a file is known to hold the same record as another, found twice.
    words: fn(&str) -> Option<String>,
}

pub(super) const DECISIONS: Sort = Sort {
    kind: Kind::Decision,
    from: "parked",
    to: "project-decisions",
    is_open: |text| {
        !carry::is_reference(text)
            && !decision::is_notice(text)
            && decision::standing(text).is_open()
    },
    title: decision::shown_title,
    words: |_| None,
};

pub(super) const SNAGS: Sort = Sort {
    kind: Kind::Snag,
    from: "snags",
    to: "project-snags",
    is_open: |text| Snag::read(text).is_some_and(|snag| snag.is_open()),
    title: |text| Snag::read(text).map_or_default(|snag| snag.title),
    words: |text| {
        let snag = Snag::read(text).filter(Snag::is_open)?;
        Some(format!("{}\n{}", snag.title, snag.evidence))
    },
};

/// A record of the project a carried one may already be.
struct There {
    file: PathBuf,
    /// The originals it was carried from.
    source: String,
    words: Option<String>,
}

impl There {
    /// The record at `file`; `None` when it cannot be read.
    fn read(sort: &Sort, file: PathBuf) -> Option<Self> {
        let text = fs::read_to_string(&file).ok()?;
        Some(Self {
            file,
            source: record::get(&text, carry::SOURCE),
            words: (sort.words)(&text),
        })
    }
}

impl Shift<'_> {
    /// The files of this `sort` still open, in name order.
    pub(super) fn open_files(&self, sort: &Sort) -> Result<Vec<PathBuf>, Unfiled> {
        let Some(dir) = self.path(sort.from) else {
            return Ok(Vec::new());
        };
        if dir.is_named() && !is_plain_folder(&dir) {
            return Err(Unfiled::new(
                dir.display().to_string(),
                format!(
                    "it is not a plain folder, so the {}s in it cannot be read",
                    sort.kind.word()
                ),
            ));
        }
        let mut out = Vec::new();
        for file in named_files::files(&dir) {
            if !file_name(&file).starts_with('.') && (sort.is_open)(&text_of(Some(&file))?) {
                out.push(file);
            }
        }
        Ok(out)
    }

    /// Carry every open file of this `sort`: how many went.
    pub(super) fn carry_files(&self, sort: &Sort, out: &mut Carried) -> usize {
        let word = sort.kind.word();
        let found = match self.open_files(sort) {
            Ok(found) => found,
            Err(e) => {
                out.failed.push(e);
                return 0;
            }
        };
        // An older layout names no folder for the project's snags: they stand beside its log.
        let to = self.site.path(sort.to).or_else(|| {
            let log = self.site.path("project-snag-log");
            log.filter(|_| sort.kind == Kind::Snag)
                .map(|log| snags::folder(&log))
        });
        let mut there: Vec<There> = to.as_deref().map_or_default(|to| {
            let files = named_files::files(to).into_iter();
            files.filter_map(|f| There::read(sort, f)).collect()
        });
        let mut changes = Changes::begin();
        let mut went = 0;
        for file in found {
            let name = file_name(&file);
            let carried = match &to {
                Some(to) => attempted(KEEPS_CHANGING.into(), || {
                    self.open_file(sort, (&file, &name), (to, &there), &mut changes)
                }),
                None => Err(format!("this layout keeps no project {word}s")),
            };
            match carried {
                Ok(Some(at)) => {
                    went += 1;
                    if !there.iter().any(|one| one.file == at) {
                        there.extend(There::read(sort, at.clone()));
                    }
                    out.lines.push(format!(
                        "carried the open {word} {name} to {}",
                        self.site_name(&at)
                    ));
                }
                Ok(None) => {}
                Err(why) => out.failed.push(Unfiled::new(format!("{word} {name}"), why)),
            }
        }
        if let Err(why) = changes.settle() {
            out.failed.push(Unfiled::new(
                format!("{word}s"),
                format!("what was written to them meanwhile was not added: {why}"),
            ));
        }
        went
    }

    /// One file carried into the folder `to`: where it is now, or nothing when it was answered
    /// meanwhile and so stays with the shift.
    fn open_file(
        &self,
        sort: &Sort,
        (file, name): (&Path, &str),
        (to, there): (&Path, &[There]),
        changes: &mut Changes,
    ) -> Result<Attempt<Option<PathBuf>>, String> {
        let text = fs::read_to_string(file).map_err(|e| format!("it cannot be read: {e}"))?;
        let id = carry::identity(self.id, sort.kind, name);
        let source = carry::source_field(&id, &text);
        plain_store(self.site, to)?;
        fs::create_dir_all(to).map_err(|e| format!("{} cannot be made: {e}", to.display()))?;
        let known = there.iter().find(|one| carry::names(&one.source, &id));
        let moved = self
            .moving()
            .relink(&text, &place(file.parent().unwrap_or(file)), &place(to));
        let words = (sort.words)(&moved);
        let same = words.and_then(|words| {
            let mut there = there.iter();
            there.find(|one| one.words.as_ref() == Some(&words))
        });
        let title = Some((sort.title)(&text))
            .filter(|title| !title.is_empty())
            .unwrap_or_else(|| name.to_owned());
        let (dest, made) = match known {
            Some(one) => {
                same_original(&one.source, &source, &one.file)?;
                (one.file.clone(), false)
            }
            None if !(sort.is_open)(&text) => return Ok(Attempt::Done(None)),
            None => match same {
                Some(one) => (one.file.clone(), false),
                None => (
                    self.new_file((file, name), to, &title, (&text, &source))?,
                    true,
                ),
            },
        };
        let dir = file.parent().unwrap_or(file);
        let line = carry::reference(
            &title,
            &Self::link(&self.filed_at(dir), &dest),
            "open",
            self.date,
        );
        if !put_over(changes, file, &text, &format!("{line}\n"))? {
            return take_back(&dest, made);
        }
        Ok(Attempt::Done(Some(dest)))
    }

    /// The record `name` written as a new file in `to`, its links and its shift with it.
    fn new_file(
        &self,
        (file, name): (&Path, &str),
        to: &Path,
        title: &str,
        (text, source): (&str, &str),
    ) -> Result<PathBuf, String> {
        let dir = file.parent().unwrap_or(file);
        let mut dest = to.join(name);
        if dest.is_named() {
            // Another record has that name: this one gets a name of its own.
            dest = named_files::new_file(self.site, to, title)?;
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
}
