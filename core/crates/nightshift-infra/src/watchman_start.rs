//! Finding a watchman already at work on a site: the one its pid file names, or one whose command
//! line still names the workspace after its pid file went.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::control::{pidfile, watchman_command_ok};
use crate::process::{recorded, Alive};

/// The live watchman the pid file names: the process alive now is the one recorded (same start
/// time) or, with no start recorded, its command line runs a watchman.
#[must_use]
pub fn holder(file: &Path) -> Option<String> {
    let [pid, start, script, _] = pidfile(file)?;
    let n: u64 = pid.parse().ok()?;
    if n <= 1 || recorded(&pid, &start) != Alive::Yes {
        return None;
    }
    (!start.is_empty() || watchman_command_ok(&pid, &script)).then_some(pid)
}

fn unquote(tok: &str) -> &str {
    let tok = tok.strip_prefix('"').unwrap_or(tok);
    let tok = tok.strip_suffix('"').unwrap_or(tok);
    let tok = tok.strip_prefix('\'').unwrap_or(tok);
    tok.strip_suffix('\'').unwrap_or(tok)
}

/// Whether a command line runs a watchman: the core's `ns watchman`, or an older copy's script.
#[must_use]
pub fn is_watchman_command(cmd: &str) -> bool {
    let words: Vec<&str> = cmd.split_whitespace().map(unquote).collect();
    let base = |w: &str| w.rsplit(['/', '\\']).next().unwrap_or("").to_owned();
    words
        .windows(2)
        .any(|pair| matches!(base(pair[0]).as_str(), "ns" | "ns.exe") && pair[1] == "watchman")
        || words
            .iter()
            .any(|w| matches!(base(w).as_str(), "watchman.sh" | "watchman.ps1"))
}

/// Whether a command line passes `value` to `--<flag>` (or `-<psflag>`), as a whole word.
fn has_arg(cmd: &str, flag: &str, psflag: &str, value: &str) -> bool {
    if value.is_empty() {
        return false;
    }
    let needles = [
        format!("--{flag} {value}"),
        format!("--{flag}={value}"),
        format!("-{psflag} {value}"),
        format!("-{psflag}={value}"),
        format!("--{flag} \"{value}\""),
        format!("--{flag} '{value}'"),
        format!("-{psflag} \"{value}\""),
        format!("-{psflag} '{value}'"),
    ];
    needles.iter().any(|needle| {
        let mut rest = cmd;
        while let Some(at) = rest.find(needle.as_str()) {
            rest = &rest[at + needle.len()..];
            if rest.is_empty() || rest.starts_with([' ', '"', '\'', '\t']) {
                return true;
            }
        }
        false
    })
}

/// A live watchman whose command line names the workspace (and the run, when given), though its
/// pid file may be gone.
#[must_use]
pub fn live_for_project(workspace: &Path, run: &str) -> Option<String> {
    let ws = crate::paths::resolved(workspace).unwrap_or_else(|_| workspace.to_path_buf());
    let ws = ws.display().to_string();
    let out = Command::new("ps")
        .args(["-axww", "-o", "pid=", "-o", "command="])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let me = std::process::id().to_string();
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .find_map(|line| {
            let line = line.trim_start();
            let (pid, cmd) = line.split_once(char::is_whitespace)?;
            let cmd = cmd.trim_start();
            let n: u64 = pid.parse().ok()?;
            let hit = n > 1
                && pid != me
                && is_watchman_command(cmd)
                && has_arg(cmd, "project", "Project", &ws)
                && (run.is_empty() || has_arg(cmd, "shift", "Shift", run))
                && crate::process::pid_alive(pid) == Alive::Yes;
            hit.then(|| pid.to_owned())
        })
}

/// The folder that owns a `.nightshift/` path: given a path inside the state folder, its parent.
#[must_use]
pub fn state_dir_owner(path: &Path) -> PathBuf {
    let Ok(dir) = crate::paths::resolved(path) else {
        return path.to_path_buf();
    };
    let mut probe = dir.as_path();
    loop {
        if probe
            .file_name()
            .is_some_and(|n| n == nightshift_domain::layout::STATE_FOLDER)
            && !probe.join(nightshift_domain::layout::STATE_FOLDER).is_dir()
        {
            return probe
                .parent()
                .map_or_else(|| PathBuf::from("/"), Path::to_path_buf);
        }
        match probe.parent() {
            Some(p) if p != Path::new("/") && !p.as_os_str().is_empty() => probe = p,
            _ => return dir,
        }
    }
}

/// Whether the shift log gained the watchman's `armed` line after `from` bytes.
#[must_use]
pub fn armed_since(log: &Path, from: u64) -> bool {
    let text = std::fs::read(log).unwrap_or_default();
    let from = usize::try_from(from).unwrap_or(usize::MAX).min(text.len());
    let tail = String::from_utf8_lossy(&text[from..]);
    regex::Regex::new(r"watchman( \([a-z]+\))? armed").is_ok_and(|re| re.is_match(&tail))
}
