//! Moves somebody names: a record the migration left, because nothing it reads says where the
//! record belongs, bound for the shift it is of. Every link, private file and unfinished apply is
//! handled as in the migration's own moves.

use std::collections::BTreeSet;
use std::path::{Component, Path};

use nightshift_domain::layout::{is_per_shift, LAYOUT_3_SHIFTS_FOLDER, SHIFTS_FOLDER};

use super::layout4::outside;
use super::moves::{inside_of, Moves};
use super::old_lists::NewFiles;
use super::steps::Steps;
use super::{entry, ls, steps_of, Migration, Plan, Record};
use crate::project::state_dir::is_plain_folder;
use nightshift_domain::path_text::under;

impl Plan<'_> {
    /// The steps that make the moves of `named` and nothing else of the migration, with their
    /// records after those of `out`.
    ///
    /// # Errors
    /// Git, which says what is private, cannot answer, or a shift's records cannot be read.
    pub(super) fn named_moves(
        &self,
        named: &Moves,
        mut out: Vec<Record>,
    ) -> Result<Migration, String> {
        let refused = self.refused(named);
        if !refused.is_empty() {
            out.extend(refused.into_iter().map(Record::Refuse));
            return Ok(Migration {
                records: out,
                steps: Steps::default(),
            });
        }
        out.extend(
            named
                .iter()
                .map(|(from, to)| Record::Move(from.clone(), to.clone())),
        );
        out.extend(self.emptied_by(named).into_iter().map(Record::Prune));
        let mut new = NewFiles::default();
        let edits = self.rewrites((named, &[]), false, &mut new, &mut out)?;
        let ignore = self.ignores(named, &new.made, &mut out)?;
        let mut list = steps_of(&out);
        list.extend(edits);
        list.extend(ignore);
        let hold = self.held().or_else(|| self.hold());
        Ok(Migration {
            records: out,
            steps: Steps {
                list,
                hold,
                marker: None,
            },
        })
    }

    /// Why the moves of `named` cannot be made, one line for each reason.
    fn refused(&self, named: &Moves) -> Vec<String> {
        let mut why: Vec<String> = named
            .iter()
            .flat_map(|(from, to)| [self.cannot_leave(from), self.cannot_take(from, to)])
            .flatten()
            .collect();
        why.extend(entangled(named));
        why
    }

    /// Why nothing may be moved away from `from`.
    fn cannot_leave(&self, from: &str) -> Option<String> {
        if !is_plain_place(from) {
            return Some(format!("{from} is not a path inside the records folder"));
        }
        let path = self.abs(from);
        if !entry(&path) || self.parent_blocked(&path) {
            return Some(format!("{from} is not there, or is behind a link"));
        }
        self.holds_project_records(from)
            .then(|| format!("{from} is where the whole project keeps its records"))
    }

    /// Why `from` may not be moved to `to`.
    fn cannot_take(&self, from: &str, to: &str) -> Option<String> {
        if !is_plain_place(to) || !self.is_in_a_shift(from, to) {
            return Some(format!(
                "{to} is not in the folder of a shift, under {}",
                self.shift_roots().join("/ or ") + "/"
            ));
        }
        let path = self.abs(to);
        (entry(&path) || self.parent_blocked(&path))
            .then(|| format!("{to} is taken: give {from} a name of its own there"))
    }

    /// The folders that hold the folders of shifts.
    fn shift_roots(&self) -> Vec<String> {
        let archive = Some(self.archive_root()).filter(|root| !root.is_empty() && !outside(root));
        let earlier = self.behind.then(|| LAYOUT_3_SHIFTS_FOLDER.to_owned());
        archive
            .into_iter()
            .chain([SHIFTS_FOLDER.to_owned()])
            .chain(earlier)
            .collect()
    }

    /// Whether `to` is the folder of a shift, for a folder `from`, or a place inside one.
    fn is_in_a_shift(&self, from: &str, to: &str) -> bool {
        self.shift_roots().iter().any(|root| {
            inside_of(to, root).is_some_and(|rest| {
                let depth = rest.matches('/').count();
                depth > 1 || (depth == 1 && is_plain_folder(&self.abs(from)))
            })
        })
    }

    /// Whether `from` is, or holds, the current place of something the project keeps once, or a
    /// folder of every shift.
    fn holds_project_records(&self, from: &str) -> bool {
        let table = self.site.table();
        let kept_once = self.keys().into_iter().filter_map(|key| {
            table
                .path_at(super::LAYOUT_VERSION, &key)
                .filter(|path| !is_per_shift(path))
                .map(str::to_owned)
        });
        kept_once
            .chain(self.shift_roots())
            .any(|place| inside_of(&place, from).is_some())
    }

    /// The folders the moves of `named` leave empty, the deepest first. A folder that holds the
    /// folders of shifts stays, and so does one at the top of the records.
    fn emptied_by(&self, named: &Moves) -> Vec<String> {
        let roots = self.shift_roots();
        let mut gone: BTreeSet<String> = named.iter().map(|(from, _)| from.clone()).collect();
        let mut emptied = Vec::new();
        for (from, _) in named {
            let mut at = from.as_str();
            while let Some((dir, _)) = at.rsplit_once('/') {
                let stays = !dir.contains('/')
                    || roots.iter().any(|root| root == dir)
                    || gone.contains(dir)
                    || named.iter().any(|(_, to)| inside_of(to, dir).is_some())
                    || ls(&self.abs(dir))
                        .iter()
                        .any(|name| !gone.contains(&under(dir, name)));
                if stays {
                    break;
                }
                gone.insert(dir.to_owned());
                emptied.push(dir.to_owned());
                at = dir;
            }
        }
        emptied
    }
}

/// Whether `rel` names a place inside the records folder, by its folders alone.
fn is_plain_place(rel: &str) -> bool {
    !rel.is_empty()
        && Path::new(rel)
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
}

/// Why the moves of `named` cannot be made together: the place of one is in the place of another.
fn entangled(named: &Moves) -> Vec<String> {
    let nested = |a: &str, b: &str| inside_of(a, b).is_some() || inside_of(b, a).is_some();
    let mut why = Vec::new();
    for (n, (from, to)) in named.iter().enumerate() {
        if inside_of(to, from).is_some() {
            why.push(format!("{to} is inside {from}, which moves"));
        }
        for (other_from, other_to) in &named[n + 1..] {
            let both = [
                (from, other_from),
                (to, other_to),
                (from, other_to),
                (to, other_from),
            ];
            if let Some((a, b)) = both.into_iter().find(|(a, b)| nested(a, b)) {
                why.push(format!(
                    "{a} and {b} are one inside the other, or the same: move them one after another"
                ));
            }
        }
    }
    why
}
