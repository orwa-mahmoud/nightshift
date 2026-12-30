//! Codex at hook time: where its plugins and settings are, how it is started and what it says of itself.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::allowance::{self as said, Reading};
use nightshift_domain::conversation_size::ConversationSize;

use super::{cli, codex_trust, record_line, HooksState, HostAdapter, Places, PLUGIN_KEY};
use crate::crew::worker::{Ask, Refused};
use crate::host::accounts::{self, Settings};
use crate::host::codex_chat;
use crate::host::hosts::Listing;
use crate::host::usage;
use crate::project::site::Site;
use crate::rules::verdicts::Verdicts;
use crate::shift::gate_usage;

/// Codex.
pub struct Codex;

impl HostAdapter for Codex {
    fn project_folders(&self) -> Vec<String> {
        crate::project::projects::codex_folders()
    }

    /// A Codex agent needs a sandbox grant to run headless.
    fn schedule_check(&self, _project: &Path, _home: &Path, agent: &str) -> Vec<String> {
        let recommended = crate::host::hosts::field("codex", "SCHEDULE_AGENT").unwrap_or_default();
        let mut lines = vec![format!("OK   recommended agent: {recommended}")];
        if agent.contains("codex") {
            let full = agent.contains("danger-full-access") || agent.contains("bypass");
            let project =
                agent.contains("workspace-write") && agent.contains("approval_policy=never");
            lines.push(if full || project {
                "OK   --agent carries a headless sandbox grant".to_owned()
            } else {
                "WARN --agent names Codex without a headless grant; the session may stall on the first tool".to_owned()
            });
        }
        lines
    }

