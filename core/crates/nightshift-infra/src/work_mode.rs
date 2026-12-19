//! The work mode Setup offers for a project folder.

use std::path::Path;

use crate::git;
use crate::paths::is_scratch;
use crate::repositories;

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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProposeError {
    /// The folder cannot be opened.
    Unreadable,
    /// The folder is a disposable scratch path.
    Scratch,
}

/// `repository` when `project` is a Git repository or one is found among its children, `workspace`
/// when several independent ones are, otherwise `artifact`.
///
/// # Errors
/// A scratch path, or a folder that cannot be opened.
pub fn propose(project: &Path) -> Result<WorkMode, ProposeError> {
    if is_scratch(project) {
        return Err(ProposeError::Scratch);
    }
    let project = crate::paths::resolved(project).map_err(|_| ProposeError::Unreadable)?;
    if !project.is_dir() {
        return Err(ProposeError::Unreadable);
    }
    if is_scratch(&project) {
        return Err(ProposeError::Scratch);
    }
    if git::toplevel(&project).is_some() {
        return Ok(WorkMode::Repository);
    }
    Ok(match repositories::offered(&project).len() {
        0 => WorkMode::Artifact,
        1 => WorkMode::Repository,
        _ => WorkMode::Workspace,
    })
}
