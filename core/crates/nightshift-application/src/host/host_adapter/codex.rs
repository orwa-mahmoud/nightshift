//! Codex at hook time: where its plugins and settings are, how it is started and what it says of itself.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::allowance::{self as said, Reading};
use nightshift_domain::codex_rollout;
use nightshift_domain::control_room::{Conversation, Doing};
use nightshift_domain::conversation_size::ConversationSize;

use super::{cli, codex_trust, record_line, Held, HooksState, HostAdapter, Places, PLUGIN_KEY};
use crate::crew::worker::{Ask, Refused};
use crate::host::accounts::{self, Settings};
use crate::host::codex_chat;
use crate::host::hosts::Listing;
use crate::host::usage;
use crate::project::site::Site;
use crate::rules::verdicts::Verdicts;
use crate::shift::gate_usage;

/// The variable that names the thread to what its agent runs.
const THREAD: &str = "CODEX_THREAD_ID";

/// The thread that a process which holds `path` open works. Codex unpacks a rollout before it goes on
/// with the thread, so one that reads a packed rollout works none.
fn worked_thread(path: &Path) -> Option<String> {
    if codex_rollout::is_packed(path) {
        return None;
    }
    codex_rollout::thread_of(path.file_name()?.to_str()?).map(str::to_owned)
}

