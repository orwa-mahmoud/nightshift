//! What each host does differently at hook time, behind one trait. The shared hooks ask the
//! adapter and never name a host; a new host is one more adapter and its descriptor.

mod codex_trust;
mod cursor;

pub use cursor::{
    cursor_launch, cursor_model_missing, cursor_model_safe, cursor_resume_command, cursor_store,
    cursor_worker_id, cursor_worker_ran, cursor_worker_write, CursorLaunch, CursorStore,
};

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::allowance::{self as said, Reading};

use crate::fence::lease_pid_live;
use crate::hosts::{Listing, Registration};
use crate::lease;
use crate::shift_records::session_line;
use crate::site::Site;
use crate::state_dir::is_plain_file;
use crate::verdicts::Verdicts;
use crate::worker::{Ask, Refused};
use crate::{gate_usage, usage};

/// Hook-time behaviour that differs between hosts. Every method has the behaviour most hosts
/// share; an adapter overrides only what its host does differently.
pub trait HostAdapter {
    /// The host's descriptor name.
    fn name(&self) -> &'static str;

    /// Whether this copy stands down for a conversation another host owns (`transcript` is the
    /// conversation's transcript path).
    fn stands_down(&self, _site: &Site, _transcript: &str) -> bool {
        false
    }

    /// Whether a stop with this status is the owner's own stop button: released without
    /// reinjecting or clocking out.
    fn stop_released(&self, _stop_status: &str) -> bool {
        false
    }

    /// Whether `session` is a conversation the shift has moved away from.
    fn stale_origin(&self, _site: &Site, _session: &str) -> bool {
        false
    }

    /// What a conversation the shift moved away from is told; `None` when it cannot be said.
    fn stale_origin_message(&self, _site: &Site, _workspace: &Path) -> Option<String> {
        None
    }

    /// Whether a prompt typed into a conversation the shift moved away from still goes through.
    fn prompt_allowed_at_stale_origin(&self, _prompt: &str) -> bool {
        true
    }

    /// Whose session end is the owner's hand on the door, for a host that decides it itself:
    /// `Some(true)` this session's, `Some(false)` not; `None` leaves it to the shared rule.
    fn session_end_owner(&self, _site: &Site, _session: &str) -> Option<bool> {
        None
    }

