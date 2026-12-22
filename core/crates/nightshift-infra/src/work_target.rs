//! The folder a project's shifts work in: the shift's own worktree while one is on record, else the
//! owner's work target, recorded by Setup or found beside the workspace.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::policy::ShiftPolicy;
use nightshift_domain::rule_effect;

use crate::branches;
use crate::git;
use crate::paths::is_scratch;
use crate::records;
use crate::repositories;
use crate::site::Site;
use crate::state_dir::is_plain_file;
use crate::work_mode::WorkMode;

/// The shift id a continued shift's records carry until the phase that knows the new id adopts
/// them.
pub const SHIFT_CONTINUED: &str = "continued";

/// Why no work target could be resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetError {
    /// Nothing could be resolved, or the work-mode record is unreadable.
    Unresolved,
    /// Several child repositories and no recorded choice.
    Ambiguous,
    /// The target is a disposable scratch path.
    Scratch,
}

/// The workspace's work mode: its record, or `repository` when there is none. `None` when the
/// record is a link or holds another word.
#[must_use]
pub fn work_mode(site: &Site) -> Option<WorkMode> {
    let record = site.path("work-mode")?;
    if fs::symlink_metadata(&record).is_ok_and(|m| m.file_type().is_symlink()) {
        return None;
    }
    if fs::metadata(&record).map_or(true, |m| m.len() == 0) {
        return Some(WorkMode::Repository);
    }
    WorkMode::parse(&records::first_line(&record)?)
}

/// Whether the project's work is files outside any Git repository, so nothing of it is committed and
/// no worktree is made.
#[must_use]
pub fn outside_git(site: &Site) -> bool {
    work_mode(site) == Some(WorkMode::Artifact)
}

/// Where a shift works when Start writes its own rules and they do not say: in a worktree of its
/// own, written into them. Start writes them unless it goes on with a shift that has a rules file
/// of its own, as for a plan it moves or a shift in hand it starts for the first time. `None` in
/// artifact mode, which works in place.
#[must_use]
pub fn moved_plan_isolation(site: &Site) -> Option<String> {
    let isolation = rule_effect::of_a_plan("shift.isolation").filter(|_| !outside_git(site))?;
    isolation.as_str().map(str::to_owned)
}

/// The current shift's id: its snapshot's, when the snapshot is valid.
#[must_use]
pub fn policy_shift_id(site: &Site) -> Option<String> {
    shift_id_in(&site.path("shift-policy")?)
}

/// The shift id the policy file at `policy` names, when it is valid.
#[must_use]
pub fn shift_id_in(policy: &Path) -> Option<String> {
    let text = fs::read_to_string(policy).ok();
    ShiftPolicy::read(text.as_deref())
        .shift_id()
        .map(str::to_owned)
}

/// The deadline the current shift's snapshot records, when the snapshot is valid.
#[must_use]
pub fn policy_deadline(site: &Site) -> Option<i64> {
    crate::deadline::in_policy(site)
}

/// A worktree as the record of the shift or agent that works in it names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Worktree {
    pub path: PathBuf,
    /// The branch checked out in it, under the name it has now.
    pub branch: String,
    /// The commit the branch started from.
    pub base: String,
    /// The checkout the worktree was made from.
    pub checkout: PathBuf,
    /// The id of the shift it was made for.
    pub shift: String,
    record: PathBuf,
}