/// The folder a rollout's first line says its thread works in.
pub(crate) fn rollout_folder(record: &Path) -> Option<String> {
    let first = crate::record::growing_file::first_to_last(record, |lines| lines.next()).ok()??;
    let begun: serde_json::Value = serde_json::from_str(&first).ok()?;
    begun["payload"]["cwd"].as_str().map(str::to_owned)
}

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

    fn shows_offer_itself(&self) -> bool {
        true
    }

    /// A command an agent of Codex runs carries the conversation's thread id, which names its
    /// rollout. The variable is named here and not in `codex.conf`'s `SESSION_ENV`, which would
    /// also make it the session a command is bound to (`hosts::bound_session`).
    fn conversation(&self) -> Option<String> {
        crate::system::env::var(THREAD).ok()
    }

    fn names_conversation(&self) -> bool {
        true
    }

    fn conversation_variable(&self) -> Option<String> {
        Some(THREAD.to_owned())
    }

    /// Codex keeps the rollout of each thread it holds open.
    fn held_by(&self, _at: &Settings, agent: &Held<'_>) -> Vec<Conversation> {
        agent
            .open_records(worked_thread)
            .into_iter()
            .map(|(id, record)| Conversation {
                id,
                title: None,
                folder: rollout_folder(&record).or_else(|| agent.folder()),
                doing: match self.turn_over(&record) {
                    Some(true) => Doing::Idle,
                    Some(false) => Doing::Working,
                    None => Doing::Unknown,
                },
                since: super::written_at(&record),
                record: Some(record),
            })
            .collect()
    }

    fn conversation_size(&self) -> Option<ConversationSize> {
        self.conversation_size_of(&self.conversation()?)
    }

    fn conversation_size_of(&self, id: &str) -> Option<ConversationSize> {
        let home = accounts::settings_folder(self.name());
        crate::host::conversation_size::codex(&home, id)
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

    /// The `ChatGPT` account Codex's auth file names for the settings folder `env` uses.
    fn listed_account(&self, env: &[(String, String)]) -> Option<String> {
        if env
            .iter()
            .any(|(name, value)| name == "CODEX_API_KEY" && !value.is_empty())
            || crate::system::env::var_os("CODEX_API_KEY").is_some_and(|key| !key.is_empty())
        {
            return None;
        }
        let home = env
            .iter()
            .find_map(|(name, value)| {
                (name == "CODEX_HOME" && !value.is_empty()).then(|| PathBuf::from(value))
            })
            .unwrap_or_else(|| accounts::settings_folder(self.name()));
        let text = fs::read_to_string(home.join("auth.json")).ok()?;
        said::codex_account(&serde_json::from_str(&text).ok()?)
    }

    /// `codex debug models` prints the model catalog as JSON; the models its own picker lists are
    /// the ones kept, in the catalog's order.
    fn said(
        &self,
        session: &str,
        settings: &Path,
        before: Option<&str>,
    ) -> Option<std::io::Result<nightshift_domain::said::Part>> {
        Some(crate::host::codex_chat::said(session, settings, before))
    }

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
        // The project goes on the person's list here, outside the sandbox, so the worker's
        // `ns projects add` finds it already listed and writes nothing: the list sits in
        // Nightshift's user folder, and no part of that folder is opened to the worker.
        if !ask.plan {
            if let Err(why) = crate::project::projects::remember(ask.project) {
                eprintln!("ns: {why}");
            }
        }
        let work = crate::checkout::work_target::work_target(site).ok();
        // The repository may sit inside the project, at the work target: its `.git` is the
        // one the sandbox protects, so that is the one made writable.
        let git = work.as_deref().unwrap_or(ask.project).join(".git");
        let mut argv = vec![cli(self.name()), "exec".to_owned()];
        argv.extend(unattended_args(
            site,
            ask.project,
            ask.account,
            recorded,
            &git,
        ));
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
/// `schedule.codexAccess` is `full`), with `git`, the work target's `.git`, made writable. A
/// sandbox the person chose in their Codex settings is kept (no `-s` is passed, full access
/// included); a recorded scope names its sandbox instead. Approvals are always `never`: nobody
/// can answer a prompt. Nothing else is opened: in particular not the folder holding the
/// projects list, which also holds `agents.json`, `schedules/` and the app's own data. The
/// launcher puts the project on that list before the worker starts, so the worker's
/// `ns projects add` finds it already listed and writes nothing.
#[must_use]
pub fn unattended_args(
    site: &Site,
    project: &Path,
    account: Option<&Path>,
    recorded: Option<&str>,
    git: &Path,
) -> Vec<String> {
    let full = crate::rules::prefs::pref(site, "schedule", "codexAccess") == "full";
    let chosen = recorded.is_none() && !full && own_sandbox_chosen(project, account);
    let agent = crate::host::hosts::schedule_agent("codex", full);
    access_args(&agent, git, recorded, chosen)
}

/// [`unattended_args`] from the scheduled agent's words: everything after `codex exec`, with
/// `.git` taken as `git`, the recorded sandbox in place of the shipped one, and no sandbox
/// flag at all when the person chose their own. The only folder made writable is `git`.
fn access_args(agent: &str, git: &Path, recorded: Option<&str>, chosen: bool) -> Vec<String> {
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
                if let Some(sandbox) = recorded.or((!chosen).then_some(words[i + 1])) {
                    args.extend(["-s".to_owned(), sandbox.to_owned()]);
                }
                i += 2;
            }
            "--add-dir" if i + 1 < words.len() => {
                let dir = if words[i + 1] == ".git" {
                    git.to_owned()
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
        args.extend(["--add-dir".to_owned(), git.display().to_string()]);
    }
    args
}

/// [`unattended_args`] as `codex exec resume` can carry them: it takes no `-s` and no
/// `--add-dir`, so the sandbox and the writable folders go as config words instead,
/// `sandbox_mode` and `sandbox_workspace_write.writable_roots`. Without the second, `.git`
/// stays protected after a revival and the revived session cannot commit. Codex reads the
/// `-c` value as TOML, so the folders are a TOML array of quoted paths. Under a permission
/// profile the person chose with `default_permissions` the legacy roots are ignored, not
/// applied over it, so carrying them changes nothing there.
#[must_use]
pub fn resume_args(access: &[String]) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    let mut roots: Vec<String> = Vec::new();
    let mut words = access.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "-s" => {
                if let Some(mode) = words.next() {
                    args.extend(["-c".to_owned(), format!("sandbox_mode=\"{mode}\"")]);
                }
            }
            "--add-dir" => {
                if let Some(dir) = words.next() {
                    roots.push(format!(
                        "\"{}\"",
                        dir.replace('\\', "\\\\").replace('"', "\\\"")
                    ));
                }
            }
            _ => args.push(word.clone()),
        }
    }
    if !roots.is_empty() {
        args.extend([
            "-c".to_owned(),
            format!(
                "sandbox_workspace_write.writable_roots=[{}]",
                roots.join(",")
            ),
        ]);
    }
    args
}

