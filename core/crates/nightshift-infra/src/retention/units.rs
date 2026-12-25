//! The records on disk as the units retention judges, each with its files, its size and its age.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::layout::{
    AGENTS_FOLDER, HISTORY_INDEX_FILE, HISTORY_SUBJECTS_FOLDER, LAYOUT_3_AGENTS_FOLDER,
    LAYOUT_3_SHIFTS_FOLDER, LAYOUT_VERSION, LEGACY_HISTORY_INDEX_FILE,
};
use nightshift_domain::lifecycle::{Lifecycle, Writer};
use nightshift_domain::retention::{self as rules, Category, LOG_FILE};

use super::expiry::RAW_LOGS;
use super::{filed_name, Left, DAY_SECONDS};
use crate::said::said;
use crate::site::Site;
use crate::state_dir::{is_plain_file, is_plain_folder};

/// Where an item's age was read from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgeFrom {
    /// Its shift's recorded end.
    Ended,
    /// The date its folder is named for.
    Name,
    /// Its last change on disk.
    Modified,
}

impl AgeFrom {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Ended => "ended",
            Self::Name => "name",
            Self::Modified => "modified",
        }
    }

    #[must_use]
    pub fn said(self) -> &'static str {
        match self {
            Self::Ended => "from the shift's recorded end",
            Self::Name => "from the date the folder is named for",
            Self::Modified => "from its last change",
        }
    }
}

/// One item a category holds, as found on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unit {
    /// Its path under the state folder, `/`-separated.
    pub rel: String,
    pub path: PathBuf,
    pub category: Category,
    pub bytes: u64,
    /// Each plain file in it: its path under the state folder, size and modification time.
    pub files: Vec<(String, u64, u128)>,
    /// Links inside it, which nothing here follows or exports.
    pub links: Vec<String>,
    pub age: Option<(u64, AgeFrom)>,
    pub fingerprint: String,
    /// The filed shift it is part of; `None` for a filed shift and for an item outside one.
    pub shift: Option<String>,
}

impl Unit {
    /// Whether `rel` is this item or inside it.
    #[must_use]
    pub fn holds(&self, rel: &str) -> bool {
        inside(&self.rel, rel)
    }
}

/// Whether `rel` is `outer` or inside it.
pub(super) fn inside(outer: &str, rel: &str) -> bool {
    rel == outer
        || rel
            .strip_prefix(outer)
            .is_some_and(|rest| rest.starts_with('/'))
}

pub(super) fn rel_of(ns: &Path, path: &Path) -> Option<String> {
    let rel = path.strip_prefix(ns).ok()?;
    let parts: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    (!parts.is_empty()).then(|| parts.join("/"))
}

fn modified_nanos(meta: &fs::Metadata) -> u128 {
    meta.modified()
        .ok()
        .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos())
}

/// Whether a walk goes into a folder that holds a repository of its own, such as a run's worktree.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Nested {
    /// Into it: what it holds counts, as a worktree's size does.
    Walked,
    /// Past it: its files are that repository's, not records of the state folder.
    Skipped,
}

/// Every plain file and link under `path`, without following a link.
pub(super) fn walk(
    ns: &Path,
    path: &Path,
    files: &mut Vec<(String, u64, u128)>,
    links: &mut Vec<String>,
) {
    walk_with(ns, path, Nested::Walked, files, links);
}

/// Every plain file and link under `path`, without following a link; `nested` says whether a
/// folder below `path` that holds a repository of its own is walked.
pub(super) fn walk_with(
    ns: &Path,
    path: &Path,
    nested: Nested,
    files: &mut Vec<(String, u64, u128)>,
    links: &mut Vec<String>,
) {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return;
    };
    let rel = rel_of(ns, path).unwrap_or_default();
    if meta.file_type().is_symlink() {
        links.push(rel);
    } else if meta.is_file() {
        files.push((rel, meta.len(), modified_nanos(&meta)));
    } else if meta.is_dir() {
        let mut entries: Vec<PathBuf> = fs::read_dir(path)
            .map_or_default(|e| e.filter_map(Result::ok).map(|e| e.path()).collect());
        entries.sort();
        for entry in entries {
            let own_repository = entry.is_dir() && crate::git::holds_repository(&entry);
            if nested == Nested::Skipped && own_repository {
                continue;
            }
            walk_with(ns, &entry, nested, files, links);
        }
    }
}

