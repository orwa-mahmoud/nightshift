//! What each host lets a headless worker or a revival do, in the host's own terms, and whether its
//! phone channel is set up to carry a reply back.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::Value;

use crate::site::Site;
use crate::verdicts::Verdicts;
use crate::{prefs, records, work_target};

/// The text that grants a session its permissions in a Claude Code settings file.
fn grants(text: &str) -> bool {
    text.contains("bypassPermissions") || text.contains("\"allow\"")
}

/// Claude Code's configuration folder.
#[must_use]
pub fn claude_config_dir() -> PathBuf {
    std::env::var_os("CLAUDE_CONFIG_DIR")
        .filter(|v| !v.is_empty())
        .map_or_else(
            || PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".claude"),
            PathBuf::from,
        )
}

/// The owner's Claude Code user settings.
#[must_use]
pub fn claude_user_settings() -> PathBuf {
    claude_config_dir().join("settings.json")
}

fn git(dir: &Path, args: &[&str]) -> Option<String> {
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
        .then(|| String::from_utf8_lossy(&out.stdout).trim_end().to_owned())
}

/// The main checkout of the repository `dir` belongs to.
#[must_use]
pub fn claude_repo_root(dir: &Path) -> Option<String> {
    let common = git(
        dir,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?;
    Some(common.strip_suffix("/.git").unwrap_or(&common).to_owned())
}

/// Whether Claude Code has trusted the repository `dir` belongs to; `None` when that cannot be
/// read.
#[must_use]
pub fn claude_trusts_repo(dir: &Path) -> Option<bool> {
    let base = std::env::var_os("CLAUDE_CONFIG_DIR")
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| std::env::var_os("HOME").unwrap_or_default());
    let text = fs::read_to_string(PathBuf::from(base).join(".claude.json")).ok()?;
    let doc: Value = serde_json::from_str(&text).ok()?;
    let repo = claude_repo_root(dir)?;
    Some(
        doc.get("projects")
            .and_then(|p| p.get(&repo))
            .and_then(|p| p.get("hasTrustDialogAccepted"))
            == Some(&Value::Bool(true)),
    )
}

/// One boolean setting as a Claude Code settings file states it, read as text.
fn claude_setting(file: &Path, key: &str) -> Option<bool> {
    let text = fs::read_to_string(file).ok()?;
    let re = regex::Regex::new(&format!(r#""{key}"[[:space:]]*:[[:space:]]*(true|false)"#)).ok()?;
    re.captures(&text).map(|c| &c[1] == "true")
}

/// Where a Claude Code worker of this shift reads its grant, and whether it has one.
fn claude_permissions(site: &Site, target: &Path, v: &mut Verdicts) {
    let user = claude_user_settings();
    let mut reads = format!("{}/.claude", target.display());
    let mut grant: Option<String> = None;
    let chosen = site
        .path("run-branch")
        .filter(|p| p.is_file())
        .and_then(|p| records::first_line(&p))
        .unwrap_or_default();
    let new_worktree = prefs::pref(site, "shift", "isolation") == "worktree"
        && work_target::shift_worktree_current(site).is_none()
        && (chosen.is_empty()
            || git(target, &["symbolic-ref", "--quiet", "--short", "HEAD"]).unwrap_or_default()
                != chosen);
    if new_worktree {
        reads = format!(
            "the new worktree's .claude (committed in {})",
            target.display()
        );
        if git(target, &["show", "HEAD:.claude/settings.json"]).is_some_and(|t| grants(&t)) {
            grant = Some(format!(
                "{}/.claude/settings.json as committed",
                target.display()
            ));
        }
    } else {
        grant = ["settings.local.json", "settings.json"]
            .iter()
            .map(|f| target.join(".claude").join(f))
            .find(|f| f.is_file() && fs::read_to_string(f).is_ok_and(|t| grants(&t)))
            .map(|f| f.display().to_string());
    }
    let mut ignored = None;
    if grant.is_some() && claude_trusts_repo(target) == Some(false) {
        ignored = grant.take();
    }
    if grant.is_none() && user.is_file() && fs::read_to_string(&user).is_ok_and(|t| grants(&t)) {
        grant = Some(user.display().to_string());
    }
    let user = user.display();
    if let Some(at) = grant {
        v.ok(&format!(
            "permissions frictionless permissions are granted in {at}, which a headless worker reads"
        ));
    } else if let Some(at) = ignored {
        let root = claude_repo_root(target).unwrap_or_default();
        v.warn(&format!("permissions the grant in {at} is ignored: Claude Code has not trusted {root}, and nothing in {user} grants permissions - open Claude Code there once and accept its trust dialog; a permission prompt mid-shift freezes the night and a headless revival is denied outright"));
    } else {
        v.warn(&format!("permissions no frictionless grant in {reads} or {user}, the settings a headless worker or revival reads - a permission prompt mid-shift freezes the night and a headless revival is denied outright; Setup offers the fix"));
    }
}

/// The host's note on what a headless worker or revival may do. `false` when the host has none.
pub fn check_permissions(site: &Site, host: &str, target: &Path, v: &mut Verdicts) -> bool {
    match host {
        "claude" => claude_permissions(site, target, v),
        "codex" => v.warn("permissions approvals are per launch - an unattended shift is started codex -a never -s danger-full-access, and the workspace-write sandbox blocks git commit; a contract that only ticks needs only workspace-write"),
        "cursor" => v.warn("permissions arm the Cursor watchman only; revival mints or resumes a CLI worker in .shift-worker and never passes the IDE conversation id to agent --resume"),
        "antigravity" => v.warn("permissions Antigravity asks before tools its policy does not allow; a prompt mid-shift waits for the owner, and a headless revival (agy -p) answers none - allow the commands the shift needs in Antigravity's settings"),
        _ => return false,
    }
    true
}

/// Whether `host` has phone settings an owner ping depends on.
#[must_use]
pub fn reads_owner_ping(host: &str) -> bool {
    host == "claude"
}

/// What keeps an owner ping from reaching the phone, read where the host opened the project.
#[must_use]
pub fn owner_ping_gaps(host: &str, project: &Path) -> Vec<String> {
    if !reads_owner_ping(host) {
        return Vec::new();
    }
    let user = claude_user_settings();
    let local = project.join(".claude/settings.local.json");
    let shared = project.join(".claude/settings.json");
    let mut gaps = Vec::new();
    if claude_setting(&user, "remoteControlAtStartup") == Some(true) {
        if let Some(f) = [&local, &shared]
            .into_iter()
            .find(|f| claude_setting(f, "remoteControlAtStartup") == Some(false))
        {
            gaps.push(format!("remoteControlAtStartup is false in {}, which keeps this project's sessions off Remote Control at startup", f.display()));
        }
    } else {
        gaps.push(format!("Remote Control is not set to connect at startup in {}, so a ping reaches your phone only when this session was connected with /remote-control or started with claude --rc", user.display()));
    }
    for f in [&local, &shared, &user] {
        if let Some(on) = claude_setting(f, "agentPushNotifEnabled") {
            if !on {
                gaps.push(format!(
                    "agentPushNotifEnabled is false in {}, so pushes are off",
                    f.display()
                ));
            }
            return gaps;
        }
    }
    gaps.push(format!(
        "agentPushNotifEnabled is not set in {}/.claude or {}, so pushes may be off",
        project.display(),
        user.display()
    ));
    gaps
}
