//! Folders left under the live shifts by a shift that is already filed, or by a runtime that never
//! named one. Whose a folder is comes from the identity it records and from what its files hold,
//! never from what it is called.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::layout::{shift_name_ok, SHIFTS_FOLDER, UNNAMED_SHIFT};
use nightshift_infra::shift_folder::{self, Filing, Pair};
use nightshift_infra::site::Site;
use nightshift_infra::state_dir::{is_plain_file, is_plain_folder};
use nightshift_infra::{archive, archive_journal, plans, records, work_target};

/// What a leftover folder is.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Kind {
    /// Part of the shift `id`, which is filed at `filed`.
    Filed { id: String, filed: PathBuf },
    /// Only runtime markers that nothing uses.
    Markers,
    /// Files that no filed shift claims.
    Unclaimed(Vec<String>),
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Leftover {
    /// The folder's name under the live shifts.
    pub run: String,
    pub dir: PathBuf,
    pub kind: Kind,
}

/// The folders directly under `dir`, in name order.
fn folders(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(dir).map_or_default(|e| {
        e.filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| is_plain_folder(p))
            .collect()
    });
    out.sort();
    out
}

/// The path of the per-shift `key` inside the shift folder `dir`.
fn inside(site: &Site, dir: &Path, key: &str) -> Option<PathBuf> {
    let rel = site
        .table()
        .path_at(nightshift_domain::layout::LAYOUT_VERSION, key)?;
    nightshift_domain::layout::shift_tail(rel).map(|tail| dir.join(tail))
}

/// The shift ids the folder records: the one that ended in it, the one its policy names and the one
/// it is claimed by.
fn ids(site: &Site, dir: &Path) -> Vec<String> {
    let ended = inside(site, dir, "ended").and_then(|f| records::field(&f, "shiftId"));
    let policy = inside(site, dir, "shift-policy").and_then(|f| work_target::shift_id_in(&f));
    let claim = fs::read_to_string(dir.join(shift_folder::CLAIM))
        .ok()
        .and_then(|t| t.lines().next().map(str::to_owned));
    [ended, policy, claim]
        .into_iter()
        .flatten()
        .filter(|id| !id.is_empty() && id != "unknown")
        .collect()
}

/// The filed shift the folder at `dir` is part of: the one with an id it records, else the one
/// made from the same plan.
fn filed_shift(site: &Site, dir: &Path) -> Option<(String, PathBuf)> {
    if let Some(found) = ids(site, dir)
        .into_iter()
        .find_map(|id| archive::folder_of(site, &id).map(|filed| (id, filed)))
    {
        return Some(found);
    }
    let plan = inside(site, dir, "shift-identity").and_then(|f| plans::identity_at(&f))?;
    folders(&archive::root(site)?)
        .into_iter()
        .find_map(|filed| {
            let same = inside(site, &filed, "shift-identity")
                .and_then(|f| plans::identity_at(&f))
                .is_some_and(|i| i.id == plan.id);
            let id = fs::read_to_string(filed.join(shift_folder::CLAIM)).ok()?;
            same.then(|| (id.lines().next().unwrap_or_default().to_owned(), filed))
        })
}

/// What the folder at `dir` is when it is a leftover; `None` for a live shift.
fn judge(site: &Site, dir: &Path) -> Result<Option<Kind>, String> {
    let there = |key: &str| inside(site, dir, key).is_some_and(|f| fs::symlink_metadata(f).is_ok());
    if there("armed") || shift_folder::at_work(site, dir).is_some() {
        return Ok(None);
    }
    let markers = shift_folder::markers(site, dir)?;
    let files: Vec<PathBuf> = shift_folder::entries(dir)
        .map_err(|e| format!("{} cannot be read: {e}", dir.display()))?
        .into_iter()
        .filter(|rel| !markers.iter().any(|m| dir.join(rel).starts_with(m)))
        .collect();
    let listed = there("punch-list");
    let Some((id, group)) = filed_shift(site, dir) else {
        return Ok(match (listed, files.is_empty()) {
            (true, _) => None,
            (false, true) => Some(Kind::Markers),
            (false, false) => Some(Kind::Unclaimed(shown(&files))),
        });
    };
    let filing = Filing {
        site,
        live: dir,
        filed: &group,
        id: &id,
    };
    // A shift filed in part keeps its list and its open work live: only one whose every record is
    // filed is a copy left behind.
    if listed && files.iter().any(|rel| filing.pair(rel) != Pair::Same) {
        return Ok(None);
    }
    Ok(Some(Kind::Filed { id, filed: group }))
}

pub(super) fn shown(files: &[PathBuf]) -> Vec<String> {
    files
        .iter()
        .map(|f| f.to_string_lossy().replace('\\', "/"))
        .collect()
}

/// Every leftover folder of the workspace, or the one called `named`.
///
/// # Errors
/// A folder or the lifecycle table cannot be read.
pub(super) fn find(site: &Site, named: &str) -> Result<Vec<Leftover>, String> {
    let mut out = Vec::new();
    for dir in folders(&site.state().root().join(SHIFTS_FOLDER)) {
        let run = dir
            .file_name()
            .map_or_default(|n| n.to_string_lossy().into_owned());
        let asked = named.is_empty() || named == run;
        if !asked
            || !(shift_name_ok(&run) || run == UNNAMED_SHIFT)
            || archive_journal::file(site, &run).is_some_and(|f| is_plain_file(&f))
        {
            continue;
        }
        if let Some(kind) = judge(site, &dir)? {
            out.push(Leftover { run, dir, kind });
        }
    }
    Ok(out)
}
