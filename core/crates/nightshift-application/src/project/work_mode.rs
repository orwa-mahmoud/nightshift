//! The work mode Setup offers for a project folder.

use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use crate::checkout::git;
use crate::checkout::repositories;
use crate::project::paths::is_scratch;

/// How a project's shifts work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkMode {
    /// Commits in a Git repository.
    Repository,
    /// Files in a folder, with a receipt per item.
    Artifact,
    /// Commits in several independent Git repositories the workspace folder holds.
    Workspace,
}

impl WorkMode {
    pub const ALL: [Self; 3] = [Self::Repository, Self::Artifact, Self::Workspace];

    /// The mode `word` names.
    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.as_str() == word)
    }

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Repository => "repository",
            Self::Artifact => "artifact",
            Self::Workspace => "workspace",
        }
    }
}

/// Why no mode can be offered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProposeError {
    /// The folder cannot be opened.
    Unreadable,
    /// The folder is a disposable scratch path.
    Scratch,
    /// The folder is or holds this repository, and Git does not work in it, for the reason it gave.
    Refused(PathBuf, String),
}

/// `repository` when `project` is a Git repository or one is found among its children, `workspace`
/// when several independent ones are, otherwise `artifact`.
///
/// # Errors
/// A scratch path, a folder that cannot be opened, or a repository Git does not work in.
pub fn propose(project: &Path) -> Result<WorkMode, ProposeError> {
    if is_scratch(project) {
        return Err(ProposeError::Scratch);
    }
    let project = crate::system::fs::resolved(project).map_err(|_| ProposeError::Unreadable)?;
    if !project.holds_folder() {
        return Err(ProposeError::Unreadable);
    }
    if is_scratch(&project) {
        return Err(ProposeError::Scratch);
    }
    if git::toplevel(&project).is_some() {
        return Ok(WorkMode::Repository);
    }
    match repositories::offered(&project).len() {
        0 => match repositories::refused(&project) {
            Some((at, why)) => Err(ProposeError::Refused(at, why)),
            None => Ok(WorkMode::Artifact),
        },
        1 => Ok(WorkMode::Repository),
        _ => Ok(WorkMode::Workspace),
    }
}
