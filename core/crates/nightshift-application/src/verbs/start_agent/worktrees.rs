//! The worktree and the branch an agent works on: made for it, and taken back when it could not start.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::SystemTime;

use nightshift_infra::work_target;

use super::Agent;

/// Removes the worktree at `wt` that this start just made and no agent worked in, through the
/// checkout `co` when it is there.
pub(super) fn remove_worktree(co: &Path, wt: &Path) {
    if co.as_os_str().is_empty() || !co.is_dir() {
        remove(wt);
        return;
    }
    git(
        co,
        &["worktree", "remove", "--force", &wt.display().to_string()],
    );
    if wt.exists() {
        remove(wt);
        // The folder is gone, so this only drops Git's record of it, and of no other.
        git(co, &["worktree", "remove", &wt.display().to_string()]);
    }
}

/// The last commit of `branch` in the checkout `co`; empty when it has no such branch.
fn tip(co: &Path, branch: &str) -> String {
    git(
        co,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("refs/heads/{branch}"),
        ],
    )
    .unwrap_or_default()
}

/// Deletes the agent's `branch` in the checkout `co` when it has no commit past `base` and is
/// not checked out.
pub(super) fn drop_branch(co: &Path, branch: &str, base: &str) {
    if tip(co, branch) == base && nightshift_infra::git::branch(co).as_deref() != Some(branch) {
        git(co, &["branch", "-D", branch]);
    }
}

pub(super) fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

pub(super) fn remove(path: &Path) {
    let gone = if path.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    };
    if let Err(e) = gone {
        if e.kind() != std::io::ErrorKind::NotFound {
            eprintln!("start-agent: {} was not removed: {e}", path.display());
        }
    }
}

/// Removes the folder `dir` when nothing is left in it.
pub(super) fn remove_empty(dir: &Path) {
    if fs::read_dir(dir).is_ok_and(|mut e| e.next().is_none()) {
        remove(dir);
    }
}

/// Whether the worktree at `wt` was made after `began`, by the link file Git writes with it.
pub(super) fn made_since(wt: &Path, began: SystemTime) -> bool {
    fs::symlink_metadata(wt.join(nightshift_infra::git::GIT_FOLDER))
        .and_then(|m| m.modified())
        .is_ok_and(|made| made >= began)
}

/// The agent's worktree, made by the Start worktree phase from the parent's current commit.
pub(super) fn worktree(h: &Agent) -> Result<PathBuf, u8> {
    let exe = std::env::current_exe().unwrap_or_default();
    let out = Command::new(exe)
        .args(["start-preflight", "--project"])
        .arg(h.site.workspace())
        .args(["--phase", "worktree"])
        .env("NIGHTSHIFT_SHIFT", &h.name)
        .stdin(Stdio::null())
        .output();
    let (good, text) = match out {
        Ok(o) => (
            o.status.success(),
            format!(
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            ),
        ),
        Err(e) => (false, e.to_string()),
    };
    for line in text.lines() {
        if ["warn ", "refuse ", "explain ", "repair ", "ok worktree "]
            .iter()
            .any(|p| line.starts_with(p))
        {
            println!("{line}");
        }
    }
    if !good {
        h.undo();
        return Err(crate::verbs::refuse(
            "worktree the agent has no worktree",
            Some("fix what the worktree step named, then run this again"),
        ));
    }
    let Ok(work) = work_target::work_target(&h.site) else {
        h.undo();
        return Err(crate::verbs::refuse(
            "worktree the folder the agent would work in cannot be found",
            Some("run ns doctor, then run this again"),
        ));
    };
    if work_target::work_target(&h.parent).ok().as_ref() == Some(&work) {
        h.undo();
        let parent = h.parent.selected_shift().unwrap_or_default();
        return Err(crate::verbs::refuse(
            &format!("worktree shift {parent} works without a worktree of its own, so an agent would write the same files"),
            Some("set shift.isolation to worktree in the shift's rules file and start the shift again, or work the item in the shift itself"),
        ));
    }
    Ok(work)
}
