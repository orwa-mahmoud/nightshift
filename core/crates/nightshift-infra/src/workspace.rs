//! The two folders of a project: its workspace, the folder it is worked from, and the folder that
//! holds its Nightshift records. Every reader and writer asks this module which they are. Without a
//! link file the project is its own workspace and keeps its records in the default folder.
//! A link names either another workspace, whose records the project then uses, or the records folder
//! itself, under any name and in any place.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::layout::{STATE_FOLDER, STATE_VERSION_FILE};

use crate::paths::{resolved, shown};
use crate::state_dir::is_plain_file;

/// The file a project uses to point at a workspace or a records folder elsewhere.
pub use nightshift_domain::layout::LINK_FILE;

/// Why a workspace could not be resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceError {
    /// The project folder itself cannot be opened.
    Project(PathBuf),
    /// The link is not one absolute path to a workspace or a records folder.
    Link(PathBuf),
}

impl std::fmt::Display for WorkspaceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Project(p) => write!(f, "cannot open the project folder {}", p.display()),
            Self::Link(p) => write!(f, "invalid {}", p.display()),
        }
    }
}

impl std::error::Error for WorkspaceError {}

/// A project's two folders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folders {
    /// The folder the project is worked from.
    pub workspace: PathBuf,
    /// The folder that holds its records; it may not be there yet.
    pub records: PathBuf,
}

/// What a link names.
enum Linked {
    Workspace(PathBuf),
    Records(PathBuf),
}

/// Whether `folder` holds the marker every records folder has.
fn holds_records(folder: &Path) -> bool {
    is_plain_file(&folder.join(STATE_VERSION_FILE))
}

/// The one absolute path the link in `folder` names, resolved; `None` when `folder` has no link.
fn link_target(folder: &Path) -> Result<Option<PathBuf>, WorkspaceError> {
    let link = folder.join(LINK_FILE);
    if fs::symlink_metadata(&link).is_err() {
        return Ok(None);
    }
    let bad = || WorkspaceError::Link(link.clone());
    if !is_plain_file(&link) {
        return Err(bad());
    }
    let text = fs::read_to_string(&link).map_err(|_| bad())?;
    let lines: Vec<&str> = text.lines().collect();
    let [target] = lines.as_slice() else {
        return Err(bad());
    };
    let target = Path::new(target);
    if target.as_os_str().is_empty() || !target.is_absolute() {
        return Err(bad());
    }
    resolved(target).map(Some).map_err(|_| bad())
}

/// What the link in `folder` names; `None` when it has none. A folder that holds the default records
/// folder is a workspace, and so is one whose own link names a records folder.
fn linked(folder: &Path) -> Result<Option<Linked>, WorkspaceError> {
    let Some(target) = link_target(folder)? else {
        return Ok(None);
    };
    if target.join(STATE_FOLDER).is_dir() {
        return Ok(Some(Linked::Workspace(target)));
    }
    if holds_records(&target) {
        return Ok(Some(Linked::Records(target)));
    }
    match link_target(&target) {
        Ok(Some(records)) if holds_records(&records) => Ok(Some(Linked::Workspace(target))),
        _ => Err(WorkspaceError::Link(folder.join(LINK_FILE))),
    }
}

/// The two folders of `project`. Nothing is guessed.
///
/// # Errors
/// A project that cannot be opened, or a link that is not exactly one line naming a workspace or a
/// records folder.
pub fn folders(project: &Path) -> Result<Folders, WorkspaceError> {
    let own = resolved(project).map_err(|_| WorkspaceError::Project(project.to_path_buf()))?;
    Ok(match linked(project)? {
        None => Folders {
            records: own.join(STATE_FOLDER),
            workspace: own,
        },
        Some(Linked::Records(records)) => Folders {
            workspace: own,
            records,
        },
        Some(Linked::Workspace(workspace)) => Folders {
            records: records_folder(&workspace),
            workspace,
        },
    })
}

/// The workspace of `project`: the first of its [`folders`].
///
/// # Errors
/// As [`folders`].
pub fn workspace_root(project: &Path) -> Result<PathBuf, WorkspaceError> {
    folders(project).map(|f| f.workspace)
}