    /// The host a conversation the gate is about to record belongs to, from where its
    /// transcript lives.
    fn session_host(&self, _transcript: &str) -> &'static str {
        self.name()
    }

    /// Whether the host's own record says the turn ended at its usage limit and nothing
    /// continued it, so blocking the stop would only spend the grace on re-prompts. `override_too`
    /// also counts the host overriding a stop hook that kept blocking.
    fn limit_turn_ended(&self, _record: &Path, _override_too: bool) -> bool {
        false
    }

    /// Whether the turn the host's own record ends with is over, a person's interrupt included;
    /// `None` when there is no record to read, or the host keeps none that says.
    fn turn_over(&self, _record: &Path) -> Option<bool> {
        None
    }

    /// How many of the session's own subagents are still at work, by the host's own record of
    /// them, counting only those that wrote since `since`. A coordinator waiting on them has not
    /// stopped working: the host wakes it when they report.
    fn live_subagents(&self, _transcript: &Path, _since: std::time::SystemTime) -> usize {
        0
    }

    /// Take one usage reading from wherever this host keeps its figures: the transcript the
    /// payload names, or the payload itself (`source`). A host that reports nothing reads nothing.
    ///
    /// # Errors
    /// A reading could not be recorded.
    fn read_usage(&self, _site: &Site, _session: &str, _source: &str) -> io::Result<()> {
        Ok(())
    }

    /// What `record`, a conversation's own record or a headless worker's output, says is left of
    /// the host's subscription, oldest first. `limited` holds the refusals already on record,
    /// which a later reply may lift. A host that says nothing gives nothing.
    fn allowance(&self, _record: &Path, _limited: &[Reading]) -> Vec<Reading> {
        Vec::new()
    }

    /// The digest of the account `session` draws on, asked from inside that session's own hooks.
    /// `None` when the host's records do not settle it.
    fn allowance_account(&self, _site: &Site, _session: &str) -> Option<String> {
        None
    }

    /// What this host records after a pulse of the conversation that owns the shift.
    ///
    /// # Errors
    /// The record could not be written.
    fn after_pulse(&self, _site: &Site) -> io::Result<()> {
        Ok(())
    }

    /// Record a finished headless worker's usage from its output `log`, where only the log
    /// carries it.
    ///
    /// # Errors
    /// The reading could not be recorded.
    fn worker_usage(&self, _site: &Site, _log: &Path) -> io::Result<()> {
        Ok(())
    }

    /// The schedule preflight's lines for this host: whether a headless start of `agent` in
    /// `project` (the task root `home`) can work unattended.
    fn schedule_check(&self, _project: &Path, _home: &Path, _agent: &str) -> Vec<String> {
        Vec::new()
    }

    /// The settings file that has this host ask before it runs a command in `project`, when it
    /// does. A worker in the background has nobody to answer, so its commands are refused. `None`
    /// when they run, or when the host keeps no record that says.
    fn asks_first(&self, _project: &Path) -> Option<PathBuf> {
        None
    }

    /// Where this host keeps the Nightshift copies it installed for the person whose home is
    /// `home`, best first, and whether those places could be looked at. A host that says nothing
    /// cannot be inspected.
    fn install_places(&self, _home: &Path) -> Places {
        Places::default()
    }

    /// Whether this host runs the hooks of the copy at `root`, from the host's own record for
    /// that copy; another host's copy and a cache the host no longer uses say nothing.
    fn hooks(&self, _home: &Path, _root: &Path) -> HooksState {
        HooksState::Unknown
    }

    /// The models the CLI at `cli` lists with `env` added to its environment, without spending
    /// tokens; `None` when the host has no list. The descriptor's `MODELS_ARGS` is the list most
    /// hosts have.
    fn list_models(&self, cli: &Path, env: &[(String, String)]) -> Option<Listing> {
        let args = crate::hosts::field(self.name(), "MODELS_ARGS").filter(|a| !a.is_empty())?;
        let text = crate::hosts::probe_with(&cli.display().to_string(), &args, false, env);
        Some(Listing {
            models: crate::hosts::listed_models(&text),
            provider: None,
        })
    }

    /// The command line of a headless worker for `ask`, and the session it names when the host
    /// lets one be named. The CLI reads its prompt from its standard input, and takes options after
    /// what is here. With `ask.plan` nothing is started or minted.
    ///
    /// # Errors
    /// The host has no headless launch at that scope.
    fn worker_command(&self, _site: &Site, _ask: &Ask) -> Result<(Vec<String>, String), Refused> {
        Err(Refused::NoCommand(String::new()))
    }

    /// When the usage limit `record` shows resets, in epoch seconds; 0 when unknown. Most hosts
    /// write the reset into the record itself.
    fn limit_reset(&self, record: &Path) -> i64 {
        crate::coordinator::reported_reset(record)
    }

    /// What kind of id `session` is, for a host whose watchman may resume only some of its ids:
    /// `resumable`, `missing`, or the kind that must not be resumed. `None` when the host resumes
    /// any recorded session.
    fn identity_kind(&self, _session: &str) -> Option<&'static str> {
        None
    }

    /// Start's note on what a headless worker or revival of this host may do. `false` when the
    /// host has none.
    fn permissions(&self, _site: &Site, _target: &Path, _v: &mut Verdicts) -> bool {
        false
    }

    /// The folders this host's own records name as projects it has worked in, for the app's list
    /// of projects a person can add.
    fn project_folders(&self) -> Vec<String> {
        Vec::new()
    }

    /// A hooks file a project can keep for this host, relative to the project, and the pattern of
    /// Nightshift's own hook scripts inside it: beside an installed copy, such a file runs the
    /// hooks a second time. `None` when the host reads no hooks file from a project.
    fn project_hooks(&self) -> Option<(&'static str, &'static str)> {
        None
    }
}

/// Where a host keeps its Nightshift copies.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Places {
    /// Folders that may hold a copy, the one the host would use first.
    pub candidates: Vec<PathBuf>,
    /// Whether the host's record of its plugins could be read. When it could not, no copy found
    /// means nothing is known, not that none is installed.
    pub inspected: bool,
    /// How a person checks for themselves when the record cannot be read.
    pub verify: String,
}

/// Whether a host runs a copy's hooks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HooksState {
    /// The host's record says the copy is enabled and its hooks allowed.
    On,
    /// The host's record says the copy is disabled.
    Off,
    /// The host keeps no record this can read.
    Unknown,
}

/// Whether `host` runs the hooks of its copy at `root`: what the host's own record says, and, where
/// it keeps none this can read, whether a hook of that copy's version has run in a project on the
/// person's list.
#[must_use]
pub fn hooks_state(adapter: &dyn HostAdapter, host: &str, home: &Path, root: &Path) -> HooksState {
    match adapter.hooks(home, root) {
        HooksState::Unknown if seen_running(host, &crate::plugin::version(root, Some(host))) => {
            HooksState::On
        }
        state => state,
    }
}