    fn name(&self) -> &'static str {
        "codex"
    }

    /// A command an agent of Codex runs carries the conversation's thread id, which names its
    /// rollout. The variable is named here and not in `codex.conf`'s `SESSION_ENV`, which would
    /// also make it the session a command is bound to (`hosts::bound_session`).
    fn conversation(&self) -> Option<String> {
        crate::system::env::var("CODEX_THREAD_ID").ok()
    }

    fn names_conversation(&self) -> bool {
        true
    }

    fn conversation_size(&self) -> Option<ConversationSize> {
        let home = accounts::settings_folder(self.name());
        crate::host::conversation_size::codex(&home, &self.conversation()?)
    }

    fn record_of(&self, at: &Settings, id: &str) -> Option<PathBuf> {
        crate::host::conversation_size::codex_rollout(&at.folder(self.name()), id)
    }

    fn model_named(&self, record: &Path) -> String {
        usage::read_codex(record).map_or_default(|reading| usage::model_of_reading(&reading))
    }

    fn heard(&self, record: &Path) -> io::Result<nightshift_domain::told::Heard> {
        crate::record::growing_file::first_to_last(record, |lines| {
            nightshift_domain::told::codex(lines)
        })
    }

    /// The newest version under `plugins/cache` of each marketplace `config.toml` enables, the
    /// last enabled marketplace first.
    fn install_places(&self, at: &Settings) -> Places {
        let root = at.folder(self.name());
        let config = root.join("config.toml");
        let mut candidates = Vec::new();
        for market in crate::installed::installs::codex_markets(&config)
            .iter()
            .rev()
        {
            let parent = root.join("plugins/cache").join(market).join("nightshift");
            candidates.extend(crate::installed::installs::newest_first(
                crate::installed::installs::children(&parent),
            ));
        }
        Places {
            candidates,
            inspected: config.holds_file() || !root.is_there(),
            verify: "Open Codex and run /plugins, and look for nightshift.".to_owned(),
        }
    }

    /// Codex records each hook a person trusted under `hooks.state` in `config.toml`, by plugin
    /// and marketplace, with the fingerprint of the plugin folder it trusted. A copy whose
    /// marketplace has no such record has hooks nobody allowed yet, and a copy whose folder no
    /// longer has the fingerprint, an update, is asked about again.
    fn hooks(&self, at: &Settings, root: &Path) -> HooksState {
        let Some(market) = root
            .parent()
            .and_then(Path::parent)
            .and_then(Path::file_name)
            .and_then(|m| m.to_str())
        else {
            return HooksState::Unknown;
        };
        let Ok(config) = fs::read_to_string(at.folder(self.name()).join("config.toml")) else {
            return HooksState::Unknown;
        };
        let opening = format!("[hooks.state.\"{PLUGIN_KEY}{market}:");
        if !config.lines().any(|l| l.starts_with(&opening)) {
            return HooksState::Unknown;
        }
        let fingerprints = codex_trust::trusted(&config, &format!("{PLUGIN_KEY}{market}"));
        // A trust Codex recorded before it kept fingerprints is its own to carry over.
        if fingerprints.is_empty() {
            return HooksState::On;
        }
        match codex_trust::fingerprint(root) {
            Ok(now) if fingerprints.contains(&now) => HooksState::On,
            Ok(_) => HooksState::Held,
            Err(_) => HooksState::Unknown,
        }
    }

    /// `codex debug models` prints the model catalog as JSON; the models its own picker lists are
    /// the ones kept, in the catalog's order.
    fn list_models(&self, cli: &Path, env: &[(String, String)]) -> Option<Listing> {
        let text =
            crate::host::hosts::probe_with(&cli.display().to_string(), "debug models", false, env);
        Some(Listing {
            models: codex_models(&text),
            provider: None,
        })
    }

    fn worker_command(&self, site: &Site, ask: &Ask) -> Result<(Vec<String>, String), Refused> {
        let recorded = ask.scope.strip_prefix("recorded:");
        if ask.scope != "host-default" && recorded.is_none() {
            return Err(Refused::NoCommand(String::new()));
        }
        let mut argv = vec![cli(self.name()), "exec".to_owned()];
        argv.extend(unattended_args(site, ask.project, ask.account, recorded));
        let work = crate::checkout::work_target::work_target(site).ok();
        argv.extend(work.and_then(|dir| codex_outside_git(&dir)));
        argv.extend([
            "--add-dir".to_owned(),
            ask.project.display().to_string(),
            CODEX_READS_INPUT.to_owned(),
        ]);
        Ok((argv, String::new()))
    }

    fn limit_reset(&self, record: &Path) -> i64 {
        crate::host::limits::codex_limit_reset(record)
    }

    /// Only a thread id is resumable; the watchman must not claim it resumed anything else.
    fn identity_kind(&self, session: &str) -> Option<&'static str> {
        Some(nightshift_domain::session_words::codex_identity_kind(
            session,
        ))
    }

    fn permissions(&self, _site: &Site, _target: &Path, v: &mut Verdicts) -> bool {
        v.warn("permissions a background or scheduled Codex shift never asks (approval_policy=never) and runs in the workspace-write sandbox with the project's .git writable, unless your own Codex settings choose a sandbox or schedule.codexAccess is full; without full access the network is blocked, so pushing, opening a pull request and installing packages will fail");
        true
    }

    fn allowance(&self, record: &Path, _limited: &[Reading]) -> Vec<Reading> {
        said::codex(crate::host::allowance::tail(record).lines())
    }

    fn allowance_account(&self, _site: &Site, _session: &str) -> Option<String> {
        if crate::system::env::var_os("CODEX_API_KEY").is_some_and(|key| !key.is_empty()) {
            return None;
        }
        let home = accounts::settings_folder(self.name());
        let text = fs::read_to_string(home.join("auth.json")).ok()?;
        said::codex_account(&serde_json::from_str(&text).ok()?)
    }

    /// The rollout's last completed turn failed with the usage-limit error.
    fn limit_turn_ended(&self, record: &Path, _override_too: bool) -> bool {
        crate::host::limits::codex_turn_error(record) == "usage_limit_exceeded"
    }

    /// The rollout names the beginning and the end of each turn.
    fn turn_over(&self, record: &Path) -> Option<bool> {
        crate::host::limits::codex_turn_over(record)
    }

    /// The rollout's running total.
    fn read_usage(&self, site: &Site, _session: &str, source: &str) -> io::Result<()> {
        gate_usage::mark_arm(site, &[])?;
        read_rollout(site, Path::new(source), usage::began(site))
    }

    /// The conversation `codex exec` names as it begins, whose rollout is all the worker's own.
    fn worker_usage(&self, site: &Site, log: &Path) -> io::Result<()> {
        let printed = super::printed_last(site, log);
        match codex_chat::begun(&printed).and_then(codex_chat::rollout) {
            Some(rollout) => read_rollout(site, &rollout, None),
            None => Ok(()),
        }
    }
}

