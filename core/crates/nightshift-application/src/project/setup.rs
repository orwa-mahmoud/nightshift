//! The writes that set a workspace up: its state folder, its layout marker, its work mode and work
//! target, and the link a work target keeps back to the workspace.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::layout::{LAYOUT_VERSION, STATE_FOLDER, STATE_VERSION_FILE};
use nightshift_domain::repositories::{record_line, Repository};
use nightshift_domain::state_kind::StateKind;

use crate::checkout::git;
use crate::checkout::repositories::{self, Chosen};
use crate::checkout::work_target::work_target;
use crate::project::paths::{is_scratch, shown};
use crate::project::projects;
use crate::project::site::Site;
use crate::project::state_dir;
use crate::project::work_mode::WorkMode;
use crate::project::workspace::{choice, folders, records_name, workspace_root, LINK_FILE};
use crate::system::write;

fn invalid(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

/// Make `folder` a records folder: the folder itself, and the marker of the current layout.
///
/// # Errors
/// The folder or marker cannot be written.
pub fn make_records_folder(folder: &Path) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    write::replace(
        &folder.join(STATE_VERSION_FILE),
        &format!("{LAYOUT_VERSION}\n"),
    )
}

/// Create the records folder with the current layout marker, when the project has none yet. One
/// that holds only the hooks' own record counts as none, and the record moves to its place. A folder
/// that was chosen and is not there is not made: only the person knows whether it is to be a new one.
///
/// # Errors
/// The project's choice of its records folder cannot be followed, or the folder or marker cannot be
/// written.
pub fn ensure_state_dir(site: &Site) -> io::Result<()> {
    if state_dir::kind(site.workspace()) != StateKind::Absent {
        return Ok(());
    }
    choice(site.workspace()).map_err(|e| invalid(e.to_string()))?;
    let root = site.state().root();
    make_records_folder(root)?;
    let copies = root.join(state_dir::HOOK_COPIES_AT_TOP);
    if let Some(place) = site.path("hook-copies").filter(|_| copies.holds_file()) {
        if let Some(parent) = place.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::rename(copies, place)?;
    }
    Ok(())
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

/// Point `host` at the workspace `target` with a link file, and keep the link out of Git
/// through the repository's `info/exclude`, shared by its linked worktrees. A link Git tracks belongs
/// to the repository and stays as it is.
///
/// # Errors
/// A relative target, a target without a records folder, a scratch path, a link Git tracks that leads
/// elsewhere, or a write failing.
pub fn record_workspace_link(host: &Path, target: &Path) -> io::Result<()> {
    let host = crate::system::fs::resolved(host)?;
    if !target.is_absolute() {
        return Err(invalid(format!(
            "{} is not an absolute path",
            target.display()
        )));
    }
    let canonical = crate::system::fs::resolved(target)?;
    let records = choice(&canonical)
        .map_err(|e| invalid(e.to_string()))?
        .records;
    if !records.holds_folder() {
        return Err(invalid(format!(
            "{} holds no {}/",
            canonical.display(),
            records_name(&canonical)
        )));
    }
    if is_scratch(&host) || is_scratch(&canonical) {
        return Err(invalid(
            "a scratch path cannot hold a workspace link".into(),
        ));
    }
    if git::tracks(&host.join(LINK_FILE)) || projects::records_of(&host).is_some() {
        return already_uses(&host, &records);
    }
    write_private_link(&host, &canonical)
}

/// Whether `host`, whose records folder is chosen by what stays as it is, a link Git tracks or a line
/// of the person's list, uses `records` already.
///
/// # Errors
/// It uses another folder, or none that can be followed; the message says how to change that.
fn already_uses(host: &Path, records: &Path) -> io::Result<()> {
    let its = folders(host).map_err(|e| invalid(e.to_string()))?;
    if its.records == records {
        return Ok(());
    }
    Err(invalid(format!(
        "{} keeps its own records in {}, and a project uses one storage location at a time; open the project whose records are in {} to work with those",
        shown(host),
        shown(&its.records),
        shown(records)
    )))
}

/// Write the link of `host` with the whole path of `target`, and keep it out of Git.
fn write_private_link(host: &Path, target: &Path) -> io::Result<()> {
    write::replace(&host.join(LINK_FILE), &format!("{}\n", target.display()))?;
    hide_from_git(host, LINK_FILE)
}

/// The `info/exclude` of the repository that holds `folder`, and its text; `None` in no repository.
fn exclude_file(folder: &Path) -> io::Result<Option<(PathBuf, String)>> {
    let Some(common) = git::common_dir(folder) else {
        return Ok(None);
    };
    let file = common.join("info").join("exclude");
    match fs::read_to_string(&file) {
        Ok(text) => Ok(Some((file, text))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Some((file, String::new()))),
        Err(e) => Err(e),
    }
}

/// Keep what `pattern` names out of the repository that holds `folder`, for this copy of it alone,
/// through its `info/exclude`. In no repository there is nothing to do.
///
/// # Errors
/// The file cannot be read or written.
pub fn hide_from_git(folder: &Path, pattern: &str) -> io::Result<()> {
    let Some((file, text)) = exclude_file(folder)? else {
        return Ok(());
    };
    if text.lines().any(|line| line == pattern) {
        return Ok(());
    }
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent)?;
    }
    let ends = text.is_empty() || text.ends_with('\n');
    write::append(
        &file,
        &format!("{}{pattern}\n", if ends { "" } else { "\n" }),
    )
}

