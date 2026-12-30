//! The private half of a shift in a clone that pulled the other half: Git carries the shared records
//! to their new place and leaves the clone's own files at the earlier one. Which shift they belong
//! to is known by its identity, read from the half itself, else from Git's history of the place.

use nightshift_domain::layout::{HISTORY_SUBJECTS_FOLDER, LAYOUT_3_SHIFTS_FOLDER};
use nightshift_domain::list_files::{CONTRACT_FILE, ONE_FILE_LIST};
use nightshift_domain::shift_records::archive_date;

use super::filed::{names_folder, Group, TAG_LENGTH, UNKNOWN_ID};
use super::layout4::{outside, SHIFT_ID_FILE};
use super::{entry, ls, Plan};
use crate::project::state_dir::{is_plain_file, is_plain_folder};
use nightshift_domain::path_text::under;

/// Where the other half of a filed shift is.
pub(super) enum Home {
    /// There is no other half: the shift is whole.
    None,
    At(String),
    /// Several filed shifts could be it.
    Several(Vec<String>),
}

impl Plan<'_> {
    /// The identity of the shift whose folder is `folder`: the one it records, else the last one
    /// Git's history holds for it.
    pub(super) fn identity(&self, folder: &str) -> Option<String> {
        self.recorded_id(folder).or_else(|| {
            let file = under(folder, SHIFT_ID_FILE);
            if entry(&self.abs(&file)) {
                return None;
            }
            let text = self.last_committed(&file)?;
            known(text.lines().next().unwrap_or_default())
        })
    }

    /// The identity the folder `folder` records.
    pub(super) fn recorded_id(&self, folder: &str) -> Option<String> {
        known(&crate::filing::archive::shift_id_of(&self.abs(folder))?)
    }

    /// The text the state file `rel` had when a commit last wrote it; `None` when Git has none, or
    /// cannot say.
    fn last_committed(&self, rel: &str) -> Option<String> {
        let repo = self.repo();
        if !repo.online {
            return None;
        }
        let path = repo.from_top(rel);
        let ask = |args: &[&str]| {
            let (code, out) =
                crate::checkout::git::exchange(&repo.top, args, &[], |_| true).ok()?;
            (code == 0).then(|| String::from_utf8_lossy(&out).trim().to_owned())
        };
        let commit = ask(&[
            "log",
            "-1",
            "--full-history",
            "--no-renames",
            "--diff-filter=AM",
            "--format=%H",
            "--",
            &path,
        ])
        .filter(|c| !c.is_empty())?;
        ask(&["show", &format!("{commit}:{path}")])
    }

    /// The filed folder of the live shift whose private half is `half`, when it was filed since.
    /// A shift with its own punch list is live.
    pub(super) fn filed_since(&self, half: &str) -> Option<String> {
        if self.has_list(half) {
            return None;
        }
        let id = self.identity(half)?;
        self.filed_folders("")
            .into_iter()
            .find(|f| self.recorded_id(f).as_ref() == Some(&id))
    }

    /// Where the other half of the shift in `shift`, filed in the group `name`, is: the filed
    /// folder of the same identity, or, for a shift whose identity Git was never given, the one
    /// the archive layout would give it. Two folders that each hold a punch list are two filings,
    /// not two halves.
    pub(super) fn other_half(&self, name: &str, group: &Group, shift: &str) -> Home {
        let listed = self.has_list(shift);
        let halves = |f: &String| !(listed && self.has_list(f));
        let id = self.recorded_id(shift).or_else(|| {
            let of_group = || self.identity(&group.at);
            self.identity(shift).or_else(of_group)
        });
        // The shift was flattened in the group's own folder.
        if !listed && self.has_list(&group.at) {
            let its = self.recorded_id(&group.at);
            if its.is_none() || id.is_none() || its == id {
                return Home::At(group.at.clone());
            }
        }
        let filed = self.filed_folders(&group.at);
        if let Some(id) = &id {
            let same = |f: &&String| self.recorded_id(f).as_ref() == Some(id);
            if let Some(home) = filed.iter().filter(|f| halves(f)).find(same) {
                return Home::At(home.clone());
            }
        }
        if !self.shared {
            return Home::None;
        }
        let mut named: Vec<String> = filed
            .into_iter()
            .filter(halves)
            .filter(|f| self.filed_as(f, name, (shift, listed), id.as_deref()))
            .collect();
        match (named.pop(), named.is_empty()) {
            (None, _) => Home::None,
            (Some(one), true) => Home::At(one),
            (Some(last), false) => {
                named.push(last);
                Home::Several(named)
            }
        }
    }

    /// Whether the shift's folder `shift`, filed in the group `name`, is one a layout names for the
    /// title of the punch list in `titled`.
    fn named_for(&self, shift: &str, name: &str, titled: &str) -> bool {
        let title = self.title_of(titled);
        let date = archive_date(name).unwrap_or(name);
        let folder = shift.rsplit('/').next().unwrap_or_default();
        ["name", "date-name", "date"].iter().any(|layout| {
            let base = nightshift_domain::archive::named_base(layout, date, UNKNOWN_ID, &title);
            names_folder(folder, &base)
        })
    }

    /// The archive's folders that already are one shift's, all but `except`.
    fn filed_folders(&self, except: &str) -> Vec<String> {
        let root = self.archive_root();
        if root.is_empty() || outside(&root) {
            return Vec::new();
        }
        ls(&self.abs(&root))
            .into_iter()
            .filter(|f| !f.starts_with('.') && f != HISTORY_SUBJECTS_FOLDER)
            .map(|f| under(&root, &f))
            .filter(|f| f != except && is_plain_folder(&self.abs(f)) && self.holds_a_shift(f))
            .filter(|f| !is_plain_folder(&self.abs(&under(f, LAYOUT_3_SHIFTS_FOLDER))))
            .collect()
    }

    /// Whether the shift's folder `folder` holds its punch list.
    pub(super) fn has_list(&self, folder: &str) -> bool {
        [ONE_FILE_LIST, CONTRACT_FILE]
            .iter()
            .any(|name| is_plain_file(&self.abs(&under(folder, name))))
    }

    /// Whether the folder `f` has the name the archive layout would give the shift in `shift`, filed
    /// in the group `name`. `listed` when that half holds the punch list, `id` its identity.
    fn filed_as(
        &self,
        f: &str,
        name: &str,
        (shift, listed): (&str, bool),
        id: Option<&str>,
    ) -> bool {
        let its = self.recorded_id(f);
        if its.is_some() && id.is_some() {
            return false;
        }
        let titled = if listed { shift } else { f };
        if !self.named_for(shift, name, titled) {
            return false;
        }
        let folder = f.rsplit('/').next().unwrap_or_default();
        match its.as_deref().or(id) {
            Some(id) => names_folder(folder, &self.filed_base(name, id, titled)),
            // The other clone knew the identity the folder's name ends with.
            None => folder
                .strip_prefix(&self.untagged_base(name, UNKNOWN_ID, titled))
                .and_then(|tag| tag.strip_prefix('-'))
                .and_then(|tag| tag.split_at_checked(TAG_LENGTH))
                .is_some_and(|(tag, repeat)| {
                    tag.bytes().all(|b| b.is_ascii_alphanumeric()) && names_folder(repeat, "")
                }),
        }
    }
}

/// `id` as an identity that tells shifts apart.
pub(super) fn known(id: &str) -> Option<String> {
    let id = id.trim();
    (!id.is_empty() && id != UNKNOWN_ID).then(|| id.to_owned())
}
