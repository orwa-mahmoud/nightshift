//! Git, run as a process: the only questions the core asks of a repository.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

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
