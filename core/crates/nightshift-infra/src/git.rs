//! Git, run as a process: the only questions the core asks of a repository.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The entry that makes a folder a repository of its own: a folder, or a worktree's link file.
pub const GIT_FOLDER: &str = ".git";

/// Whether `dir` holds a repository of its own, such as a shift's worktree, whose files are that
/// repository's rather than the folder above it.
#[must_use]
pub fn holds_repository(dir: &Path) -> bool {
    std::fs::symlink_metadata(dir.join(GIT_FOLDER)).is_ok()
}

/// The top folder of the Git repository that holds `dir`, when it is inside one.
#[must_use]
pub fn toplevel(dir: &Path) -> Option<PathBuf> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "--show-toplevel"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?;
    let top = text.trim_end_matches(['\n', '\r']);
    (!top.is_empty()).then(|| PathBuf::from(top))
}

/// The Git folder of the repository that holds `dir`, shared by all its linked worktrees.
#[must_use]
pub fn common_dir(dir: &Path) -> Option<PathBuf> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "--git-common-dir"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?;
    Some(dir.join(text.trim_end_matches(['\n', '\r'])))
}

/// The Git command that was begun in the checkout `dir` and is not finished, such as a merge with
/// conflicts or an `am` with patches still to come.
///
/// # Errors
/// Git cannot say where it keeps the checkout's state.
pub fn unfinished(dir: &Path) -> Result<Option<&'static str>, String> {
    let (_, said) = exchange(dir, &["rev-parse", "--absolute-git-dir"], b"", |c| c == 0)?;
    let own = PathBuf::from(String::from_utf8_lossy(&said).trim_end_matches(['\n', '\r']));
    let has = |name: &str| std::fs::symlink_metadata(own.join(name)).is_ok();
    // Each may leave a head of its own while it runs, so the one that drives the others is first.
    let picking = || {
        std::fs::read_to_string(own.join("sequencer/todo"))
            .is_ok_and(|todo| !todo.starts_with("revert"))
    };
    Ok(if has("rebase-apply/applying") {
        Some("am")
    } else if has("rebase-apply") || has("rebase-merge") {
        Some("rebase")
    } else if has("MERGE_HEAD") {
        Some("merge")
    } else if has("CHERRY_PICK_HEAD") || picking() {
        Some("cherry-pick")
    } else if has("REVERT_HEAD") || has("sequencer") {
        Some("revert")
    } else if has("BISECT_LOG") {
        Some("bisect")
    } else {
        None
    })
}

/// The branch checked out in `dir`; `None` when it is on none.
#[must_use]
pub fn branch(dir: &Path) -> Option<String> {
    exchange(
        dir,
        &["symbolic-ref", "--quiet", "--short", "HEAD"],
        b"",
        |code| code == 0,
    )
    .ok()
    .map(|(_, out)| String::from_utf8_lossy(&out).trim().to_owned())
    .filter(|b| !b.is_empty())
}

/// The commit checked out in `dir`; `None` when it has none or cannot be read.
#[must_use]
pub fn head(dir: &Path) -> Option<String> {
    exchange(dir, &["rev-parse", "--verify", "HEAD"], b"", |c| c == 0)
        .ok()
        .map(|(_, out)| String::from_utf8_lossy(&out).trim().to_owned())
}

/// Whether the commit, branch or tag `of` is part of the history of `into` in the repository `dir`.
///
/// # Errors
/// Git does not know one of the two, or cannot answer.
pub fn contains(dir: &Path, into: &str, of: &str) -> Result<bool, String> {
    exchange(dir, &["merge-base", "--is-ancestor", of, into], b"", |c| {
        matches!(c, 0 | 1)
    })
    .map(|(code, _)| code == 0)
}

/// Whether `git -C <dir> <args>` succeeds, its output discarded.
#[must_use]
pub fn succeeds(dir: &Path, args: &[&str]) -> bool {
    Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// The Git user name of the work target, else of the workspace; empty when Git has none. Line
/// breaks are dropped so it fits on one record line.
#[must_use]
pub fn user_name(site: &crate::site::Site) -> String {
    let target =
        crate::work_target::work_target(site).unwrap_or_else(|_| site.workspace().to_path_buf());
    Command::new("git")
        .arg("-C")
        .arg(target)
        .args(["config", "user.name"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map_or_default(|o| {
            String::from_utf8_lossy(&o.stdout)
                .chars()
                .filter(|c| *c != '\r' && *c != '\n')
                .collect()
        })
}

/// The email Git puts on a commit made in `dir` now; `None` when it has none to put.
#[must_use]
pub fn committer_email(dir: &Path) -> Option<String> {
    let (_, ident) = exchange(dir, &["var", "GIT_COMMITTER_IDENT"], b"", |code| code == 0).ok()?;
    let ident = String::from_utf8_lossy(&ident);
    let (_, rest) = ident.split_once('<')?;
    rest.split_once('>').map(|(email, _)| email.to_owned())
}

/// How long one read-only Git command may take before it is stopped.
const READ_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);

/// The output of the read-only `git -C <dir> <args>`, at most `limit` bytes, and whether it was
/// cut there.
///
/// # Errors
/// Git cannot start, runs past its time, or fails; the message names the command, the folder and
/// Git's own words.
pub fn read(dir: &Path, args: &[&str], limit: usize) -> Result<(String, bool), String> {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(dir).args(args);
    let shown = format!("git {}", args.join(" "));
    let done = crate::process::run_bounded(cmd, READ_TIMEOUT, limit)
        .map_err(|e| format!("{shown} could not start in {}: {e}", dir.display()))?;
    if done.timed_out {
        return Err(format!(
            "{shown} ran past {}s in {}",
            READ_TIMEOUT.as_secs(),
            dir.display()
        ));
    }
    if done.code != Some(0) && !done.cut {
        let code = done
            .code
            .map_or_else(|| "signal".to_owned(), |c| c.to_string());
        return Err(format!(
            "{shown} failed in {} (exit {code}): {}",
            dir.display(),
            String::from_utf8_lossy(&done.stderr).trim()
        ));
    }
    Ok((String::from_utf8_lossy(&done.stdout).into_owned(), done.cut))
}

/// What `git -C <dir> <args>` printed in full, with `input` on its standard input, and its exit
/// code; Git's own words when it could not answer.
///
/// # Errors
/// Git cannot start, or exits with a code `accept` refuses; the message names the command, the
/// folder and what Git said.
pub fn exchange(
    dir: &Path,
    args: &[&str],
    input: &[u8],
    accept: impl Fn(i32) -> bool,
) -> Result<(i32, Vec<u8>), String> {
    use std::io::Write as _;
    let shown = format!("git {}", args.join(" "));
    let mut child = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{shown} could not start in {}: {e}", dir.display()))?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| format!("{shown} took no input in {}", dir.display()))?;
    let bytes = input.to_vec();
    let writer = std::thread::spawn(move || stdin.write_all(&bytes));
    let out = child
        .wait_with_output()
        .map_err(|e| format!("{shown} did not finish in {}: {e}", dir.display()))?;
    writer
        .join()
        .map_err(|_| format!("{shown} input writer stopped in {}", dir.display()))?
        .map_err(|e| format!("{shown} did not take its input in {}: {e}", dir.display()))?;
    let code = out.status.code().unwrap_or(-1);
    if !accept(code) {
        return Err(format!(
            "{shown} failed in {} (exit {code}): {}",
            dir.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok((code, out.stdout))
}