/// Take the line [`hide_from_git`] wrote for `pattern` out of the repository's `info/exclude`.
///
/// # Errors
/// The file cannot be read or written.
pub fn show_to_git(folder: &Path, pattern: &str) -> io::Result<()> {
    let Some((file, text)) = exclude_file(folder)? else {
        return Ok(());
    };
    if !text.lines().any(|line| line == pattern) {
        return Ok(());
    }
    let rest = text
        .split_inclusive('\n')
        .filter(|line| line.trim_end_matches(['\n', '\r']) != pattern)
        .collect::<String>();
    write::replace(&file, &rest)
}

/// The line a link in `project` that everyone who has the project can follow holds for `records`:
/// the way from the folder it counts from, with `/` between folders.
fn shared_line(project: &Path, records: &Path) -> io::Result<String> {
    let from = git::in_main_checkout(project).unwrap_or_else(|| project.to_path_buf());
    let drive = |path: &Path| match path.components().next() {
        Some(std::path::Component::Prefix(prefix)) => Some(prefix.as_os_str().to_owned()),
        _ => None,
    };
    if drive(&from) != drive(records) {
        return Err(invalid(format!(
            "{} is on another drive than {}, so no link everyone can follow leads there",
            shown(records),
            shown(&from)
        )));
    }
    Ok(crate::project::paths::relative(
        &from.to_string_lossy(),
        &records.to_string_lossy(),
    ))
}

/// Make the link of `project` say where its records are: in `records`, or in the default folder with
/// `None`. A `shared` link is written relative and left for the person to commit. Any other holds the
/// whole path and is kept out of Git, and a link Git tracks then stays as it is.
///
/// Back in the default folder a project needs no link: a private one goes, and one Git tracks is
/// written to name that folder.
///
/// # Errors
/// A folder on another drive than a shared link can reach, or a write failing.
pub fn link_records(project: &Path, records: Option<&Path>, shared: bool) -> io::Result<()> {
    let project = crate::system::fs::resolved(project)?;
    let link = project.join(LINK_FILE);
    let tracked = git::tracks(&link);
    let Some(records) = records.map(crate::project::paths::resolved_as_far) else {
        if tracked {
            return write::replace(&link, &format!("{STATE_FOLDER}\n"));
        }
        return match fs::remove_file(&link) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    };
    if shared {
        let named = shared_line(&project, &records)?;
        write::replace(&link, &format!("{named}\n"))?;
        return show_to_git(&project, LINK_FILE);
    }
    if tracked {
        return Ok(());
    }
    write_private_link(&project, &records)
}

/// Point the work target at this workspace, so a revival started there finds its records.
///
/// # Errors
/// A work target that is not a folder, or the link failing.
pub fn ensure_work_target_link(site: &Site) -> io::Result<()> {
    let ws = crate::system::fs::resolved(site.workspace())?;
    let Ok(target) = work_target(site) else {
        return Ok(());
    };
    if target == ws {
        return Ok(());
    }
    if !target.holds_folder() {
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
    let folder = crate::system::fs::resolved(site.workspace()).map_err(fail)?;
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
            let top =
                crate::system::fs::resolved(target).map_err(|_| RecordError::Unusable(None))?;
            if !top.holds_folder() {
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

#[cfg(test)]
mod tests {
    use super::{ensure_state_dir, StateKind};
    use crate::project::state_dir::kind;

    #[test]
    fn a_project_whose_hooks_ran_before_setup_starts_with_the_current_layout() {
        let ws = std::env::temp_dir().join(format!("ns-setup-after-hooks-{}", std::process::id()));
        let state = ws.join(".nightshift");
        std::fs::create_dir_all(&state).unwrap();
        std::fs::write(state.join(".hook-copies"), "row\n").unwrap();
        assert_eq!(kind(&ws), StateKind::Absent);
        ensure_state_dir(&crate::project::site::Site::open(&ws, None).unwrap()).unwrap();
        let after = kind(&ws);
        let kept = std::fs::read_to_string(state.join("runtime/hook-copies")).unwrap();
        let stray = state.join(".hook-copies").exists();
        std::fs::remove_dir_all(&ws).unwrap();
        assert_eq!(after, StateKind::Current);
        assert_eq!(kept, "row\n");
        assert!(!stray);
    }
}
