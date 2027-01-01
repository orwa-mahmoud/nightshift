//! Claude Code at hook time: where its plugins and settings are, how it is started and what it says of itself.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::allowance::{self as said, Reading};
use nightshift_domain::control_room::{Conversation, Doing};
use nightshift_domain::conversation_size::ConversationSize;
use serde_json::Value;

use super::{cli, record_line, Held, HooksState, HostAdapter, Places, PLUGIN_KEY};
use crate::crew::worker::{Ask, Refused};
use crate::host::accounts::Settings;
use crate::host::hosts::Listing;
use crate::host::usage;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::project::work_mode::WorkMode;
use crate::rules::verdicts::Verdicts;
use crate::shift::gate_usage;

/// How many of the last lines of a transcript are looked through for the model of a reply.
const MODEL_WITHIN: usize = 400;

/// Take the reading of what the Claude Code transcript `path` gained since the last one. What it
/// held before the shift began, or went on, is not the shift's.
pub(crate) fn read_transcript(site: &Site, path: &Path) -> io::Result<()> {
    let id = usage::transcript_id(path);
    let Some(reading) =
        usage::read_claude(path, &usage::offset(site, &id), &usage::carry(site, &id))
    else {
        return Ok(());
    };
    let is_new = !usage::holds(site, &id);
    record_line(
        site,
        "claude",
        "transcript-incremental",
        &id,
        &reading,
        false,
    )?;
    let before = usage::began(site)
        .filter(|_| is_new)
        .and_then(|at| usage::spent_until(path, "transcript", at));
    match before {
        Some(before) => usage::count_from(site, &id, Some(&before)),
        None => Ok(()),
    }
}

/// Claude Code.
pub struct Claude;

/// Whether a Claude Code settings file in one of `folders` lets commands run unasked.
fn claude_grants(folders: &[&Path]) -> bool {
    folders
        .iter()
        .flat_map(|d| ["settings.local.json", "settings.json"].map(|f| d.join(f)))
        .any(|f| {
            fs::read_to_string(&f).is_ok_and(|t| {
                t.contains("bypassPermissions") || t.contains("allow") || t.contains("\"auto\"")
            })
        })
}

impl HostAdapter for Claude {
    fn project_folders(&self) -> Vec<String> {
        crate::project::projects::claude_folders()
    }

    /// A headless Claude Code run needs its permissions granted in one of the settings files.
    fn schedule_check(&self, project: &Path, home: &Path, _agent: &str) -> Vec<String> {
        let granted = claude_grants(&[&project.join(".claude"), &home.join(".claude")]);
        vec![if granted {
            "OK   headless permissions look granted".to_owned()
        } else {
            "WARN no bypassPermissions/allow in .claude/settings*.json — a headless Claude Code session may stall".to_owned()
        }]
    }

    fn asks_first(&self, project: &Path) -> Option<PathBuf> {
        let config = crate::host::host_checks::claude_config_dir();
        (!claude_grants(&[&project.join(".claude"), &config]))
            .then(crate::host::host_checks::claude_user_settings)
    }

    /// A worker in a worktree Start has yet to make from `project` reads only the settings committed
    /// there, beside the person's own, and its grant is read there as the preflight's permissions
    /// check reads it. In artifact mode the worker works in `project` itself, whatever
    /// `shift.isolation` says.
    fn asks_first_in_shift(&self, site: &Site, project: &Path) -> Option<PathBuf> {
        let works_in_place =
            crate::checkout::work_target::work_mode(site) == Some(WorkMode::Artifact);
        if works_in_place || !crate::host::host_checks::in_new_worktree(site, project) {
            return self.asks_first(project);
        }
        let (grant, _) = crate::host::host_checks::new_worktree_grant(project);
        grant
            .is_none()
            .then(crate::host::host_checks::claude_user_settings)
    }

    /// The session the descriptor's `SESSION_ENV` names.
    fn conversation(&self) -> Option<String> {
        crate::host::hosts::field(self.name(), "SESSION_ENV")?
            .split_whitespace()
            .find_map(|name| crate::system::env::var(name).ok().filter(|v| !v.is_empty()))
    }

    fn names_conversation(&self) -> bool {
        true
    }

    fn conversation_variable(&self) -> Option<String> {
        crate::host::hosts::field(self.name(), "SESSION_ENV")
    }