/// The folder that holds the records of the workspace `workspace`, there or not. A link that names
/// another workspace, or nothing that can be used, does not change it: [`folders`] follows the
/// first and refuses the second.
#[must_use]
pub fn records_folder(workspace: &Path) -> PathBuf {
    match linked(workspace) {
        Ok(Some(Linked::Records(records))) => records,
        _ => workspace.join(STATE_FOLDER),
    }
}

/// The records folder of `workspace` as a message names it: from the workspace, with `/` between its
/// folders, or in full when it is outside or the workspace itself.
#[must_use]
pub fn records_name(workspace: &Path) -> String {
    name_from(workspace, &records_folder(workspace))
}

/// `records` as a message names it from `workspace`; in full also for a workspace that is its own
/// records folder.
pub(crate) fn name_from(workspace: &Path, records: &Path) -> String {
    let below = |folder: &Path| {
        let rel = records.strip_prefix(folder).ok()?;
        let rel = rel.to_string_lossy().replace('\\', "/");
        (!rel.is_empty()).then_some(rel)
    };
    below(workspace)
        .or_else(|| below(&resolved(workspace).ok()?))
        .unwrap_or_else(|| shown(records))
}

/// The workspace whose records hold `path`; `None` when `path` is in no records folder.
///
/// A folder of the default name belongs to the folder it is in. Any other is known by the link of a
/// folder above it, or by a project of the person's own list that keeps its records there.
#[must_use]
pub fn owner_of(path: &Path) -> Option<PathBuf> {
    let at = resolved(path).ok()?;
    at.ancestors()
        .find_map(|folder| {
            let default = folder.file_name().is_some_and(|n| n == STATE_FOLDER)
                && !folder.join(STATE_FOLDER).is_dir();
            if default {
                return folder.parent().map(Path::to_path_buf);
            }
            keeps(folder, &at).then(|| folder.to_path_buf())
        })
        .or_else(|| listed_owner(&at))
}

/// The workspace that keeps its records in `folder`; `None` when none does.
#[must_use]
pub fn keeper_of(folder: &Path) -> Option<PathBuf> {
    let beside = folder
        .parent()
        .filter(|workspace| records_folder(workspace) == folder);
    if let Some(workspace) = beside {
        return Some(workspace.to_path_buf());
    }
    let at = resolved(folder).ok()?;
    owner_of(&at).filter(|workspace| records_folder(workspace) == at)
}

/// The project `path` belongs to: the workspace whose records hold it, else `path` itself.
#[must_use]
pub fn project_of(path: &Path) -> PathBuf {
    owner_of(path)
        .or_else(|| resolved(path).ok())
        .unwrap_or_else(|| path.to_path_buf())
}

/// Whether the link of `folder` names a records folder that holds `at`.
fn keeps(folder: &Path, at: &Path) -> bool {
    matches!(linked(folder), Ok(Some(Linked::Records(records))) if at.starts_with(records))
}

/// The project of the person's own list whose records, kept outside it, hold `at`.
fn listed_owner(at: &Path) -> Option<PathBuf> {
    // Without a folder of their own the person has no list.
    crate::projects::paths()
        .ok()?
        .into_iter()
        .map(PathBuf::from)
        .find(|project| keeps(project, at))
}

/// What a command says about a link it cannot follow.
#[must_use]
pub fn invalid_link() -> String {
    format!("invalid {LINK_FILE} — Nightshift will not guess a workspace")
}

/// What a hook says about a link it cannot follow.
#[must_use]
pub fn link_to_repair() -> String {
    format!("{LINK_FILE} is invalid. Open the correct project task or repair the explicit link to an absolute workspace containing {STATE_FOLDER}/.")
}

/// What a command says when `workspace` has no records folder.
#[must_use]
pub fn no_records(workspace: &Path) -> String {
    format!("no {}/ at {}", records_name(workspace), workspace.display())
}

/// What to do when a record in `workspace` could not be written.
#[must_use]
pub fn check_writable(workspace: &Path) -> String {
    format!("check that {}/ is writable", records_name(workspace))
}
