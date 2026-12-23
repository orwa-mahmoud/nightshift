//! Whether a watchman watches a site, as Status, Doctor, the app and the clock-out gate all say it,
//! and finding one already at work: the one its pid file names, or one whose command line still
//! names the workspace after its pid file went.

use std::path::Path;
use std::process::{Command, Stdio};

use crate::control::{pidfile, watchman_command_ok};
use crate::process::{recorded, Alive};
use crate::said::{said, Said};
use crate::site::Site;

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

/// What opens the pid file's line naming the host whose sandbox holds the watchman.
pub(crate) const PENNED: &str = "sandbox:";

/// The host whose sandbox holds the watchman of the pid file. It keeps watch there, and cannot start
/// that host's CLI again.
#[must_use]
pub fn penned(file: &Path) -> Option<String> {
    if !crate::state_dir::is_plain_file(file) {
        return None;
    }
    let text = std::fs::read_to_string(file).ok()?;
    text.lines()
        .find_map(|line| line.strip_prefix(PENNED))
        .map(str::to_owned)
}

fn penned_said(pid: &str, host: &str) -> Said {
    said!(
        "watchmanPenned",
        "the watchman (pid {pid}) runs inside the {agent} sandbox, where {agent} cannot be started again, so nothing brings the shift back after a crash or a usage limit",
        pid = pid,
        agent = title(host)
    )
}

/// What is said of the site's recorded watchman when the sandbox this command runs in hides whether
/// it lives; `None` when that can be told.
#[must_use]
pub fn unseen(site: &Site) -> Option<Said> {
    let sandbox = crate::hosts::sandbox()?;
    let file = site.path("watchman")?;
    let [pid, start, ..] = pidfile(&file)?;
    // Its command line, too, is hidden there.
    let unread = || recorded(&pid, &start) == Alive::Yes && holder(&file).is_none();
    if !crate::process::hidden(&pid, &start) && !unread() {
        return None;
    }
    let changed = |path: &Path| {
        let at = std::fs::metadata(path).ok()?.modified().ok()?;
        let since = at.duration_since(std::time::UNIX_EPOCH).ok()?;
        i64::try_from(since.as_secs()).ok()
    };
    // A watchman marks each wake; one that has not woken yet wrote its pid file when it started.
    let woke = site
        .path("watchman-tick")
        .and_then(|tick| changed(&tick))
        .or_else(|| changed(&file));
    Some(said!(
        "watchmanUnseen",
        "the recorded watchman (pid {pid}) cannot be checked from inside the {agent} sandbox, which hides the processes outside it; it last woke at {at}",
        pid = pid,
        agent = title(sandbox),
        at = woke.map_or_default(crate::deadline::spoken)
    ))
}

/// A host's name as its owner reads it.
fn title(host: &str) -> String {
    crate::hosts::field(host, "TITLE").unwrap_or_default()
}

/// How a site is watched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Watching {
    /// The watchman `pid` watches it.
    Alive(String),
    /// The watchman `pid` is recorded, and the sandbox this command runs in hides whether it lives:
    /// the sentence says so.
    Unseen(String, Said),
    /// The watchman `pid` runs inside an agent's sandbox, so it brings nothing back: the sentence
    /// says so.
    Penned(String, Said),
    /// The watchman `pid` runs, from a plugin copy that was removed: the sentence says so.
    Removed(String, Said),
    /// The pid file names `pid`, which is no watchman's any more.
    Stale(String),
    /// The pid file's place holds something else.
    Unusable,
    None,
}

impl Watching {
    /// Whether a watchman that can bring the shift back is at work, as far as can be told, whichever
    /// copy it runs from.
    #[must_use]
    pub fn at_work(&self) -> bool {
        matches!(self, Self::Alive(_) | Self::Unseen(..) | Self::Removed(..))
    }
}

