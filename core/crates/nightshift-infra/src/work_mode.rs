//! The work mode Setup offers for a project folder.

use std::fs;
use std::path::Path;

use crate::git;
use crate::paths::is_scratch;

/// How a project's shifts work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkMode {
    /// Commits in a Git repository.
    Repository,
    /// Files in a folder, with a receipt per item.
    Artifact,
}

impl WorkMode {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Repository => "repository",
            Self::Artifact => "artifact",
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

/// `repository` when `project` is a Git repository or holds one in an immediate child that is
/// neither hidden nor a link; otherwise `artifact`.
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
    let Ok(entries) = fs::read_dir(&project) else {
        return Ok(WorkMode::Artifact);
    };
    let found = entries
        .filter_map(Result::ok)
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .any(|e| git::toplevel(&e.path()).is_some());
    Ok(if found {
        WorkMode::Repository
    } else {
        WorkMode::Artifact
    })
}
