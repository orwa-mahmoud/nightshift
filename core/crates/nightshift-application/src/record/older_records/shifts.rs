//! Every shift of the project, live and filed, in the folders of any layout, with what its own
//! records say about the plan it started from.

use crate::system::fs;
use std::path::Path;

use nightshift_domain::layout::{shift_name_ok, LAYOUT_3_SHIFTS_FOLDER, SHIFTS_FOLDER};
use nightshift_domain::naming::keys;
use nightshift_domain::punch::shift_name;

use super::read::{acts, Act};
use crate::filing::archive;
use crate::filing::shift_folder;
use crate::project::site::Site;
use crate::project::state_dir::{is_plain_file, is_plain_folder};
use crate::record::migrate;
use crate::shift::shift_history;

/// One shift, where it is now.
#[derive(Debug, Clone)]
pub struct ShiftAt {
    /// Its folder, relative to the state folder.
    pub dir: String,
    pub filed: bool,
    /// Its punch list; empty when it has none.
    pub list: String,
    /// What its own plan record holds.
    pub(super) acts: Vec<Act>,
    /// Whether nothing of it is left to do: it is filed, or it ended with no open item.
    pub(super) finished: bool,
}

impl ShiftAt {
    /// The name of its folder.
    #[must_use]
    pub fn name(&self) -> &str {
        self.dir.rsplit('/').next().unwrap_or_default()
    }

    /// The name it was started under, which its filed folder may not keep.
    #[must_use]
    pub fn started_as(&self) -> &str {
        self.acts
            .iter()
            .rev()
            .filter(|a| a.action == "started")
            .find_map(|a| a.run.as_deref())
            .unwrap_or_else(|| self.name())
    }

    /// Where its own plan record is, relative to the state folder.
    #[must_use]
    pub fn plan_record(&self, site: &Site) -> Option<String> {
        record_in(site, &self.dir, "shift-plan-record")
    }

    /// Whether it is called `name`: by its folder, its title or the start it recorded.
    pub(super) fn called(&self, name: &str) -> bool {
        self.name() == name
            || keys(&shift_name(&self.list)).iter().any(|k| k == name)
            || self.acts.iter().any(|a| a.run.as_deref() == Some(name))
    }
}

/// The names in `dir`, in byte order, of its entries that `keep` takes.
fn names(dir: &Path, keep: impl Fn(&Path) -> bool) -> Vec<String> {
    let mut out: Vec<String> = fs::read_dir(dir).map_or_default(|entries| {
        entries
            .filter_map(Result::ok)
            .filter(|e| keep(&e.path()))
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| !n.starts_with('.'))
            .collect()
    });
    out.sort();
    out
}

/// The plain files in `dir` whose names end in `suffix`, in byte order.
pub(super) fn files_in(dir: &Path, suffix: &str) -> Vec<String> {
    let mut out = names(dir, is_plain_file);
    out.retain(|n| n.ends_with(suffix));
    out
}

/// The archive's folder, relative to the state folder. The rules of an earlier layout are read as
/// they are written, for the rules reader no longer takes them.
fn archive_folder(site: &Site) -> Option<String> {
    let root = site.state().root();
    let read = archive::root(site).and_then(|dir| {
        let rel = dir.strip_prefix(root).ok()?;
        Some(crate::project::paths::shown(rel))
    });
    let written = || migrate::rules_value(site, "archive", "root");
    let shipped = || site.layout().relative("archive", "");
    written()
        .or(read)
        .or_else(shipped)
        .map(|rel| rel.trim_matches('/').to_owned())
        .filter(|rel| !rel.is_empty() && !rel.split('/').any(|part| part == ".."))
}

/// Every shift of the project: the live ones, then the filed ones, each in folder order.
#[must_use]
pub fn shifts(site: &Site) -> Vec<ShiftAt> {
    let root = site.state().root();
    let mut out = Vec::new();
    for folder in [SHIFTS_FOLDER, LAYOUT_3_SHIFTS_FOLDER] {
        for name in names(&root.join(folder), is_plain_folder) {
            // In a clone that pulled a migration, what Git left of a shift at its earlier place is
            // the same shift.
            let half = out.iter().any(|s: &ShiftAt| s.name() == name);
            if shift_name_ok(&name) && !half {
                out.extend(one(site, format!("{folder}/{name}"), Some(&name)));
            }
        }
    }
    let Some(archive) = archive_folder(site) else {
        return out;
    };
    for group in names(&root.join(&archive), is_plain_folder) {
        let group = format!("{archive}/{group}");
        let inside = format!("{group}/{LAYOUT_3_SHIFTS_FOLDER}");
        for name in names(&root.join(&inside), is_plain_folder) {
            out.extend(one(site, format!("{inside}/{name}"), None));
        }
        out.extend(one(site, group, None));
    }
    out
}

/// The shift in the folder `dir`, `live` by that name; `None` when nothing in it is a shift's.
fn one(site: &Site, dir: String, live: Option<&str>) -> Option<ShiftAt> {
    let at = site.state().root().join(&dir);
    let text = |key: &str| -> Option<String> {
        let file = crate::filing::filed_shift::in_folder(site.table(), &at, key)?;
        is_plain_file(&file).then(|| crate::shift::punch_file::read(&file).ok())?
    };
    let (list, record, page) = (
        text("punch-list"),
        text("shift-plan-record"),
        text("shift-page"),
    );
    if list.is_none() && record.is_none() && page.is_none() {
        return None;
    }
    let finished = live.is_none_or(|name| {
        let shift = site.for_shift(name);
        shift.path("ended").is_some_and(|f| is_plain_file(&f))
            && !shift.is_live()
            && !shift_history::paused(&shift)
    });
    Some(ShiftAt {
        dir,
        filed: live.is_none(),
        list: list.unwrap_or_default(),
        acts: acts(&record.unwrap_or_default()),
        finished,
    })
}

/// Where the shift in the folder `dir` keeps the record `key`, relative to the state folder.
pub(super) fn record_in(site: &Site, dir: &str, key: &str) -> Option<String> {
    shift_folder::tail(site, key).map(|tail| format!("{dir}/{tail}"))
}
