//! What each host lets a headless worker or a revival do, in the host's own terms, and whether its
//! phone channel is set up to carry a reply back.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::checkout::work_target;
use crate::host::accounts;
use crate::planning::plan_choice;
use crate::project::site::Site;
use crate::record::records;
use crate::record::said::{said, Said};
use crate::rules::prefs;
use crate::rules::rules_loader;
use crate::rules::verdicts::Verdicts;
use crate::shift::shifts;

/// Claude Code's descriptor name.
const CLAUDE: &str = "claude";

/// The text that grants a session its permissions in a Claude Code settings file.
fn grants(text: &str) -> bool {
    text.contains("bypassPermissions") || text.contains("\"allow\"")
}

/// Claude Code's configuration folder.
#[must_use]
pub fn claude_config_dir() -> PathBuf {
    accounts::settings_folder(CLAUDE)
}

/// The owner's Claude Code user settings.
#[must_use]
pub fn claude_user_settings() -> PathBuf {
    claude_config_dir().join("settings.json")
}

/// The main checkout of the repository `dir` belongs to, spelled with `/` on every system, as
/// Claude Code writes it.
#[must_use]
pub fn claude_repo_root(dir: &Path) -> Option<String> {
    let common = crate::system::fs::resolved(&crate::checkout::git::common_dir(dir)?).ok()?;
    let common = common.display().to_string();
    let common = if cfg!(windows) {
        common.replace('\\', "/")
    } else {
        common
    };
    Some(common.strip_suffix("/.git").unwrap_or(&common).to_owned())
}

/// The file Claude Code keeps its own state in, with the account it is signed in to.
#[must_use]
pub fn claude_state() -> Option<Value> {
    claude_state_for(&[])
}

/// [`claude_state`] for the settings folder `env` names, else the one this process uses.
#[must_use]
pub fn claude_state_for(env: &[(String, String)]) -> Option<Value> {
    let named = env.iter().find_map(|(name, value)| {
        (name == "CLAUDE_CONFIG_DIR" && !value.is_empty()).then(|| PathBuf::from(value))
    });
    let base = named
        .or_else(|| accounts::carried(CLAUDE))
        .unwrap_or_else(|| crate::project::paths::home().unwrap_or_default());
    serde_json::from_str(&fs::read_to_string(base.join(".claude.json")).ok()?).ok()
}