impl Worktree {
    /// The worktree `record` names; `None` when there is no record.
    ///
    /// # Errors
    /// The record is there and names no folder.
    pub fn read(record: &Path) -> Result<Option<Self>, String> {
        if fs::symlink_metadata(record).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) {
            return Ok(None);
        }
        let field = |name| records::field(record, name).unwrap_or_default();
        let path = crate::worktree_aside::place(record, Path::new(&field("path")));
        let branch = field("branch");
        let found = Self {
            branch: branches::renamed(&path, &branch).unwrap_or(branch),
            path,
            base: field("base"),
            checkout: field("checkout").into(),
            shift: field("shift"),
            record: record.to_path_buf(),
        };
        if found.path.as_os_str().is_empty() {
            return Err(found.unusable("folder"));
        }
        Ok(Some(found))
    }

    /// The checkout `dir` itself, on `branch`: worked in place, with no record.
    #[must_use]
    pub fn in_place(dir: &Path, branch: String) -> Self {
        Self {
            path: dir.to_path_buf(),
            branch,
            base: String::new(),
            checkout: dir.to_path_buf(),
            shift: String::new(),
            record: PathBuf::new(),
        }
    }

    /// The same worktree with its folder at `path`.
    #[must_use]
    pub fn at(&self, path: &Path) -> Self {
        Self {
            path: path.to_path_buf(),
            ..self.clone()
        }
    }

    /// The file that records it; empty for a checkout worked in place.
    #[must_use]
    pub fn record(&self) -> &Path {
        &self.record
    }

    /// The worktree, when its record names its branch.
    ///
    /// # Errors
    /// The record names none.
    pub fn on_branch(self) -> Result<Self, String> {
        if self.branch.is_empty() {
            Err(self.unusable("branch"))
        } else {
            Ok(self)
        }
    }

    fn unusable(&self, what: &str) -> String {
        format!(
            "the worktree record {} names no {what}; restore the file, or stop the agent it belongs to",
            self.record.display()
        )
    }
}

/// The worktree the shift on record works in, whether or not its folder is there: the record
/// belongs to the current shift, the one that clocked out, or a shift Start is continuing. A
/// record left by an earlier shift is never followed.
///
/// # Errors
/// The record is there and names no folder.
pub fn recorded_worktree(site: &Site) -> Result<Option<Worktree>, String> {
    let Some(record) = site.path("shift-worktree") else {
        return Ok(None);
    };
    Ok(Worktree::read(&record)?.filter(|w| is_current(site, &w.shift)))
}

/// Whether records of the shift id `shift` are the site's current shift's.
#[must_use]
pub fn is_current(site: &Site, shift: &str) -> bool {
    if shift.is_empty() {
        return false;
    }
    let current = policy_shift_id(site).unwrap_or_default();
    let ended = site
        .path("ended")
        .and_then(|e| records::field(&e, "shiftId"))
        .unwrap_or_default();
    shift == current || shift == ended || shift == SHIFT_CONTINUED
}

/// The folder of [`recorded_worktree`], while it is still a checkout.
#[must_use]
pub fn shift_worktree_current(site: &Site) -> Option<PathBuf> {
    let path = recorded_worktree(site).ok()??.path;
    let is_folder = fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_dir());
    (is_folder && git::toplevel(&path).is_some()).then_some(path)
}

/// The workspace folder itself, where a shift works on files or on the repositories it holds.
///
/// # Errors
/// The folder does not resolve, or is scratch.
fn whole_folder(project: &Path) -> Result<PathBuf, TargetError> {
    let top = crate::paths::resolved(project).map_err(|_| TargetError::Unresolved)?;
    if is_scratch(&top) {
        Err(TargetError::Scratch)
    } else {
        Ok(top)
    }
}

/// The owner's own work target, never a shift worktree. A workspace's is its folder; the
/// repositories chosen in it are [`crate::repositories::selected`].
///
/// # Errors
/// Nothing resolvable, several child repositories, or a scratch path.
pub fn owner_work_target(site: &Site) -> Result<PathBuf, TargetError> {
    let project = site.workspace();
    let mode = work_mode(site).ok_or(TargetError::Unresolved)?;
    if mode == WorkMode::Workspace {
        return whole_folder(project);
    }
    let record = site.path("work-target").ok_or(TargetError::Unresolved)?;
    if fs::symlink_metadata(&record).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(TargetError::Unresolved);
    }
    if is_plain_file(&record) && fs::metadata(&record).is_ok_and(|m| m.len() > 0) {
        return recorded_target(project, &record, mode);
    }
    if mode == WorkMode::Artifact {
        return whole_folder(project);
    }
    if let Some(top) = git::toplevel(project) {
        return Ok(top);
    }
    child_repository(project)
}