/// Take the reading of the rollout at `path`. One read for the first time counts from the moment
/// `since`, from its start without one.
fn read_rollout(site: &Site, path: &Path, since: Option<i64>) -> io::Result<()> {
    let Some(reading) = usage::read_codex(path) else {
        return Ok(());
    };
    let id = usage::transcript_id(path);
    let is_new = !usage::holds(site, &id);
    record_line(site, "codex", "rollout", &id, &reading, true)?;
    if is_new {
        let before = since.and_then(|at| usage::spent_until(path, "rollout", at));
        usage::count_from(site, &id, before.as_deref())?;
    }
    Ok(())
}

/// What stands for the prompt of `codex exec` when it reads it from its standard input.
pub const CODEX_READS_INPUT: &str = "-";

/// The option Codex needs to start in the folder `dir` when that is in no Git repository, as the one
/// that holds a workspace's worktrees is; `None` in a repository.
#[must_use]
pub fn codex_outside_git(dir: &Path) -> Option<String> {
    crate::checkout::git::toplevel(dir)
        .is_none()
        .then(|| "--skip-git-repo-check".to_owned())
}

/// The access arguments every unattended Codex launch shares, background and scheduled alike:
/// the scheduled agent named in `codex.conf` (`SCHEDULE_AGENT`, or `SCHEDULE_AGENT_FULL` when
/// `schedule.codexAccess` is `full`), with `.git` made the project's own. A sandbox the person
/// chose in their Codex settings is kept (no `-s` is passed, full access included); a recorded
/// scope names its sandbox instead. Approvals are always `never`: nobody can answer a prompt.
/// The projects list folder is writable too, so `ns projects add` works inside the sandbox.
#[must_use]
pub fn unattended_args(
    site: &Site,
    project: &Path,
    account: Option<&Path>,
    recorded: Option<&str>,
) -> Vec<String> {
    let full = crate::rules::prefs::pref(site, "schedule", "codexAccess") == "full";
    let chosen = recorded.is_none() && !full && own_sandbox_chosen(project, account);
    let agent = crate::host::hosts::schedule_agent("codex", full);
    let mut args = access_args(&agent, project, recorded, chosen);
    if let Some(folder) =
        crate::project::projects::list_file().and_then(|file| file.parent().map(Path::to_owned))
    {
        args.extend(["--add-dir".to_owned(), folder.display().to_string()]);
    }
    args
}

/// [`unattended_args`] from the scheduled agent's words: everything after `codex exec`, with
/// `.git` resolved under `project`, the recorded sandbox in place of the shipped one, and no
/// sandbox flag at all when the person chose their own.
fn access_args(agent: &str, project: &Path, recorded: Option<&str>, chosen: bool) -> Vec<String> {
    let words: Vec<&str> = agent.split_whitespace().collect();
    let words = match words.as_slice() {
        [_, "exec", rest @ ..] => rest,
        _ => &[],
    };
    let mut args: Vec<String> = Vec::new();
    let mut i = 0;
    while i < words.len() {
        match words[i] {
            "-s" if i + 1 < words.len() => {
                if let Some(sandbox) = recorded {
                    args.extend(["-s".to_owned(), sandbox.to_owned()]);
                } else if !chosen {
                    args.extend(["-s".to_owned(), words[i + 1].to_owned()]);
                }
                i += 2;
            }
            "--add-dir" if i + 1 < words.len() => {
                let dir = if words[i + 1] == ".git" {
                    project.join(".git")
                } else {
                    PathBuf::from(words[i + 1])
                };
                args.extend(["--add-dir".to_owned(), dir.display().to_string()]);
                i += 2;
            }
            word => {
                args.push(word.to_owned());
                i += 1;
            }
        }
    }
    if recorded.is_some() && !args.iter().any(|a| a == "-s") {
        args.splice(
            0..0,
            ["-s".to_owned(), recorded.unwrap_or_default().to_owned()],
        );
    }
    if !args.iter().any(|a| a == "approval_policy=never") {
        args.extend(["-c".to_owned(), "approval_policy=never".to_owned()]);
    }
    if !args
        .iter()
        .any(|a| Path::new(a).file_name().is_some_and(|n| n == ".git"))
    {
        args.extend([
            "--add-dir".to_owned(),
            project.join(".git").display().to_string(),
        ]);
    }
    args
}