/// Whether Claude Code has trusted the repository `dir` belongs to; `None` when that cannot be
/// read.
#[must_use]
pub fn claude_trusts_repo(dir: &Path) -> Option<bool> {
    let doc = claude_state()?;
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

/// Whether a worker of the shift of `site` starts in a worktree Start has yet to make from the
/// commit `target` is on, so it reads only what is committed there: the shift works in a worktree
/// of its own, none is on record yet, and `target` is not on the shift's own branch.
pub(crate) fn in_new_worktree(site: &Site, target: &Path) -> bool {
    let chosen = site
        .path("shift-branch")
        .filter(|p| p.holds_file())
        .and_then(|p| records::first_line(&p))
        .unwrap_or_default();
    isolation(site) == "worktree"
        && work_target::shift_worktree_current(site).is_none()
        && crate::checkout::checkouts::folder(site).is_none()
        && (chosen.is_empty()
            || crate::checkout::git::said(target, &["symbolic-ref", "--quiet", "--short", "HEAD"])
                .unwrap_or_default()
                != chosen)
}

/// `shift.isolation` as the shift of `site` reads it. Read for a start, it is where that start's
/// worker works: a start that writes the shift's own rules, as for a plan it moves or a shift in
/// hand it starts for the first time, writes where it works into them unless they say already, and
/// a policy for tonight that says stands over them while the start keeps it. One the start sets
/// aside is read as absent.
fn isolation(site: &Site) -> String {
    let (Some(_), Some(name), Some(own)) = (
        site.start(),
        site.selected_shift(),
        rules_loader::shift_file_path(site),
    ) else {
        return prefs::pref(site, "shift", "isolation");
    };
    let own_says = plan_choice::read_rules(&own).is_ok_and(|rules| {
        rules
            .get("shift")
            .and_then(|s| s.get("isolation"))
            .is_some()
    });
    let written = !own_says
        && !shifts::keeps_its_rules(site, &name, &own)
        && !prefs::shift_answers_at_start(site, "shift", "isolation");
    match work_target::moved_plan_isolation(site) {
        Some(moved) if written => moved,
        _ => prefs::pref_at_start(site, "shift", "isolation"),
    }
}

/// The Claude Code settings committed in `target`, which a worktree made from its commit holds.
fn committed_claude_settings(target: &Path) -> Option<String> {
    crate::checkout::git::said(target, &["show", "HEAD:.claude/settings.json"])
}

/// Where a Claude Code worker from `target` finds its grant, when it has one: `in_repository`, the
/// repository's settings that grant it, unless Claude Code has not trusted the repository, else the
/// person's own settings. Beside it, the repository's grant that Claude Code ignores.
fn claude_grant(target: &Path, in_repository: Option<String>) -> (Option<String>, Option<String>) {
    let user = claude_user_settings();
    let mut grant = in_repository;
    let mut ignored = None;
    if grant.is_some() && claude_trusts_repo(target) == Some(false) {
        ignored = grant.take();
    }
    if grant.is_none() && user.holds_file() && fs::read_to_string(&user).is_ok_and(|t| grants(&t)) {
        grant = Some(user.display().to_string());
    }
    (grant, ignored)
}

/// [`claude_grant`] for a worker in a worktree Start has yet to make from `target`, whose
/// repository's settings are those committed there.
pub(crate) fn new_worktree_grant(target: &Path) -> (Option<String>, Option<String>) {
    let committed = committed_claude_settings(target)
        .is_some_and(|t| grants(&t))
        .then(|| format!("{}/.claude/settings.json as committed", target.display()));
    claude_grant(target, committed)
}

/// Where a Claude Code worker of this shift reads its grant, and whether it has one.
pub(crate) fn claude_permissions(site: &Site, target: &Path, v: &mut Verdicts) {
    let user = claude_user_settings();
    let mut reads = format!("{}/.claude", target.display());
    let (grant, ignored) = if in_new_worktree(site, target) {
        reads = format!(
            "the new worktree's .claude (committed in {})",
            target.display()
        );
        new_worktree_grant(target)
    } else {
        let in_folder = ["settings.local.json", "settings.json"]
            .iter()
            .map(|f| target.join(".claude").join(f))
            .find(|f| f.holds_file() && fs::read_to_string(f).is_ok_and(|t| grants(&t)))
            .map(|f| f.display().to_string());
        claude_grant(target, in_folder)
    };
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
    crate::host::hosts::adapter(host).is_some_and(|adapter| adapter.permissions(site, target, v))
}

/// Whether `host` has phone settings an owner ping depends on.
#[must_use]
pub fn reads_owner_ping(host: &str) -> bool {
    crate::host::hosts::field(host, "OWNER_PING").is_some_and(|tool| !tool.is_empty())
}

/// What keeps an owner ping from reaching the phone, read where the host opened the project.
#[must_use]
pub fn owner_ping_gaps(host: &str, project: &Path) -> Vec<Said> {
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
            gaps.push(said!(
                "remoteControlOff",
                "remoteControlAtStartup is false in {path}, which keeps this project's sessions off Remote Control at startup",
                path = f.display()
            ));
        }
    } else {
        gaps.push(said!(
            "remoteControlUnset",
            "Remote Control is not set to connect at startup in {path}, so a ping reaches your phone only when this session was connected with /remote-control or started with claude --rc",
            path = user.display()
        ));
    }
    for f in [&local, &shared, &user] {
        if let Some(on) = claude_setting(f, "agentPushNotifEnabled") {
            if !on {
                gaps.push(said!(
                    "pushesOff",
                    "agentPushNotifEnabled is false in {path}, so pushes are off",
                    path = f.display()
                ));
            }
            return gaps;
        }
    }
    gaps.push(said!(
        "pushesUnset",
        "agentPushNotifEnabled is not set in {project}/.claude or {path}, so pushes may be off",
        project = project.display(),
        path = user.display()
    ));
    gaps
}