/// Whether a project on the person's list recorded a hook of `host` answered by a copy of
/// `version`.
fn seen_running(host: &str, version: &str) -> bool {
    if version.is_empty() || version == "unknown" {
        return false;
    }
    crate::projects::paths()
        .unwrap_or_default()
        .iter()
        .any(|path| {
            crate::site::Site::open(Path::new(path), None)
                .ok()
                .and_then(|site| site.path("hook-copies"))
                .and_then(|file| fs::read_to_string(file).ok())
                .is_some_and(|text| {
                    text.lines().any(|line| {
                        let f: Vec<&str> = line.split('\t').collect();
                        f.get(1) == Some(&host) && f.get(4) == Some(&version)
                    })
                })
        })
}

impl HooksState {
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::On => "on",
            Self::Off => "off",
            Self::Unknown => "unknown",
        }
    }
}

/// The CLI a host's descriptor names, as the first word of a command line.
fn cli(host: &str) -> String {
    crate::hosts::field(host, "BIN").unwrap_or_default()
}

/// The plugin id a host's own records file Nightshift under, before the marketplace.
const PLUGIN_KEY: &str = "nightshift@";

/// Record the usage of the shift's headless worker once it has ended: its host and log from the
/// worker-result record, else the session record's host and the shift's worker output. A failure is
/// named on stderr; it never stops the clock-out.
pub fn worker_usage_record(site: &Site) {
    let result = site.path("worker-result").filter(|p| is_plain_file(p));
    let field = |name: &str| {
        result
            .as_ref()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|t| {
                t.lines()
                    .filter_map(|l| l.strip_prefix(&format!("{name}=")).map(str::to_owned))
                    .next_back()
            })
            .unwrap_or_default()
    };
    let mut host = field("host");
    if host.is_empty() {
        host = session_line(site, 5);
    }
    let log = {
        let named = field("output");
        if named.is_empty() {
            site.path("worker-output").unwrap_or_default()
        } else {
            PathBuf::from(named)
        }
    };
    if host.is_empty() || !is_plain_file(&log) {
        return;
    }
    if let Some(adapter) = for_host(&host) {
        if let Err(e) = adapter.worker_usage(site, &log) {
            eprintln!("nightshift: the worker's usage was not recorded: {e}");
        }
        let session = session_line(site, 1);
        if let Err(e) = crate::allowance::observe_output(site, adapter, &session, &log) {
            eprintln!("nightshift: the worker's allowance was not recorded: {e}");
        }
    }
}

/// Record one reading `line` (fields, offset, model, generation, carry, tab-separated) as `source`
/// for `id`, with the reading's own offset and carry unless `fixed` overrides them.
fn record_line(
    site: &Site,
    host: &str,
    source: &str,
    id: &str,
    line: &str,
    fixed: bool,
) -> io::Result<()> {
    let cells: Vec<&str> = line.split('\t').collect();
    let cell = |n: usize| cells.get(n).copied().unwrap_or("");
    // A reading with nothing new in it has nothing to record.
    if id.is_empty() || cell(0).is_empty() {
        return Ok(());
    }
    usage::record(
        site,
        &nightshift_domain::usage::Reading {
            host,
            model: cell(2),
            source,
            id,
            offset: if fixed { "0" } else { cell(1) },
            fields: cell(0),
            carry: if fixed { "" } else { cell(4) },
        },
    )
}

/// Take the reading of what the Claude Code transcript `path` gained since the last one.
pub(crate) fn read_transcript(site: &Site, path: &Path) -> io::Result<()> {
    let id = usage::transcript_id(path);
    let Some(reading) =
        usage::read_claude(path, &usage::offset(site, &id), &usage::carry(site, &id))
    else {
        return Ok(());
    };
    record_line(
        site,
        "claude",
        "transcript-incremental",
        &id,
        &reading,
        false,
    )
}

