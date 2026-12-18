//! Which folder holds a project's `.nightshift/`: the project itself, or the workspace its
//! `.nightshift-link` names.

use std::fs;
use std::path::{Path, PathBuf};

use crate::state_dir::is_plain_file;

/// The file a project uses to point at a workspace elsewhere.
pub use nightshift_domain::layout::LINK_FILE;

/// Why a workspace could not be resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceError {
    /// The project folder itself cannot be opened.
    Project(PathBuf),
    /// The link is not one absolute path to a folder that holds `.nightshift/`.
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

/// The workspace a project works in: the project when it has no link; otherwise the one absolute
/// path its link names, when that folder holds `.nightshift/`. Nothing is guessed.
///
/// # Errors
/// A project that cannot be opened, or a link that is not exactly one line naming such a folder.
pub fn workspace_root(project: &Path) -> Result<PathBuf, WorkspaceError> {
    let canonical = crate::paths::resolved(project)
        .map_err(|_| WorkspaceError::Project(project.to_path_buf()))?;
    let link = project.join(LINK_FILE);
    if fs::symlink_metadata(&link).is_err() {
        return Ok(canonical);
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
    let resolved = crate::paths::resolved(target).map_err(|_| bad())?;
    if !resolved
        .join(nightshift_domain::layout::STATE_FOLDER)
        .is_dir()
    {
        return Err(bad());
    }
    Ok(resolved)
}