fn age_from_epoch(then: i64) -> u64 {
    u64::try_from((crate::clock::epoch_now() - then).max(0) / DAY_SECONDS).unwrap_or(0)
}

fn mtime_age(path: &Path) -> Option<u64> {
    let secs = fs::symlink_metadata(path)
        .ok()?
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    Some(age_from_epoch(i64::try_from(secs).ok()?))
}

pub(super) fn measure(
    ns: &Path,
    path: PathBuf,
    category: Category,
    age: Option<(u64, AgeFrom)>,
    shift: Option<String>,
) -> Option<Unit> {
    let rel = rel_of(ns, &path)?;
    let (mut files, mut links) = (Vec::new(), Vec::new());
    walk(ns, &path, &mut files, &mut links);
    let age = age.or_else(|| mtime_age(&path).map(|d| (d, AgeFrom::Modified)));
    Some(Unit {
        bytes: files.iter().map(|f| f.1).sum(),
        fingerprint: rules::fingerprint(&files),
        rel,
        path,
        category,
        files,
        links,
        age,
        shift,
    })
}

/// The shifts that stay in the archive folder `dir` as layout 3 filed them, `<dir>/runs/<shift>/`.
pub(super) fn grouped_shifts(dir: &Path) -> Vec<PathBuf> {
    sorted_entries(&dir.join(LAYOUT_3_SHIFTS_FOLDER))
        .into_iter()
        .filter(|p| is_plain_folder(p))
        .collect()
}

/// Where a key resolves inside a filed shift folder, and inside each shift a group folder still
/// holds: the newest row of the layout that names a present path there, a shift's own record
/// directly in its folder, as it was live.
pub(super) fn filed_paths(site: &Site, dir: &Path, key: &str) -> Vec<PathBuf> {
    let mut homes = grouped_shifts(dir);
    homes.insert(0, dir.to_path_buf());
    paths_in(site, &homes, key)
}

/// The folders of a filed shift that keep records laid out as a shift's: its own, each shift a
/// group folder still holds, and each of their agents'.
fn record_homes(dir: &Path) -> Vec<PathBuf> {
    let mut homes = grouped_shifts(dir);
    homes.insert(0, dir.to_path_buf());
    let agents: Vec<PathBuf> = homes
        .iter()
        .flat_map(|home| {
            [AGENTS_FOLDER, LAYOUT_3_AGENTS_FOLDER].map(|name| sorted_entries(&home.join(name)))
        })
        .flatten()
        .filter(|p| is_plain_folder(p))
        .collect();
    homes.extend(agents);
    homes
}

/// Where a key resolves inside each of `homes`.
fn paths_in(site: &Site, homes: &[PathBuf], key: &str) -> Vec<PathBuf> {
    let mut rows: Vec<&nightshift_domain::layout::Row> = site
        .table()
        .rows()
        .iter()
        .filter(|r| r.key == key && r.kind.resolves())
        .collect();
    rows.sort_by_key(|r| std::cmp::Reverse(r.since));
    let inside: Vec<&str> = rows
        .iter()
        .map(|r| nightshift_domain::layout::shift_tail(&r.path).unwrap_or(&r.path))
        .filter(|p| !p.contains('*'))
        .collect();
    homes
        .iter()
        .filter_map(|shift| {
            inside
                .iter()
                .map(|p| shift.join(p))
                .find(|p| fs::symlink_metadata(p).is_ok())
        })
        .collect()
}