    /// Claude Code keeps one file for each running process, named by its id.
    fn held_by(&self, at: &Settings, agent: &Held<'_>) -> Vec<Conversation> {
        let sessions = at.folder(self.name()).join("sessions");
        let told = agent.own.iter().find_map(|pid| {
            let text = fs::read_to_string(sessions.join(format!("{pid}.json"))).ok()?;
            serde_json::from_str::<Value>(&text).ok()
        });
        let text = |name: &str| {
            let value = told.as_ref()?.get(name)?.as_str()?;
            (!value.is_empty()).then(|| value.to_owned())
        };
        let given = || {
            agent
                .given(&["--session-id", "--resume", "-r"])
                .map(str::to_owned)
        };
        let Some(id) = text("sessionId").or_else(given) else {
            return Vec::new();
        };
        vec![Conversation {
            title: text("name"),
            folder: text("cwd").or_else(|| agent.folder()),
            doing: match text("status").as_deref() {
                Some("busy") => Doing::Working,
                Some("waiting") => Doing::Waiting,
                Some("idle") => Doing::Idle,
                _ => Doing::Unknown,
            },
            since: told
                .as_ref()
                .and_then(|t| t.get("statusUpdatedAt")?.as_i64()),
            record: self.record_of(at, &id),
            id,
        }]
    }

    fn last_model(&self, record: &Path) -> String {
        let named = crate::record::growing_file::last_to_first(record, |lines| {
            lines.take(MODEL_WITHIN).find_map(|line| {
                let said: Value = serde_json::from_str(&line).ok()?;
                let model = said.get("message")?.get("model")?.as_str()?;
                // What the host itself wrote in a reply's place.
                (!model.starts_with('<')).then(|| model.to_owned())
            })
        });
        let model = named.ok().flatten().unwrap_or_default();
        if model.is_empty() {
            return model;
        }
        nightshift_domain::model_names::shown(&model)
    }

    /// The session's size, from its transcript.
    fn conversation_size(&self) -> Option<ConversationSize> {
        self.conversation_size_of(&self.conversation()?)
    }

    fn conversation_size_of(&self, id: &str) -> Option<ConversationSize> {
        let config = crate::host::host_checks::claude_config_dir();
        crate::host::conversation_size::claude(&config, id)
    }

    fn record_of(&self, at: &Settings, id: &str) -> Option<PathBuf> {
        crate::host::conversation_size::claude_transcript(&at.folder(self.name()), id)
    }

    fn model_named(&self, record: &Path) -> String {
        usage::read_claude(record, "0", "")
            .map_or_default(|reading| usage::model_of_reading(&reading))
    }

    /// The folder the first conversation recorded beside the memories began in: they share a folder.
    fn project_of_memories(&self, folder: &Path) -> Option<String> {
        let recorded = crate::system::fs::paths_in(folder.parent()?).ok()?;
        recorded
            .iter()
            .filter(|path| path.extension().is_some_and(|e| e == "jsonl"))
            .find_map(|path| {
                crate::record::growing_file::first_to_last(path, |lines| {
                    nightshift_domain::told::claude_folder(lines)
                })
                .ok()?
            })
    }

    fn heard(&self, record: &Path) -> io::Result<nightshift_domain::told::Heard> {
        crate::record::growing_file::last_to_first(record, |lines| {
            nightshift_domain::told::claude(lines)
        })
    }