/// How the site's shift is watched now.
#[must_use]
pub fn watching(site: &Site) -> Watching {
    let Some(file) = site.path("watchman") else {
        return Watching::None;
    };
    if file.is_symlink() {
        return Watching::Unusable;
    }
    let numeric = |pid: &String| !pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit());
    let Some(pid) = pidfile(&file).map(|[pid, ..]| pid).filter(numeric) else {
        return Watching::None;
    };
    let unseen = unseen(site);
    if unseen.is_none() && holder(&file).is_none() {
        return Watching::Stale(pid);
    }
    if let Some(host) = penned(&file) {
        let sentence = penned_said(&pid, &host);
        return Watching::Penned(pid, sentence);
    }
    if let Some(sentence) = unseen {
        return Watching::Unseen(pid, sentence);
    }
    match crate::status::removed_install(site, &file, &pid) {
        Some(sentence) => Watching::Removed(pid, sentence),
        None => Watching::Alive(pid),
    }
}

/// Whether the owner turned the watchman off for the site's shift: `watchMinutes` is 0.
#[must_use]
pub fn turned_off(site: &Site) -> bool {
    crate::shift_end::rule(site, "watchMinutes", "NIGHTSHIFT_WATCH").parse::<u64>() == Ok(0)
}

/// Why the app starts no watchman for a shift.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NothingToWatch {
    /// The shift is paused, over or was never started.
    NotRunning,
    /// The project's records cannot be read, for this reason.
    Unreadable(String),
    /// The owner turned the watchman off.
    TurnedOff,
    /// No conversation and no worker has held the shift yet.
    NobodyWorks,
}

impl NothingToWatch {
    /// The reason in words.
    #[must_use]
    pub fn said(&self) -> Said {
        match self {
            Self::NotRunning => said!(
                "watchNotRunning",
                "only a running shift has a watchman, and this one is not running"
            ),
            Self::Unreadable(error) => said!(
                "watchUnreadable",
                "the project's records cannot be read: {error}",
                error = error
            ),
            Self::TurnedOff => said!(
                "watchTurnedOff",
                "watchMinutes is 0 in the project's rules, so its shifts run without a watchman"
            ),
            Self::NobodyWorks => said!("watchNobodyWorks", "no agent works this shift yet"),
        }
    }
}

/// Whether the site's shift goes on and is to be watched: armed with open items, not stopped,
/// ended, past its deadline or closed by its owner, and the watchman is not turned off.
#[must_use]
pub fn wanted(site: &Site) -> bool {
    let there = |key: &str| site.path(key).is_some_and(|p| p.is_file());
    let open = site
        .path("punch-list")
        .and_then(|p| crate::punch_file::count(&p, ' '))
        .is_some_and(|open| open > 0);
    there("armed")
        && open
        && !["ended", "stop", "session-end"].into_iter().any(there)
        && crate::deadline::in_force(site).is_none_or(|at| crate::clock::epoch_now() < at)
        && !turned_off(site)
}

/// The command that brings the watchman of the site's shift back, through the plugin copy at
/// `root`, else the one its agent has installed.
#[must_use]
pub fn command(site: &Site, root: Option<&Path>) -> String {
    let mut host = crate::shift_records::session_host(site);
    if !crate::hosts::known(&host) {
        crate::hosts::legacy_default().clone_into(&mut host);
    }
    let installed = root
        .is_none()
        .then(|| crate::installs::current(&host))
        .flatten();
    let shift = site
        .selected_shift()
        .filter(|s| !s.is_empty())
        .map_or_default(|s| format!(" --shift {s}"));
    format!(
        "{} start-watchman --host {host} --project \"{}\"{shift}",
        crate::plugin::ns_command(root.or(installed.as_deref())),
        site.workspace().display()
    )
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

/// Whether the shift log gained the watchman's `armed` line after `from` bytes.
#[must_use]
pub fn armed_since(log: &Path, from: u64) -> bool {
    let text = std::fs::read(log).unwrap_or_default();
    let from = usize::try_from(from).unwrap_or(usize::MAX).min(text.len());
    let tail = String::from_utf8_lossy(&text[from..]);
    regex::Regex::new(r"watchman( \([a-z]+\))? armed").is_ok_and(|re| re.is_match(&tail))
}
