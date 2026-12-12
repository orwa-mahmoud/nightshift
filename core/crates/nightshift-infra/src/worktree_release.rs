//! Releasing a recorded worktree once its branch is in the owner's checkout. The branch is never
//! deleted; an unmerged branch, or a worktree holding changes that are not committed, stays.

use std::fs;
use std::path::Path;

use crate::git::{succeeds, toplevel};
use crate::records::field;
use crate::state_dir::is_plain_file;

/// What became of one recorded worktree: a line for the report, or one naming why it stays.
#[derive(Debug, PartialEq, Eq)]
pub enum Released {
    /// The worktree is gone and its record cleared.
    Removed(String),
    /// The worktree stays, and why.
    Kept(String),
    /// Nothing to do: no record, a link, or a folder that is not a checkout.
    Untouched,
}

fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

fn clear(record: &Path) {
    if let Err(e) = fs::remove_file(record) {
        eprintln!(
            "ns: the worktree record {} was not removed: {e}",
            record.display()
        );
    }
}

/// Release the worktree `record` names. `kind` (shift, helper or reviewer) is how the line names
/// it. A folder or branch already gone clears the record.
#[must_use]
pub fn release(record: &Path, kind: &str) -> Released {
    if !is_plain_file(record) {
        return Released::Untouched;
    }
    let Some(path) = field(record, "path") else {
        return Released::Untouched;
    };
    let wt = Path::new(&path);
    if is_link(wt) {
        return Released::Untouched;
    }
    let gone = format!("the {kind} worktree {path} was already removed");
    if !wt.is_dir() {
        clear(record);
        return Released::Removed(gone);
    }
    let branch = field(record, "branch").unwrap_or_default();
    let checkout = field(record, "checkout").unwrap_or_default();
    let co = Path::new(&checkout);
    if !branch.is_empty()
        && co.is_dir()
        && succeeds(co, &["rev-parse", "--is-inside-work-tree"])
        && !succeeds(
            co,
            &[
                "show-ref",
                "--verify",
                "--quiet",
                &format!("refs/heads/{branch}"),
            ],
        )
    {
        clear(record);
        return Released::Removed(gone);
    }
    if toplevel(wt).is_none() {
        return Released::Untouched;
    }
    if !succeeds(co, &["merge-base", "--is-ancestor", &branch, "HEAD"]) {
        return Released::Kept(format!(
            "kept the {kind} worktree {path}: branch {branch} is not merged into {checkout}"
        ));
    }
    if succeeds(co, &["worktree", "remove", &path]) {
        clear(record);
        Released::Removed(format!(
            "removed the {kind} worktree {path}; branch {branch} is merged and kept"
        ))
    } else {
        Released::Kept(format!(
            "kept the {kind} worktree {path}: it holds changes or files that are not committed"
        ))
    }
}
