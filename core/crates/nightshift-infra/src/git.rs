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
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .chars()
                .filter(|c| *c != '\r' && *c != '\n')
                .collect()
        })
        .unwrap_or_default()
}