    fn name(&self) -> &'static str {
        "claude"
    }

    /// The install paths `installed_plugins.json` records, the last recorded first.
    fn install_places(&self, at: &Settings) -> Places {
        let root = claude_plugins(at);
        let file = root.join("installed_plugins.json");
        let mut candidates = crate::installed::installs::claude_paths(&file);
        candidates.reverse();
        Places {
            candidates,
            inspected: file.holds_file() || !root.is_there(),
            verify: "Run `claude plugin list` and look for nightshift.".to_owned(),
        }
    }

    /// Claude Code runs the hooks of every enabled plugin; `enabledPlugins` in the person's
    /// settings turns one off.
    fn hooks(&self, at: &Settings, _root: &Path) -> HooksState {
        let settings = at.folder(self.name()).join("settings.json");
        let Ok(text) = fs::read_to_string(&settings) else {
            return HooksState::On;
        };
        let Ok(doc) = serde_json::from_str::<serde_json::Value>(&text) else {
            return HooksState::Unknown;
        };
        let off = doc
            .get("enabledPlugins")
            .and_then(serde_json::Value::as_object)
            .is_some_and(|plugins| {
                let mut ours = plugins
                    .iter()
                    .filter(|(k, _)| k.starts_with(PLUGIN_KEY))
                    .peekable();
                ours.peek().is_some() && ours.all(|(_, on)| on == &serde_json::Value::Bool(false))
            });
        if off {
            HooksState::Off
        } else {
            HooksState::On
        }
    }

    /// The account Claude Code's state file names for the settings folder `env` uses.
    fn listed_account(&self, env: &[(String, String)]) -> Option<String> {
        said::claude_account(&crate::host::host_checks::claude_state_for(env)?)
    }

    /// The CLI has no command that lists models. Its print mode answers an `initialize` control
    /// request with the models the signed-in account may pick, aliases first, before any prompt
    /// is sent; nothing is asked of a model.
    fn list_models(&self, cli: &Path, env: &[(String, String)]) -> Option<Listing> {
        let lines = crate::host::hosts::exchange(
            cli,
            &CLAUDE_CONTROL_ARGS,
            env,
            &format!("{CLAUDE_INITIALIZE}\n"),
            |line| line.contains("\"control_response\""),
        );
        Some(claude_listing(&lines))
    }

    fn worker_command(&self, _site: &Site, ask: &Ask) -> Result<(Vec<String>, String), Refused> {
        if ask.scope != "host-default" {
            return Err(Refused::NoCommand(String::new()));
        }
        let session = if ask.plan {
            String::new()
        } else {
            crate::crew::worker::new_uuid()
        };
        let mut argv = vec![
            cli(self.name()),
            "--add-dir".to_owned(),
            ask.project.display().to_string(),
        ];
        if !session.is_empty() {
            argv.extend(["--session-id".to_owned(), session.clone()]);
        }
        // As a stream it also prints how much of each usage window is used, which no transcript has.
        argv.extend(CLAUDE_STREAM_ARGS.map(str::to_owned));
        argv.push("-p".to_owned());
        Ok((argv, session))
    }

    fn limit_reset(&self, record: &Path) -> i64 {
        crate::host::limits::claude_limit_reset(record)
    }

    fn permissions(&self, site: &Site, target: &Path, v: &mut Verdicts) -> bool {
        crate::host::host_checks::claude_permissions(site, target, v);
        true
    }

    /// Cursor IDE also runs this marketplace plugin: a transcript under `.cursor` is Cursor's.
    fn session_host(&self, transcript: &str) -> &'static str {
        let path = transcript.replace('\\', "/");
        if path.contains("/.cursor/") {
            "cursor"
        } else {
            "claude"
        }
    }

    fn allowance(&self, record: &Path, limited: &[Reading]) -> Vec<Reading> {
        let text = crate::host::allowance::tail(record);
        let mut all = said::claude(text.lines(), limited);
        let written =
            crate::system::fs::written_at(record).unwrap_or_else(crate::system::clock::epoch_now);
        all.extend(said::claude_stream(text.lines(), written));
        all
    }

    /// The desktop app signs its own conversations in and names their account in the environment,
    /// which a worker started from one inherits although it signs in as the CLI does. A key or a
    /// token in the environment stands for an account nothing names.
    fn allowance_account(&self, _site: &Site, _session: &str) -> Option<String> {
        let env = |name: &str| crate::system::env::var(name).unwrap_or_default();
        if CLAUDE_CREDENTIALS.iter().any(|name| !env(name).is_empty()) {
            return None;
        }
        let worker = !env("NIGHTSHIFT_LEASE_NONCE").is_empty();
        if env("CLAUDE_CODE_ENTRYPOINT") == "claude-desktop" && !worker {
            return said::claude_account_of(
                &env("CLAUDE_CODE_ORGANIZATION_UUID"),
                &env("CLAUDE_CODE_ACCOUNT_UUID"),
            );
        }
        said::claude_account(&crate::host::host_checks::claude_state()?)
    }

    /// Claude Code's limit note, its override of a blocking stop hook, or a usage-limit API error.
    fn limit_turn_ended(&self, record: &Path, override_too: bool) -> bool {
        crate::host::limits::claude_limit_turn(record, override_too)
            || crate::host::limits::claude_api_usage_limited(record)
    }

    /// A finished reply, an API error or the person's interrupt ends a transcript's turn.
    fn turn_over(&self, record: &Path) -> Option<bool> {
        is_plain_file(record).then(|| {
            crate::host::limits::claude_turn_over(record)
                || crate::host::limits::claude_owner_paused(record)
        })
    }

    /// Claude Code keeps each subagent's transcript beside the session's own.
    fn live_subagents(&self, transcript: &Path, since: std::time::SystemTime) -> usize {
        crate::host::limits::claude_live_subagents(transcript, since)
    }

    /// The transcript's appended bytes, and each subagent transcript beside it as a segment of
    /// its own, so a child that replays history it did not spend cannot inflate the shift. One an
    /// agent of the shift answers for is charged to that agent, not to this session.
    fn read_usage(&self, site: &Site, _session: &str, source: &str) -> io::Result<()> {
        let transcript = Path::new(source);
        let given = crate::crew::subagent_work::answered_for(site, transcript);
        for (path, agent) in &given {
            usage::hand_over(site, &usage::transcript_id(path))?;
            crate::crew::subagent_work::catch_up(site, agent)?;
        }
        let elsewhere = usage::handed_over(site);
        let mut agents = usage::subagents(transcript);
        agents.retain(|path| !elsewhere.contains(path));
        let mut armed: Vec<&Path> = vec![transcript];
        armed.extend(agents.iter().map(PathBuf::as_path));
        gate_usage::mark_arm(site, &armed)?;
        for path in std::iter::once(transcript).chain(agents.iter().map(PathBuf::as_path)) {
            read_transcript(site, path)?;
        }
        Ok(())
    }
}

