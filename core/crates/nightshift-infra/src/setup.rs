//! The writes that set a workspace up: its state folder, its layout marker, its work mode and work
//! target, and the link a work target keeps back to the workspace.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::layout::LAYOUT_VERSION;
use nightshift_domain::repositories::{record_line, Repository};

use crate::git;
use crate::paths::is_scratch;
use crate::repositories::{self, Chosen};
use crate::site::Site;
use crate::work_mode::WorkMode;
use crate::work_target::work_target;
use crate::workspace::{workspace_root, LINK_FILE};
use crate::write;

fn invalid(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

/// Write the layout marker `state-version`.
///
/// # Errors
/// No state folder, a link at the marker, or the write failing.
pub fn write_state_version(site: &Site, version: u32) -> io::Result<()> {
    if !site.state().root().is_dir() {
        return Err(invalid(format!(
            "{} is not a folder",
            site.state().root().display()
        )));
    }
    let marker = site
        .path("state-version")
        .ok_or_else(|| invalid("no state-version key".into()))?;
    write::replace(&marker, &format!("{version}\n"))
}

/// Create `.nightshift/` with the current layout marker, when it does not exist yet.
///
/// # Errors
/// The folder or marker cannot be written.
pub fn ensure_state_dir(site: &Site) -> io::Result<()> {
    if site.state().root().is_dir() {
        return Ok(());
    }
    fs::create_dir_all(site.state().root())?;
    write_state_version(site, LAYOUT_VERSION)
}

fn record(site: &Site, key: &str, text: &str) -> io::Result<()> {
    ensure_state_dir(site)?;
    let path = site
        .path(key)
        .ok_or_else(|| invalid(format!("no {key} key")))?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    write::replace(&path, text)
}

/// Record the work mode.
///
/// # Errors
/// The record cannot be written.
pub fn record_work_mode(site: &Site, mode: WorkMode) -> io::Result<()> {
    record(site, "work-mode", &format!("{}\n", mode.as_str()))
}

/// Point `host` at the workspace `target` with a `.nightshift-link`, and keep the link out of Git
/// through the repository's `info/exclude`, shared by its linked worktrees.
///
/// # Errors
/// A relative target, a target without `.nightshift/`, a scratch path, or a write failing.
pub fn record_workspace_link(host: &Path, target: &Path) -> io::Result<()> {
    let host = crate::paths::resolved(host)?;
    if !target.is_absolute() {
        return Err(invalid(format!(
            "{} is not an absolute path",
            target.display()
        )));
    }
    let canonical = crate::paths::resolved(target)?;
    if !canonical
        .join(nightshift_domain::layout::STATE_FOLDER)
        .is_dir()
    {
        return Err(invalid(format!(
            "{} holds no .nightshift/",
            canonical.display()
        )));
    }
    if is_scratch(&host) || is_scratch(&canonical) {
        return Err(invalid(
            "a scratch path cannot hold a workspace link".into(),
        ));
    }
    write::replace(&host.join(LINK_FILE), &format!("{}\n", canonical.display()))?;
    if let Some(common) = git::common_dir(&host) {
        let exclude = common.join("info").join("exclude");
        if let Some(parent) = exclude.parent() {
            fs::create_dir_all(parent)?;
        }
        let present = fs::read_to_string(&exclude)
            .is_ok_and(|text| text.lines().any(|line| line == LINK_FILE));
        if !present {
            use std::io::Write as _;
            let mut file = fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&exclude)?;
            writeln!(file, "{LINK_FILE}")?;
        }
    }
    Ok(())
}

/// Point the work target at this workspace, so a revival started there finds `.nightshift/`.
///
/// # Errors
/// A work target that is not a folder, or the link failing.
pub fn ensure_work_target_link(site: &Site) -> io::Result<()> {
    let ws = crate::paths::resolved(site.workspace())?;
    let Ok(target) = work_target(site) else {
        return Ok(());
    };
    if target == ws {
        return Ok(());
    }
    if !target.is_dir() {
        return Err(invalid(format!("{} is not a folder", target.display())));
    }
    if workspace_root(&target).is_ok_and(|existing| existing == ws) {
        return Ok(());
    }
    record_workspace_link(&target, &ws)
}

/// Why a work target could not be recorded.
#[derive(Debug)]
pub enum RecordError {
    /// A disposable scratch path.
    Scratch,
    /// Not a repository (or, in artifact mode, not a folder), or a write failed.
    Unusable(Option<io::Error>),
    /// What is wrong with the repositories chosen for a workspace, in words a person reads.
    Repositories(Vec<String>),
}

/// Record the repositories `chosen` in the workspace folder as what its shifts work on, and
/// `workspace` as the work mode. The record's first line is the folder itself, relative to it, so
/// a workspace moved whole keeps its choice.
///
/// # Errors
/// A scratch path, a folder that lies in a repository itself, a choice that cannot be worked on, or
/// a write failing.
pub fn record_workspace(site: &Site, chosen: &[Chosen]) -> Result<Vec<Repository>, RecordError> {
    let fail = |e| RecordError::Unusable(Some(e));
    let folder = crate::paths::resolved(site.workspace()).map_err(fail)?;
    if is_scratch(&folder) {
        return Err(RecordError::Scratch);
    }
    let repositories = repositories::choose(&folder, chosen).map_err(RecordError::Repositories)?;
    let mut text = String::from(".\n");
    for repository in &repositories {
        text.push_str(&record_line(repository));
        text.push('\n');
    }
    ensure_state_dir(site).map_err(fail)?;
    record_work_mode(site, WorkMode::Workspace).map_err(fail)?;
    record(site, "work-target", &text).map_err(fail)?;
    Ok(repositories)
}

/// Record `target` as the work target and `mode` as the work mode, then link the target back. A
/// workspace is recorded by [`record_workspace`], which takes its repositories.
///
/// # Errors
/// A scratch path, a target that does not fit the mode, or a write failing.
pub fn record_work_target(
    site: &Site,
    target: &Path,
    mode: WorkMode,
) -> Result<PathBuf, RecordError> {
    if is_scratch(target) {
        return Err(RecordError::Scratch);
    }
    let top = match mode {
        WorkMode::Artifact => {
            let top = crate::paths::resolved(target).map_err(|_| RecordError::Unusable(None))?;
            if !top.is_dir() {
                return Err(RecordError::Unusable(None));
            }
            top
        }
        WorkMode::Repository => git::toplevel(target).ok_or(RecordError::Unusable(None))?,
        WorkMode::Workspace => return Err(RecordError::Unusable(None)),
    };
    if is_scratch(&top) {
        return Err(RecordError::Scratch);
    }
    let fail = |e| RecordError::Unusable(Some(e));
    ensure_state_dir(site).map_err(fail)?;
    record_work_mode(site, mode).map_err(fail)?;
    record(site, "work-target", &format!("{}\n", top.display())).map_err(fail)?;
    ensure_work_target_link(site).map_err(fail)?;
    Ok(top)
}