/// The age of a filed shift: its shift's recorded end, else the date its folder is named for, else
/// its last change.
fn shift_age(site: &Site, dir: &Path, name: &str) -> Option<(u64, AgeFrom)> {
    let ended = filed_paths(site, dir, "ended")
        .iter()
        .filter(|p| is_plain_file(p))
        .filter_map(|p| fs::read_to_string(p).ok())
        .filter_map(|t| {
            t.lines()
                .find_map(|l| l.strip_prefix("endedAt="))
                .and_then(|v| v.trim().parse::<i64>().ok())
        })
        .max();
    if let Some(at) = ended {
        return Some((age_from_epoch(at), AgeFrom::Ended));
    }
    nightshift_domain::shift_records::archive_date(name)
        .and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .and_then(|d| d.and_local_timezone(chrono::Local).earliest())
        .map(|d| (age_from_epoch(d.timestamp()), AgeFrom::Name))
}

/// Whether a file name ends with the extension `ext`, in any case.
pub(super) fn has_extension(name: &str, ext: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|x| x.eq_ignore_ascii_case(ext))
}

/// The file names of records that are indexes of others: every derived key's file, and the
/// history index. A link from one is listed, but never keeps what it points to.
pub(super) fn index_names(site: &Site) -> BTreeSet<String> {
    let mut out: BTreeSet<String> = [HISTORY_INDEX_FILE, LEGACY_HISTORY_INDEX_FILE, LOG_FILE]
        .map(str::to_owned)
        .into();
    let Ok(classes) = crate::lifecycle_table() else {
        return out;
    };
    for row in site.table().rows() {
        if row.kind == nightshift_domain::layout::RowKind::File
            && classes
                .get(&row.key)
                .is_some_and(|c| c.lifecycle == Lifecycle::Derived)
        {
            if let Some(name) = row.path.rsplit('/').next() {
                out.insert(name.to_owned());
            }
        }
    }
    out
}

/// What the archive root and the categories hold.
pub(super) struct Found {
    pub(super) units: Vec<Unit>,
    pub(super) skipped: Vec<Left>,
    /// The archive root under the state folder, when it resolves.
    pub(super) archive: Option<String>,
}

/// The runtime logs: historical files the host writes that the newest layout keeps outside any run.
fn runtime_logs(site: &Site, out: &mut Vec<Unit>) {
    let ns = site.state().root();
    let Ok(classes) = crate::lifecycle_table() else {
        return;
    };
    for class in classes.values() {
        let shared = site
            .table()
            .path_at(LAYOUT_VERSION, &class.key)
            .is_some_and(|p| !nightshift_domain::layout::is_per_shift(p));
        if class.lifecycle != Lifecycle::Historical || class.writer != Writer::Host || !shared {
            continue;
        }
        let Some(rel) = site.layout().relative(&class.key, "") else {
            continue;
        };
        let path = ns.join(&rel);
        if is_plain_file(&path) {
            out.extend(measure(ns, path, Category::RuntimeLogs, None, None));
        }
    }
}

pub(super) fn find(site: &Site) -> Found {
    let ns = site.state().root();
    let mut found = Found {
        units: Vec::new(),
        skipped: Vec::new(),
        archive: None,
    };
    runtime_logs(site, &mut found.units);
    let Some(root) = crate::archive::root(site) else {
        return found;
    };
    found.archive = rel_of(ns, &root);
    if !is_plain_folder(&root) {
        return found;
    }
    let indexes = index_names(site);
    let mut names: Vec<String> = fs::read_dir(&root).map_or_default(|e| {
        e.filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| !n.starts_with('.'))
            .collect()
    });
    names.sort_unstable_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
    for name in names {
        let dir = root.join(&name);
        let rel = rel_of(ns, &dir).unwrap_or_default();
        if name.chars().any(char::is_control) {
            found.skipped.push((
                rel,
                said!("unreadControl", "its name holds a control character"),
            ));
            continue;
        }
        let meta = fs::symlink_metadata(&dir);
        if meta.as_ref().is_ok_and(|m| m.file_type().is_symlink()) {
            found.skipped.push((
                rel,
                said!("unreadLink", "a link: retention never follows one"),
            ));
            continue;
        }
        if !is_plain_folder(&dir) {
            if !indexes.contains(&name) {
                found.skipped.push((
                    rel,
                    said!(
                        "unreadFile",
                        "a file, not a filed shift: retention leaves it to the owner"
                    ),
                ));
            }
            continue;
        }
        if name == HISTORY_SUBJECTS_FOLDER {
            history_detail(ns, &dir, &mut found.units);
            continue;
        }
        if !filed_name(&dir, &name) {
            found.skipped.push((
                rel,
                said!(
                    "unreadUnclaimed",
                    "its name is not one a shift is filed as, and no shift claimed it"
                ),
            ));
            continue;
        }
        let age = shift_age(site, &dir, &name);
        let Some(shift) = measure(ns, dir.clone(), Category::FiledShifts, age, None) else {
            continue;
        };
        let parts = parts_of(site, &dir, &shift, &indexes);
        found.units.push(shift);
        found.units.extend(parts);
    }
    found
}