/// The target the owner recorded in `record`, a path relative to `project` or absolute: the
/// folder itself for an artifact run, else the repository it lies in.
///
/// # Errors
/// The path does not resolve, is scratch, or is no folder or repository.
fn recorded_target(project: &Path, record: &Path, mode: WorkMode) -> Result<PathBuf, TargetError> {
    let line = records::first_line(record).unwrap_or_default();
    let target = msys_path(&line);
    let target = if target.is_absolute() {
        target
    } else {
        project.join(target)
    };
    let top = crate::paths::resolved(&target).map_err(|_| TargetError::Unresolved)?;
    if is_scratch(&top) {
        return Err(TargetError::Scratch);
    }
    if mode != WorkMode::Artifact {
        return git::toplevel(&top).ok_or(TargetError::Unresolved);
    }
    if top.is_dir() {
        Ok(top)
    } else {
        Err(TargetError::Unresolved)
    }
}

/// The one repository among `project`'s visible child folders.
///
/// # Errors
/// No child is a repository, or children lie in different ones.
fn child_repository(project: &Path) -> Result<PathBuf, TargetError> {
    let mut found = repositories::children(project).map_err(|_| TargetError::Unresolved)?;
    match (found.pop(), found.is_empty()) {
        (Some(only), true) => Ok(only),
        (Some(_), false) => Err(TargetError::Ambiguous),
        (None, _) => Err(TargetError::Unresolved),
    }
}

/// Where the shift works: its worktree while one is on record, the checkout a Reviewer or a Judge
/// reads, or the owner's work target. In a workspace it is the folder that holds the worktrees.
///
/// # Errors
/// As [`owner_work_target`].
pub fn work_target(site: &Site) -> Result<PathBuf, TargetError> {
    let mode = work_mode(site).ok_or(TargetError::Unresolved)?;
    let own = match mode {
        WorkMode::Repository => shift_worktree_current(site),
        WorkMode::Workspace => crate::checkouts::folder(site),
        WorkMode::Artifact => None,
    };
    if let Some(path) = own.or_else(|| crate::reading::folder(site)) {
        return Ok(path);
    }
    owner_work_target(site)
}

/// A recorded path as this platform opens it. On Windows the record is a native path already.
#[cfg(windows)]
#[must_use]
pub fn msys_path(text: &str) -> PathBuf {
    PathBuf::from(text)
}

/// A recorded path as a POSIX shell opens it: `C:\x` and `C:/x`, written by Git Bash on Windows,
/// become `/c/x`, and backslashes become slashes.
#[cfg(not(windows))]
#[must_use]
pub fn msys_path(text: &str) -> PathBuf {
    let p = text.replace('\\', "/");
    let bytes = p.as_bytes();
    if bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'/' {
        let drive = char::from(bytes[0]).to_ascii_lowercase();
        return PathBuf::from(format!("/{drive}{}", &p[2..]));
    }
    PathBuf::from(p)
}

/// A continued shift keeps the worktree, branch and file map it started: their records take the
/// continued mark until the next Start claims them.
///
/// # Errors
/// A record could not be rewritten.
pub fn shift_carry(site: &Site) -> std::io::Result<()> {
    for (_, record) in crate::checkouts::records(site) {
        if records::field(&record, "path").is_some() {
            records::set(&record, "shift", SHIFT_CONTINUED)?;
        }
    }
    if let Some(map) = site.path("file-map") {
        if records::field(&map, "base").is_some() {
            records::set(&map, "shift", SHIFT_CONTINUED)?;
        }
    }
    Ok(())
}