/// Claude Code.
pub struct Claude;
/// Codex.
pub struct Codex;
/// Cursor.
pub struct Cursor;
/// Antigravity.
pub struct Antigravity;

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
        crate::projects::claude_folders()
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
        let config = crate::host_checks::claude_config_dir();
        (!claude_grants(&[&project.join(".claude"), &config]))
            .then(crate::host_checks::claude_user_settings)
    }

    fn name(&self) -> &'static str {
        "claude"
    }

    /// The install paths `installed_plugins.json` records, the last recorded first.
    fn install_places(&self, home: &Path) -> Places {
        let root = claude_plugins(home);
        let file = root.join("installed_plugins.json");
        let mut candidates = crate::installs::claude_paths(&file);
        candidates.reverse();
        Places {
            candidates,
            inspected: file.is_file() || !root.exists(),
            verify: "Run `claude plugin list` and look for nightshift.".to_owned(),
        }
    }

    /// Claude Code runs the hooks of every enabled plugin; `enabledPlugins` in the person's
    /// settings turns one off.
    fn hooks(&self, home: &Path, _root: &Path) -> HooksState {
        let settings = std::env::var_os("CLAUDE_CONFIG_DIR")
            .filter(|v| !v.is_empty())
            .map_or_else(|| home.join(".claude"), PathBuf::from)
            .join("settings.json");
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

    /// The CLI has no command that lists models. Its print mode answers an `initialize` control
    /// request with the models the signed-in account may pick, aliases first, before any prompt
    /// is sent; nothing is asked of a model.
    fn list_models(&self, cli: &Path, env: &[(String, String)]) -> Option<Listing> {
        let lines = crate::hosts::exchange(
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
            crate::worker::new_uuid()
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
        crate::limits::claude_limit_reset(record)
    }

    fn permissions(&self, site: &Site, target: &Path, v: &mut Verdicts) -> bool {
        crate::host_checks::claude_permissions(site, target, v);
        true
    }

    /// Cursor IDE also runs the Claude marketplace hooks: inside a Cursor conversation (a
    /// transcript under `.cursor`, or a session recorded as Cursor's) the Cursor copy owns the
    /// shift.
    fn stands_down(&self, site: &Site, transcript: &str) -> bool {
        transcript.contains("/.cursor/") || crate::shift_records::session_host(site) == "cursor"
    }

    /// Cursor IDE also runs this marketplace plugin: a transcript under `.cursor` is Cursor's.
    fn session_host(&self, transcript: &str) -> &'static str {
        if transcript.contains("/.cursor/") {
            "cursor"
        } else {
            "claude"
        }
    }

    fn allowance(&self, record: &Path, limited: &[Reading]) -> Vec<Reading> {
        let text = crate::allowance::tail(record);
        let mut all = said::claude(text.lines(), limited);
        let written = crate::allowance::written(record).unwrap_or_else(crate::clock::epoch_now);
        all.extend(said::claude_stream(text.lines(), written));
        all
    }

    /// The desktop app signs its own conversations in and names their account in the environment,
    /// which a worker started from one inherits although it signs in as the CLI does. A key or a
    /// token in the environment stands for an account nothing names.
    fn allowance_account(&self, _site: &Site, _session: &str) -> Option<String> {
        let env = |name: &str| std::env::var(name).unwrap_or_default();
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
        said::claude_account(&crate::host_checks::claude_state()?)
    }

    /// Claude Code's limit note, its override of a blocking stop hook, or a usage-limit API error.
    fn limit_turn_ended(&self, record: &Path, override_too: bool) -> bool {
        crate::limits::claude_limit_turn(record, override_too)
            || crate::limits::claude_api_usage_limited(record)
    }

    /// A finished reply, an API error or the person's interrupt ends a transcript's turn.
    fn turn_over(&self, record: &Path) -> Option<bool> {
        is_plain_file(record).then(|| {
            crate::limits::claude_turn_over(record) || crate::limits::claude_owner_paused(record)
        })
    }

    /// Claude Code keeps each subagent's transcript beside the session's own.
    fn live_subagents(&self, transcript: &Path, since: std::time::SystemTime) -> usize {
        crate::limits::claude_live_subagents(transcript, since)
    }

    /// The transcript's appended bytes, and each subagent transcript beside it as a segment of
    /// its own, so a child that replays history it did not spend cannot inflate the shift. One an
    /// agent of the shift answers for is charged to that agent, not to this session.
    fn read_usage(&self, site: &Site, _session: &str, source: &str) -> io::Result<()> {
        let transcript = Path::new(source);
        let given = crate::subagent_work::answered_for(site, transcript);
        for (path, agent) in &given {
            usage::hand_over(site, &usage::transcript_id(path))?;
            crate::subagent_work::catch_up(site, agent)?;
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

impl HostAdapter for Codex {
    fn project_folders(&self) -> Vec<String> {
        crate::projects::codex_folders()
    }

    /// A Codex agent needs a sandbox grant to run headless.
    fn schedule_check(&self, _project: &Path, _home: &Path, agent: &str) -> Vec<String> {
        let recommended = crate::hosts::field("codex", "SCHEDULE_AGENT").unwrap_or_default();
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

    /// The newest version under `plugins/cache` of each marketplace `config.toml` enables, the
    /// last enabled marketplace first.
    fn install_places(&self, home: &Path) -> Places {
        let root = codex_home(home);
        let config = root.join("config.toml");
        let mut candidates = Vec::new();
        for market in crate::installs::codex_markets(&config).iter().rev() {
            let parent = root.join("plugins/cache").join(market).join("nightshift");
            candidates.extend(crate::installs::newest_first(crate::installs::children(
                &parent,
            )));
        }
        Places {
            candidates,
            inspected: config.is_file() || !root.exists(),
            verify: "Open Codex and run /plugins, and look for nightshift.".to_owned(),
        }
    }

    /// Codex records each hook a person trusted under `hooks.state` in `config.toml`, by plugin
    /// and marketplace, with the fingerprint of the plugin folder it trusted. A copy whose
    /// marketplace has no such record has hooks nobody allowed yet, and a copy whose folder no
    /// longer has the fingerprint, an update, is asked about again.
    fn hooks(&self, home: &Path, root: &Path) -> HooksState {
        let Some(market) = root
            .parent()
            .and_then(Path::parent)
            .and_then(Path::file_name)
            .and_then(|m| m.to_str())
        else {
            return HooksState::Unknown;
        };
        let Ok(config) = fs::read_to_string(codex_home(home).join("config.toml")) else {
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
            _ => HooksState::Unknown,
        }
    }

    /// `codex debug models` prints the model catalog as JSON; the models its own picker lists are
    /// the ones kept, in the catalog's order.
    fn list_models(&self, cli: &Path, env: &[(String, String)]) -> Option<Listing> {
        let text = crate::hosts::probe_with(&cli.display().to_string(), "debug models", false, env);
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
        if let Some(sandbox) = recorded {
            argv.extend(["-s".to_owned(), sandbox.to_owned()]);
        }
        argv.extend(codex_outside_git(site));
        argv.extend([
            "--add-dir".to_owned(),
            ask.project.display().to_string(),
            CODEX_READS_INPUT.to_owned(),
        ]);
        Ok((argv, String::new()))
    }

    fn limit_reset(&self, record: &Path) -> i64 {
        crate::limits::codex_limit_reset(record)
    }

    /// Only a thread id is resumable; the watchman must not claim it resumed anything else.
    fn identity_kind(&self, session: &str) -> Option<&'static str> {
        Some(nightshift_domain::session_words::codex_identity_kind(
            session,
        ))
    }

    fn permissions(&self, _site: &Site, _target: &Path, v: &mut Verdicts) -> bool {
        v.warn("permissions approvals are per launch - an unattended shift is started codex -a never -s danger-full-access; a scheduled one runs in the workspace-write sandbox with the project's .git writable and never asks, unless schedule.codexAccess is full");
        true
    }

    fn allowance(&self, record: &Path, _limited: &[Reading]) -> Vec<Reading> {
        said::codex(crate::allowance::tail(record).lines())
    }

    fn allowance_account(&self, _site: &Site, _session: &str) -> Option<String> {
        if std::env::var_os("CODEX_API_KEY").is_some_and(|key| !key.is_empty()) {
            return None;
        }
        let home = crate::paths::home().unwrap_or_default();
        let text = fs::read_to_string(codex_home(&home).join("auth.json")).ok()?;
        said::codex_account(&serde_json::from_str(&text).ok()?)
    }

    /// The rollout's last completed turn failed with the usage-limit error.
    fn limit_turn_ended(&self, record: &Path, _override_too: bool) -> bool {
        crate::limits::codex_turn_error(record) == "usage_limit_exceeded"
    }

    /// The rollout names the beginning and the end of each turn.
    fn turn_over(&self, record: &Path) -> Option<bool> {
        crate::limits::codex_turn_over(record)
    }

    /// The rollout's running total.
    fn read_usage(&self, site: &Site, _session: &str, source: &str) -> io::Result<()> {
        gate_usage::mark_arm(site, &[])?;
        match usage::read_codex(Path::new(source)) {
            Some(reading) => record_line(site, "codex", "rollout", source, &reading, true),
            None => Ok(()),
        }
    }
}

impl HostAdapter for Antigravity {
    fn name(&self) -> &'static str {
        "antigravity"
    }

    /// The one folder Antigravity installs a plugin into, under its plugins folder.
    fn install_places(&self, home: &Path) -> Places {
        let base = home.join(crate::hosts::field(self.name(), "PLUGIN_DIR").unwrap_or_default());
        Places {
            candidates: vec![base.join("nightshift")],
            inspected: base.is_dir() || crate::hosts::on_path(&cli(self.name())).is_none(),
            verify: "Run `agy plugin list` and look for nightshift.".to_owned(),
        }
    }

    fn worker_command(&self, _site: &Site, ask: &Ask) -> Result<(Vec<String>, String), Refused> {
        if ask.scope != "host-default" {
            return Err(Refused::NoCommand(String::new()));
        }
        // With a prompt on its standard input and no flag that names one, `agy` answers it and exits.
        let argv = vec![
            cli(self.name()),
            "--add-dir".to_owned(),
            ask.project.display().to_string(),
        ];
        Ok((argv, String::new()))
    }

    fn permissions(&self, _site: &Site, _target: &Path, v: &mut Verdicts) -> bool {
        v.warn("permissions Antigravity asks before tools its policy does not allow; a prompt mid-shift waits for the owner, and a headless revival (agy -p) answers none - allow the commands the shift needs in Antigravity's settings");
        true
    }

    /// Antigravity prints a refusal as its last words, and nothing while it is served. It names
    /// the account only by email, so the account stays unknown.
    fn allowance(&self, record: &Path, _limited: &[Reading]) -> Vec<Reading> {
        crate::allowance::last_line(record)
            .and_then(|(line, at)| said::antigravity(&line, at))
            .into_iter()
            .collect()
    }

    /// Cancelling the turn in the agent panel sends `USER_CANCELED`.
    fn stop_released(&self, stop_status: &str) -> bool {
        stop_status == "USER_CANCELED"
    }
}

/// What stands for the prompt of `codex exec` when it reads it from its standard input.
pub const CODEX_READS_INPUT: &str = "-";

/// The option Codex needs to start in a folder that is in no Git repository, as the one that holds
/// a workspace's worktrees is; `None` in a repository.
#[must_use]
pub fn codex_outside_git(site: &Site) -> Option<String> {
    let work = crate::work_target::work_target(site).ok()?;
    crate::git::toplevel(&work)
        .is_none()
        .then(|| "--skip-git-repo-check".to_owned())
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
fn claude_plugins(home: &Path) -> PathBuf {
    std::env::var_os("CLAUDE_CODE_PLUGIN_CACHE_DIR")
        .filter(|v| !v.is_empty())
        .map_or_else(|| home.join(".claude/plugins"), PathBuf::from)
}

/// Where Codex keeps its configuration and plugins.
fn codex_home(home: &Path) -> PathBuf {
    std::env::var_os("CODEX_HOME")
        .filter(|v| !v.is_empty())
        .map_or_else(|| home.join(".codex"), PathBuf::from)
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
            || !crate::hosts::worker_name_ok(&id)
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
        // The first entry that resolves to what the default resolves to is the default by name.
        let default = default_resolves_to.is_some()
            && text(entry, "resolvedModel") == default_resolves_to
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
        let Some(id) = field("slug").filter(|id| crate::hosts::worker_name_ok(id)) else {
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

/// The hosts the plugin ships: each one's descriptor and its adapter. A host added to the plugin
/// is one more line.
#[must_use]
pub fn shipped() -> Vec<Registration> {
    vec![
        Registration {
            descriptor: include_str!("../../../../plugins/nightshift/hosts/antigravity.conf"),
            adapter: &Antigravity,
        },
        Registration {
            descriptor: include_str!("../../../../plugins/nightshift/hosts/claude.conf"),
            adapter: &Claude,
        },
        Registration {
            descriptor: include_str!("../../../../plugins/nightshift/hosts/codex.conf"),
            adapter: &Codex,
        },
        Registration {
            descriptor: include_str!("../../../../plugins/nightshift/hosts/cursor.conf"),
            adapter: &Cursor,
        },
    ]
}

/// The adapter of a registered host.
#[must_use]
pub fn for_host(host: &str) -> Option<&'static dyn HostAdapter> {
    crate::hosts::adapter(host).map(|a| a as &dyn HostAdapter)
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
            {"value":"sonnet","resolvedModel":"claude-sonnet-5-5","displayName":"Sonnet"}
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
            ]
        );
    }
}