/// The environment variables that sign Claude Code in to something other than its own login.
const CLAUDE_CREDENTIALS: [&str; 5] = [
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "CLAUDE_CODE_OAUTH_TOKEN",
    "CLAUDE_CODE_USE_BEDROCK",
    "CLAUDE_CODE_USE_VERTEX",
];

/// Where Claude Code keeps its plugins.
fn claude_plugins(at: &Settings) -> PathBuf {
    crate::system::env::var_os("CLAUDE_CODE_PLUGIN_CACHE_DIR")
        .filter(|v| !v.is_empty())
        .map_or_else(|| at.folder("claude").join("plugins"), PathBuf::from)
}

/// The arguments that make Claude Code print its conversation as it goes, one JSON object a line.
pub const CLAUDE_STREAM_ARGS: [&str; 3] = ["--output-format", "stream-json", "--verbose"];

/// The arguments that open Claude Code's print mode for control requests, keeping no session.
const CLAUDE_CONTROL_ARGS: [&str; 7] = [
    "-p",
    "--input-format",
    "stream-json",
    "--output-format",
    "stream-json",
    "--verbose",
    "--no-session-persistence",
];

/// The control request Claude Code answers with what a session may use.
const CLAUDE_INITIALIZE: &str = r#"{"type":"control_request","request_id":"nightshift-models","request":{"subtype":"initialize"}}"#;

/// The model entry that stands for the CLI's own default rather than naming a model.
const CLAUDE_DEFAULT_ENTRY: &str = "default";

/// The suffix of a Claude Code model id that runs it with a one-million-token window.
const CLAUDE_LONG_CONTEXT: &str = "[1m]";

const LONG_CONTEXT_TOKENS: u64 = 1_000_000;

/// The name Claude Code's own picker shows for a model: the start of its description, such as
/// "Opus 5.5", when that names the model; else its display name.
fn claude_label(display_name: Option<String>, description: Option<&str>) -> Option<String> {
    let name = display_name?;
    let versioned = description
        .and_then(|d| d.split(" · ").next())
        .map(str::trim)
        .filter(|first| first.starts_with(name.as_str()) && first.len() > name.len());
    Some(versioned.map_or(name, str::to_owned))
}

