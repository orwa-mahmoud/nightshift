//! The decisions a filed shift leaves open, carried to the project's inbox.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use nightshift_domain::carry::Kind;
use nightshift_domain::{carry, record};

use super::open_items::{item_number_in, same_original};
use super::{
    file_name, plain_store, put, put_over, take_back, text_of, Carried, Shift, Unfiled,
    KEEPS_CHANGING,
};
use crate::filing::filing_links::place;
use crate::project::state_dir::is_plain_folder;
use crate::record::named_files;
use crate::record::revise::{attempted, Attempt};

/// A decision of the shift that waits for an answer.
fn open_decision(text: &str) -> bool {
    if carry::is_reference(text) || nightshift_domain::decision::is_notice(text) {
        return false;
    }
    nightshift_domain::decision::standing(text).is_open()
}

impl Shift<'_> {
    /// The decision files still open, in name order.
    pub(super) fn decisions(&self) -> Result<Vec<PathBuf>, Unfiled> {
        let Some(dir) = self.path("parked") else {
            return Ok(Vec::new());
        };
        if dir.is_named() && !is_plain_folder(&dir) {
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

    pub(super) fn carry_decisions(&self, out: &mut Carried) {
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

    /// One decision carried into the folder `to`: where it is now, or nothing when it was answered
    /// meanwhile and so stays with the shift.
    pub(super) fn decision(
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
        if dest.is_named() {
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
}