/// Whether the person's own Codex settings choose a sandbox, in the account's or the
/// project's `config.toml`: `sandbox_mode` or `default_permissions` at the top level
/// (`default_permissions` names a permission profile, Codex's newer sandbox choice:
/// <https://learn.chatgpt.com/docs/permissions>), or a top-level `profile` whose named
/// `[profiles.<name>]` table sets a `sandbox_mode`. A profile that sets only a model, say,
/// chooses no sandbox: passing no `-s` for it would leave Codex's own default in charge and
/// the worker could not write. The profile may be named in one file and defined in the
/// other, as Codex layers the two.
fn own_sandbox_chosen(project: &Path, account: Option<&Path>) -> bool {
    let home = account.map_or_else(|| accounts::settings_folder("codex"), Path::to_owned);
    let read: Vec<SandboxChoice> = [home.join("config.toml"), project.join(".codex/config.toml")]
        .iter()
        .filter_map(|file| fs::read_to_string(file).ok())
        .map(|text| sandbox_choice(&text))
        .collect();
    read.iter().any(|choice| choice.direct)
        || read
            .iter()
            .filter_map(|choice| choice.profile.as_ref())
            .any(|name| {
                read.iter()
                    .any(|choice| choice.profiles_with_sandbox.contains(name))
            })
}

/// What one Codex `config.toml` says about the sandbox: a direct top-level choice, the
/// profile it names, and the profiles whose tables set a sandbox.
struct SandboxChoice {
    direct: bool,
    profile: Option<String>,
    profiles_with_sandbox: Vec<String>,
}

/// Read [`SandboxChoice`] from a Codex `config.toml`, line by line: top-level keys before
/// the first table, then each `[profiles.<name>]` table's own keys.
fn sandbox_choice(text: &str) -> SandboxChoice {
    let mut choice = SandboxChoice {
        direct: false,
        profile: None,
        profiles_with_sandbox: Vec::new(),
    };
    // The table the lines now belong to: none at the top, a profile by name, or another.
    let mut table: Option<Option<String>> = None;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            table = Some(profile_table(line));
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim().trim_matches('"').trim_matches('\'');
        match &table {
            None => match key {
                "sandbox_mode" | "default_permissions" => choice.direct = true,
                "profile" => choice.profile = quoted(value),
                _ => {}
            },
            Some(Some(name)) if key == "sandbox_mode" => {
                choice.profiles_with_sandbox.push(name.clone());
            }
            _ => {}
        }
    }
    choice
}

/// The profile a table header names, `[profiles.<name>]`; `None` for any other table,
/// a profile's own subtable included.
fn profile_table(header: &str) -> Option<String> {
    let inner = header
        .strip_prefix('[')?
        .split(']')
        .next()?
        .trim()
        .strip_prefix("profiles.")?
        .trim();
    let name = inner.trim_matches('"').trim_matches('\'');
    (!name.is_empty() && !name.contains('.')).then(|| name.to_owned())
}

/// The first quoted string in a TOML value, as `profile = "work"` gives `work`.
fn quoted(value: &str) -> Option<String> {
    let value = value.trim();
    let quote = value.chars().next().filter(|c| *c == '"' || *c == '\'')?;
    value[1..].split(quote).next().map(str::to_owned)
}