/// The models and the provider in Claude Code's answer to `initialize`.
fn claude_listing(lines: &[String]) -> Listing {
    use nightshift_domain::agent_identity::Model;
    let answer = lines
        .iter()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .find_map(|v| v.pointer("/response/response").cloned());
    let Some(answer) = answer else {
        return Listing::default();
    };
    let text = |v: &serde_json::Value, key: &str| {
        v.get(key)
            .and_then(serde_json::Value::as_str)
            .filter(|t| !t.is_empty())
            .map(str::to_owned)
    };
    let listed = answer.get("models").and_then(serde_json::Value::as_array);
    let default_resolves_to = listed
        .and_then(|all| {
            all.iter()
                .find(|m| text(m, "value").as_deref() == Some(CLAUDE_DEFAULT_ENTRY))
        })
        .and_then(|m| text(m, "resolvedModel"));
    let mut models: Vec<Model> = Vec::new();
    for entry in listed.into_iter().flatten() {
        let Some(id) = text(entry, "value") else {
            continue;
        };
        if id == CLAUDE_DEFAULT_ENTRY
            || !crate::host::hosts::worker_name_ok(&id)
            || models.iter().any(|m| m.id == id)
        {
            continue;
        }
        let efforts = entry
            .get("supportedEffortLevels")
            .and_then(serde_json::Value::as_array)
            .map_or_default(|levels| {
                levels
                    .iter()
                    .filter_map(|l| l.as_str().map(str::to_owned))
                    .collect()
            });
        let resolves_to = text(entry, "resolvedModel");
        // The first entry that resolves to what the default resolves to is the default by name.
        let default = default_resolves_to.is_some()
            && resolves_to == default_resolves_to
            && !models.iter().any(|m| m.default);
        models.push(Model {
            label: claude_label(
                text(entry, "displayName"),
                text(entry, "description").as_deref(),
            ),
            context_window: id
                .ends_with(CLAUDE_LONG_CONTEXT)
                .then_some(LONG_CONTEXT_TOKENS),
            efforts,
            default,
            full_name: resolves_to
                .filter(|name| *name != id && crate::host::hosts::worker_name_ok(name)),
            ..Model::discovered(&id)
        });
    }
    Listing {
        models,
        // `firstParty` is the CLI's own provider, which the descriptor names.
        provider: answer
            .get("account")
            .and_then(|a| text(a, "apiProvider"))
            .filter(|p| p != "firstParty"),
    }
}

#[cfg(test)]
mod tests {
    use super::claude_listing;

    /// Claude Code's own picker names each model with its version and marks the 1M window.
    #[test]
    fn claude_models_carry_the_version_and_the_long_window_their_picker_shows() {
        let answer = r#"{"type":"control_response","response":{"subtype":"success","response":{"models":[
            {"value":"default","resolvedModel":"claude-opus-5-5","displayName":"Default (recommended)","description":"Use the default model (currently Opus 5.5)"},
            {"value":"opus","resolvedModel":"claude-opus-5-5","displayName":"Opus","description":"Opus 5.5 · Best for everyday, complex tasks","supportedEffortLevels":["low","high"]},
            {"value":"fable[1m]","resolvedModel":"claude-fable-5-2","displayName":"Fable","description":"Fable 5.2 · Most capable"},
            {"value":"sonnet","resolvedModel":"claude-sonnet-5-5","displayName":"Sonnet"},
            {"value":"claude-opus-5","resolvedModel":"claude-opus-5","displayName":"Opus 5"}
        ],"account":{"apiProvider":"firstParty"}}}}"#
            .replace('\n', "");
        let listing = claude_listing(&[answer]);
        let shown: Vec<(&str, Option<&str>, Option<u64>, bool)> = listing
            .models
            .iter()
            .map(|m| {
                (
                    m.id.as_str(),
                    m.label.as_deref(),
                    m.context_window,
                    m.default,
                )
            })
            .collect();
        assert_eq!(
            shown,
            [
                ("opus", Some("Opus 5.5"), None, true),
                ("fable[1m]", Some("Fable 5.2"), Some(1_000_000), false),
                ("sonnet", Some("Sonnet"), None, false),
                ("claude-opus-5", Some("Opus 5"), None, false),
            ]
        );
        let full_names: Vec<Option<&str>> = listing
            .models
            .iter()
            .map(|m| m.full_name.as_deref())
            .collect();
        assert_eq!(
            full_names,
            [
                Some("claude-opus-5-5"),
                Some("claude-fable-5-2"),
                Some("claude-sonnet-5-5"),
                None,
            ]
        );
    }
}