/// Whether the person's own Codex settings choose a sandbox: `sandbox_mode`,
/// `default_permissions` or a `profile` at the top of the account's or the project's
/// `config.toml`.
fn own_sandbox_chosen(project: &Path, account: Option<&Path>) -> bool {
    let home = account.map_or_else(|| accounts::settings_folder("codex"), Path::to_owned);
    [home.join("config.toml"), project.join(".codex/config.toml")]
        .iter()
        .any(|file| fs::read_to_string(file).is_ok_and(|text| config_chooses_sandbox(&text)))
}

/// Whether a Codex `config.toml` chooses a sandbox at its top level, before any table.
fn config_chooses_sandbox(text: &str) -> bool {
    text.lines()
        .take_while(|line| !line.trim_start().starts_with('['))
        .any(|line| {
            let line = line.trim();
            ["sandbox_mode", "default_permissions", "profile"]
                .iter()
                .any(|key| {
                    line.strip_prefix(key)
                        .is_some_and(|rest| rest.trim_start().starts_with('='))
                })
        })
}

/// The models Codex's own picker lists, from its catalog.
fn codex_models(text: &str) -> Vec<nightshift_domain::agent_identity::Model> {
    use nightshift_domain::agent_identity::Model;
    let Ok(doc) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    let mut out: Vec<Model> = Vec::new();
    for entry in doc
        .get("models")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
    {
        let field = |key: &str| entry.get(key).and_then(serde_json::Value::as_str);
        let Some(id) = field("slug").filter(|id| crate::host::hosts::worker_name_ok(id)) else {
            continue;
        };
        if field("visibility").is_some_and(|v| v != "list") || out.iter().any(|m| m.id == id) {
            continue;
        }
        out.push(Model {
            label: field("display_name").map(str::to_owned),
            context_window: entry
                .get("context_window")
                .and_then(serde_json::Value::as_u64),
            efforts: entry
                .get("supported_reasoning_levels")
                .and_then(serde_json::Value::as_array)
                .map_or_default(|levels| {
                    levels
                        .iter()
                        .filter_map(|l| l.get("effort").and_then(serde_json::Value::as_str))
                        .map(str::to_owned)
                        .collect()
                }),
            ..Model::discovered(id)
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{access_args, config_chooses_sandbox};
    use std::path::Path;

    const SCHEDULED: &str = "codex exec -s workspace-write -c approval_policy=never --add-dir .git";
    const FULL: &str = "codex exec -s danger-full-access -c approval_policy=never";

    #[test]
    fn background_shares_the_scheduled_access() {
        // Joined the same way the code joins it, so the separator is the
        // platform's own (a backslash on Windows).
        let git = Path::new("/p").join(".git").display().to_string();
        assert_eq!(
            access_args(SCHEDULED, Path::new("/p"), None, false),
            [
                "-s",
                "workspace-write",
                "-c",
                "approval_policy=never",
                "--add-dir",
                git.as_str()
            ]
        );
        assert_eq!(
            access_args(FULL, Path::new("/p"), None, false),
            [
                "-s",
                "danger-full-access",
                "-c",
                "approval_policy=never",
                "--add-dir",
                git.as_str()
            ]
        );
    }

    #[test]
    fn an_own_sandbox_is_kept_and_a_recorded_one_named() {
        let kept = access_args(SCHEDULED, Path::new("/p"), None, true);
        assert!(!kept.iter().any(|a| a == "-s"));
        assert!(kept.iter().any(|a| a == "approval_policy=never"));
        let recorded = access_args(SCHEDULED, Path::new("/p"), Some("read-only"), false);
        assert_eq!(recorded[..2], ["-s", "read-only"]);
    }

    #[test]
    fn only_a_top_level_setting_chooses_a_sandbox() {
        assert!(config_chooses_sandbox(
            "sandbox_mode = \"danger-full-access\"\n"
        ));
        assert!(config_chooses_sandbox(
            "default_permissions = \":workspace\"\n"
        ));
        assert!(!config_chooses_sandbox("approval_policy = \"never\"\n"));
        assert!(!config_chooses_sandbox(
            "[profiles.x]\nsandbox_mode = \"read-only\"\n"
        ));
        assert!(!config_chooses_sandbox("# sandbox_mode = \"read-only\"\n"));
    }
}
