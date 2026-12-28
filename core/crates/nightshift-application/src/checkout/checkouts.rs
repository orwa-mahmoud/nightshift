//! The checkouts a shift or one of its agents works in, one for each repository: the worktrees its
//! own records name, else the repositories its owner chose, in place. A project with one repository
//! keeps one record, `shift-worktree`; a workspace keeps one for each repository, under its name.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use crate::checkout::git;
use crate::checkout::repositories;
use crate::checkout::work_target::{self, Worktree};
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::project::work_mode::WorkMode;

/// One repository's checkout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checkout {
    /// The repository's name in a workspace; empty for a project's only one.
    pub repository: String,
    pub worktree: Worktree,
}

/// The field of a worktree's record that holds its commit at the shift's last tick.
const TICKED: &str = "ticked";

impl Checkout {
    /// The commit the worktree stood on at the shift's last tick, or where it began.
    #[must_use]
    pub fn ticked(&self) -> String {
        crate::record::records::field(self.worktree.record(), TICKED)
            .unwrap_or_else(|| self.worktree.base.clone())
    }
}

/// Keep the commit each of a workspace's worktrees stands on, as an item is ticked.
///
/// # Errors
/// A record could not be written.
pub fn tick(site: &Site) -> std::io::Result<()> {
    for c in recorded(site).unwrap_or_default() {
        if c.repository.is_empty() {
            continue;
        }
        if let Some(head) = git::head(&c.worktree.path) {
            crate::record::records::set(c.worktree.record(), TICKED, &head)?;
        }
    }
    Ok(())
}

/// The record of the worktree in `repository`; the only one's when that is empty.
#[must_use]
pub fn record(site: &Site, repository: &str) -> Option<PathBuf> {
    if repository.is_empty() {
        site.path(ONLY)
    } else {
        site.path(BY_REPOSITORY).map(|dir| dir.join(repository))
    }
}

/// The folder of the records by repository, and the record of a project's only one, as both are
/// called in a runtime folder.
const BY_REPOSITORY: &str = "repository-worktrees";
pub const ONLY: &str = "shift-worktree";

/// Every worktree record in the runtime folder `runtime`, of a shift or an agent.
#[must_use]
pub fn records_in(runtime: &Path) -> Vec<PathBuf> {
    let mut all = vec![runtime.join(ONLY)];
    all.extend(records_of(&runtime.join(BY_REPOSITORY)));
    all.retain(|record| is_plain_file(record));
    all
}

/// The records in the folder `dir`, one for each worktree.
#[must_use]
pub fn records_of(dir: &Path) -> Vec<PathBuf> {
    named(dir).into_iter().map(|(_, record)| record).collect()
}

/// The records in the folder `dir`, each with the name of its repository.
fn named(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut out: Vec<(String, PathBuf)> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|e| is_plain_file(&e.path()))
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .filter(|(name, _)| nightshift_domain::repositories::is_name(name))
        .collect();
    out.sort();
    out
}

/// Every worktree record of the site's shift or agent, with the name of its repository.
#[must_use]
pub fn records(site: &Site) -> Vec<(String, PathBuf)> {
    let mut out = site.path(BY_REPOSITORY).map_or_default(|dir| named(&dir));
    if let Some(only) = site.path(ONLY).filter(|p| p.is_named()) {
        out.insert(0, (String::new(), only));
    }
    out
}

/// Each worktree the records name, or why its record cannot be used. A shift's own records are
/// followed only while they are the current shift's; an agent's are its own whichever shift id
/// they carry.
#[must_use]
pub fn each(site: &Site) -> Vec<(String, Result<Worktree, String>)> {
    let agent = site
        .selected_shift()
        .is_some_and(|s| site.layout().agent_field(&s, "item").is_some());
    records(site)
        .into_iter()
        .filter_map(|(name, file)| {
            match Worktree::read(&file).and_then(|w| match w {
                Some(w) if agent || work_target::is_current(site, &w.shift) => {
                    w.on_branch().map(Some)
                }
                _ => Ok(None),
            }) {
                Ok(None) => None,
                Ok(Some(w)) => Some((name, Ok(w))),
                Err(why) => Some((name, Err(why))),
            }
        })
        .collect()
}

/// The worktrees on record, every record sound.
///
/// # Errors
/// A record names no folder or no branch.
pub fn recorded(site: &Site) -> Result<Vec<Checkout>, String> {
    each(site)
        .into_iter()
        .map(|(repository, read)| {
            read.map(|worktree| Checkout {
                repository,
                worktree,
            })
        })
        .collect()
}

/// Where the shift works: its worktrees, else the repositories its owner chose, in place.
///
/// # Errors
/// A record cannot be used, or the repositories cannot be found.
pub fn worked(site: &Site) -> Result<Vec<Checkout>, String> {
    let own = recorded(site)?;
    if !own.is_empty() {
        return Ok(own);
    }
    if work_target::work_mode(site) == Some(WorkMode::Workspace) {
        return Ok(repositories::selected(site)
            .map_err(|why| why.join("; "))?
            .into_iter()
            .map(|r| in_place(r.name, &site.workspace().join(r.path)))
            .collect());
    }
    work_target::owner_work_target(site)
        .map(|dir| vec![in_place(String::new(), &dir)])
        .map_err(|_| {
            format!(
                "the work target of {} cannot be found; run Setup to record it again",
                site.workspace().display()
            )
        })
}

fn in_place(repository: String, dir: &Path) -> Checkout {
    Checkout {
        repository,
        worktree: Worktree::in_place(dir, git::branch(dir).unwrap_or_default()),
    }
}

/// The one folder that holds all of `paths`, each by itself: the only path, or the folder they
/// share.
#[must_use]
pub fn holding(repository: &str, paths: &[&Path]) -> Option<PathBuf> {
    let first = *paths.first()?;
    if repository.is_empty() {
        return Some(first.to_path_buf());
    }
    let up = first.parent()?;
    paths
        .iter()
        .all(|p| p.parent() == Some(up))
        .then(|| up.to_path_buf())
}

/// The folder a workspace's shift or agent works from: the one that holds its worktrees, while it
/// is there.
#[must_use]
pub fn folder(site: &Site) -> Option<PathBuf> {
    let own = recorded(site).ok()?;
    let paths: Vec<&Path> = own.iter().map(|c| c.worktree.path.as_path()).collect();
    holding(own.first()?.repository.as_str(), &paths).filter(|dir| dir.holds_folder())
}

/// Remove the folder that held a workspace's worktrees once none is left in it: the link that leads
/// back to the workspace goes, and then the folder when it is empty.
pub fn clear_folder(folder: &Path) {
    let entries = |dir: &Path| fs::read_dir(dir).map_or(0, Iterator::count);
    let link = folder.join(crate::project::workspace::LINK_FILE);
    let only_link = entries(folder) == 1 && is_plain_file(&link);
    if folder.join(git::GIT_FOLDER).is_there() || entries(folder) > 0 && !only_link {
        return;
    }
    let gone = if only_link {
        fs::remove_file(&link).and_then(|()| fs::remove_dir(folder))
    } else {
        fs::remove_dir(folder)
    };
    if let Err(e) = gone {
        eprintln!("ns: {} was not removed: {e}", folder.display());
    }
}