/// Whether one Codex `config.toml` on its own chooses a sandbox, as [`own_sandbox_chosen`]
/// reads the account's and the project's together.
#[cfg(test)]
fn config_chooses_sandbox(text: &str) -> bool {
    let choice = sandbox_choice(text);
    choice.direct
        || choice
            .profile
            .is_some_and(|name| choice.profiles_with_sandbox.contains(&name))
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
    use super::{access_args, config_chooses_sandbox, resume_args};
    use std::path::Path;

    const SCHEDULED: &str = "codex exec -s workspace-write -c approval_policy=never --add-dir .git";
    const FULL: &str = "codex exec -s danger-full-access -c approval_policy=never";

    /// The folders a launch makes writable: the work target's `.git` and nothing else, in
    /// particular not the folder holding the projects list. A repository inside the
    /// project is the work target, so its `.git` is the one named, not the project's.
    #[test]
    fn a_launch_makes_only_the_work_targets_git_writable() {
        // Joined the same way the code joins it, so the separator is the
        // platform's own (a backslash on Windows).
        let git = Path::new("/p/repo").join(".git");
        let git_text = git.display().to_string();
        for agent in [SCHEDULED, FULL] {
            let args = access_args(agent, &git, None, false);
            let writable: Vec<&String> = args
                .windows(2)
                .filter(|pair| pair[0] == "--add-dir")
                .map(|pair| &pair[1])
                .collect();
            assert_eq!(writable, [&git_text]);
        }
        assert_eq!(
            access_args(SCHEDULED, &git, None, false),
            [
                "-s",
                "workspace-write",
                "-c",
                "approval_policy=never",
                "--add-dir",
                git_text.as_str()
            ]
        );
    }

    /// The words a resume carries: no `-s` and no `--add-dir`, which `exec resume` does
    /// not take, and the writable folders as a `writable_roots` config word, so a revived
    /// session can still commit.
    #[test]
    fn a_resume_carries_the_writable_folders_as_config_words() {
        let git = Path::new("/p/repo").join(".git");
        let access = access_args(SCHEDULED, &git, None, false);
        let resumed = resume_args(&access);
        assert!(!resumed.iter().any(|a| a == "-s" || a == "--add-dir"));
        assert!(resumed
            .windows(2)
            .any(|pair| pair[0] == "-c" && pair[1] == "sandbox_mode=\"workspace-write\""));
        assert!(resumed
            .windows(2)
            .any(|pair| pair[0] == "-c" && pair[1] == "approval_policy=never"));
        // The path as TOML reads it: backslashes doubled, as on Windows.
        let root = git.display().to_string().replace('\\', "\\\\");
        assert!(resumed.windows(2).any(|pair| {
            pair[0] == "-c"
                && pair[1] == format!("sandbox_workspace_write.writable_roots=[\"{root}\"]")
        }));
    }

    #[test]
    fn an_own_sandbox_is_kept_and_a_recorded_one_named() {
        let git = Path::new("/p").join(".git");
        let kept = access_args(SCHEDULED, &git, None, true);
        assert!(!kept.iter().any(|a| a == "-s"));
        assert!(kept.iter().any(|a| a == "approval_policy=never"));
        let recorded = access_args(SCHEDULED, &git, Some("read-only"), false);
        assert_eq!(recorded[..2], ["-s", "read-only"]);
    }

    /// A profile is a chosen sandbox only when its table sets one. A profile setting only
    /// a model chooses none, and neither does a profile nobody selected.
    #[test]
    fn a_profile_chooses_a_sandbox_only_when_its_table_sets_one() {
        assert!(config_chooses_sandbox(
            "profile = \"work\"\n[profiles.work]\nsandbox_mode = \"read-only\"\n"
        ));
        assert!(!config_chooses_sandbox(
            "profile = \"work\"\n[profiles.work]\nmodel = \"gpt-5\"\n"
        ));
        assert!(!config_chooses_sandbox(
            "[profiles.work]\nsandbox_mode = \"read-only\"\n"
        ));
        assert!(!config_chooses_sandbox("profile = \"work\"\n"));
        // Another profile's sandbox is not the selected one's.
        assert!(!config_chooses_sandbox(
            "profile = \"work\"\n[profiles.other]\nsandbox_mode = \"read-only\"\n[profiles.work]\nmodel = \"gpt-5\"\n"
        ));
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
        assert!(!config_chooses_sandbox("# sandbox_mode = \"read-only\"\n"));
    }
}