fn history_detail(ns: &Path, dir: &Path, out: &mut Vec<Unit>) {
    let mut entries: Vec<PathBuf> =
        fs::read_dir(dir).map_or_default(|e| e.filter_map(Result::ok).map(|e| e.path()).collect());
    entries.sort();
    for path in entries.into_iter().filter(|p| is_plain_file(p)) {
        out.extend(measure(ns, path, Category::HistoryDetail, None, None));
    }
}

/// The evidence, the receipts and the logs inside one filed shift and its agents, each its own item,
/// as old as the shift.
pub(super) fn parts_of(
    site: &Site,
    dir: &Path,
    shift: &Unit,
    indexes: &BTreeSet<String>,
) -> Vec<Unit> {
    let ns = site.state().root();
    let homes = record_homes(dir);
    let mut found: Vec<(PathBuf, Category)> = Vec::new();
    for folder in paths_in(site, &homes, "receipts")
        .into_iter()
        .filter(|f| is_plain_folder(f))
    {
        found.extend(
            sorted_entries(&folder)
                .into_iter()
                .filter_map(|path| receipt_part(&path, indexes).map(|c| (path, c))),
        );
    }
    for (key, _) in RAW_LOGS {
        found.extend(
            paths_in(site, &homes, key)
                .into_iter()
                .filter(|log| is_plain_file(log) || is_plain_folder(log))
                .map(|log| (log, Category::RuntimeLogs)),
        );
    }
    for folder in paths_in(site, &homes, "evidence")
        .into_iter()
        .filter(|f| is_plain_folder(f))
    {
        found.extend(
            sorted_entries(&folder)
                .into_iter()
                .filter(|path| {
                    !path
                        .file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with('.'))
                })
                .map(|path| (path, Category::Evidence)),
        );
    }
    let mut out: Vec<Unit> = Vec::new();
    for (path, category) in found {
        if out.iter().any(|u| u.path == path) {
            continue;
        }
        out.extend(measure(
            ns,
            path,
            category,
            shift.age,
            Some(shift.rel.clone()),
        ));
    }
    out
}

/// The entries of `folder`, in path order.
fn sorted_entries(folder: &Path) -> Vec<PathBuf> {
    let mut e: Vec<PathBuf> = fs::read_dir(folder)
        .map_or_default(|e| e.filter_map(Result::ok).map(|e| e.path()).collect());
    e.sort();
    e
}

/// What an entry of a filed receipts folder is: an item's evidence, filed beside its receipt, or
/// a receipt; `None` for a hidden name, an index or anything else.
fn receipt_part(path: &Path, indexes: &BTreeSet<String>) -> Option<Category> {
    let name = path
        .file_name()
        .map_or_default(|n| n.to_string_lossy().into_owned());
    if name.starts_with('.') || indexes.contains(&name) {
        return None;
    }
    if is_plain_folder(path) {
        Some(Category::Evidence)
    } else {
        (is_plain_file(path) && has_extension(&name, "md")).then_some(Category::Receipts)
    }
}
