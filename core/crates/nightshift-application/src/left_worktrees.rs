//! The worktrees a project's shifts left: which of them can go because their work is merged, why each
//! other one stays, and taking one away when the owner chooses it.

use std::path::{Path, PathBuf};

use nightshift_domain::shift_records::ShiftState;
use nightshift_domain::worktree_keep::Keep;
use nightshift_infra::records::field;
use nightshift_infra::site::Site;
use nightshift_infra::worktree_build::Cleared;
use nightshift_infra::worktree_cleanup::{self as cleanup, Fate, Swept, When};
use nightshift_infra::worktree_release::{self, Released};
use nightshift_infra::{checkouts, project_disk, worktree_aside};

use crate::app::shifts::{self, Role, Shift};

/// One worktree that is still there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Left {
    pub path: PathBuf,
    pub branch: String,
    /// The title of the shift it was made for.
    pub shift: String,
    /// Why it stays, by the contract's word, with the files it stays for; `None` when its work is
    /// merged and nothing in it would be lost.
    pub stays: Option<(&'static str, Vec<String>)>,
}

fn stays(why: &Keep) -> (&'static str, Vec<String>) {
    (why.key(), why.files().to_vec())
}

/// The records of the worktrees that follow the shift's own rules: its own, once it is done, and
/// every one of a filed shift.
fn settled_records(shift: &Shift) -> Vec<PathBuf> {
    let done = shift.archive.is_some() || shift.state == ShiftState::Ended;
    if !done {
        return Vec::new();
    }
    let runtime = |dir: &Path| dir.join(nightshift_domain::layout::RUNTIME_FOLDER);
    let mut out = checkouts::records_in(&runtime(&shift.dir));
    if shift.archive.is_some() {
        let agents = shift.dir.join(nightshift_domain::layout::AGENTS_FOLDER);
        let mut dirs: Vec<PathBuf> = std::fs::read_dir(agents)
            .into_iter()
            .flatten()
            .filter_map(|e| Some(e.ok()?.path()))
            .filter(|p| p.is_dir())
            .collect();
        dirs.sort();
        out.extend(
            dirs.iter()
                .flat_map(|dir| checkouts::records_in(&runtime(dir))),
        );
    }
    out
}

/// Whether the folder the record names is there, under its own name or the one a removal that was
/// cut short gave it.
fn is_there(record: &Path) -> Option<PathBuf> {
    let path = PathBuf::from(field(record, "path")?);
    worktree_aside::place(record, &path)
        .is_dir()
        .then_some(path)
}

fn coordinators(project: &Path) -> Result<Vec<Shift>, String> {
    Ok(shifts::all(project)
        .map_err(|e| format!("the shifts of {} cannot be read: {e:?}", project.display()))?
        .into_iter()
        .filter(|s| s.role == Role::Shift)
        .collect())
}

fn site_of(project: &Path, shift: &Shift) -> Result<Site, String> {
    Site::open(project, None)
        .map(|s| s.for_shift(&shift.live_name))
        .map_err(|e| format!("the records of {} cannot be read: {e}", project.display()))
}

/// Every worktree the project's shifts have, as each stands now. Changes nothing.
///
/// # Errors
/// The shifts cannot be read.
pub fn all(project: &Path) -> Result<Vec<Left>, String> {
    let mut out = Vec::new();
    for shift in coordinators(project)? {
        let mut add = |path: PathBuf, branch: String, stays| {
            out.push(Left {
                path,
                branch,
                shift: shift.title.clone(),
                stays,
            });
        };
        if shift.archive.is_none() {
            let Swept::Looked(looked) = cleanup::sweep(&site_of(project, &shift)?, When::Offered)?
            else {
                continue;
            };
            for one in looked {
                let why = match &one.fate {
                    Fate::Removed => None,
                    Fate::Gone => continue,
                    Fate::Kept(why) => Some(stays(why)),
                    Fate::Failed(_) | Fate::Unread(_) => Some(("unknown", Vec::new())),
                };
                add(one.path, one.branch, why);
            }
        }
        for record in settled_records(&shift) {
            let Some(path) = is_there(&record) else {
                continue;
            };
            let why = worktree_release::may_go(project, &record)
                .err()
                .map(|why| stays(&why));
            add(path, field(&record, "branch").unwrap_or_default(), why);
        }
    }
    Ok(out)
}

/// Take away the worktree at `path`, which the owner chose: what the report says of it, and whether
/// it is gone. Its branch stays.
///
/// # Errors
/// No shift of the project has it, or it could not be looked at.
pub fn remove(project: &Path, path: &Path) -> Result<(bool, String), String> {
    for shift in coordinators(project)? {
        if shift.archive.is_none() {
            if let Some(one) = cleanup::take_one(&site_of(project, &shift)?, path)? {
                let gone = matches!(one.fate, Fate::Removed | Fate::Gone);
                return Ok((gone, one.to_string()));
            }
        }
        let record = settled_records(&shift)
            .into_iter()
            .find(|r| field(r, "path").is_some_and(|p| Path::new(&p) == path));
        if let Some(record) = record {
            return Ok(match worktree_release::release(project, &record, "shift") {
                Released::Removed(line) => (true, line),
                Released::Kept(line) => (false, line),
                Released::Untouched => (
                    false,
                    format!("{} is no worktree, so it stays", path.display()),
                ),
            });
        }
    }
    Err(format!(
        "no shift of this project has the worktree {}",
        path.display()
    ))
}

/// Whether `shift` is the one whose folder, live or filed, has the name `folder`.
#[must_use]
pub fn is_named(shift: &Shift, folder: &str) -> bool {
    shift.role == Role::Shift
        && shift
            .archive
            .as_deref()
            .map_or(shift.live_name == folder, |filed| filed == folder)
}

/// Clear the build output of the worktree at `path`, which the owner chose: what a build or an
/// install makes again. The worktree stays, with every report, result and piece of evidence in it.
/// While its shift is at work nothing is removed.
///
/// # Errors
/// Why nothing was removed, or no shift of the project has the worktree.
pub fn clear_build(project: &Path, path: &Path) -> Result<Result<Cleared, Keep>, String> {
    let site = Site::open(project, None)
        .map_err(|e| format!("the records of {} cannot be read: {e}", project.display()))?;
    let tree = project_disk::named_worktrees(&site)
        .map_err(|e| format!("the worktrees of {} cannot be read: {e}", project.display()))?
        .into_iter()
        .find(|tree| tree.shown == path)
        .ok_or_else(|| {
            format!(
                "no shift of this project has the worktree {}",
                path.display()
            )
        })?;
    let at_work = coordinators(project)?.into_iter().find(|shift| {
        is_named(shift, &tree.shift) && shift.archive.is_none() && shift.state == ShiftState::Armed
    });
    if let Some(shift) = at_work {
        let who = format!("the shift \"{}\", which is at work", shift.title);
        return Ok(Err(Keep::InUse(vec![who])));
    }
    let done = worktree_release::clear_build(project, &tree.record);
    if done.is_ok() {
        project_disk::outdate(&site)
            .map_err(|e| format!("the project's size could not be marked out of date: {e}"))?;
    }
    Ok(done)
}
