//! What each host does differently at hook time, behind one trait. The shared hooks ask the
//! adapter and never name a host; a new host is one more adapter and its descriptor.

mod antigravity;
mod claude;
mod codex;
mod codex_trust;
mod cursor;

use crate::system::fs;
use crate::system::process;
use std::io;
use std::path::{Path, PathBuf};

pub use cursor::{
    cursor_folder_settings, cursor_launch, cursor_model_missing, cursor_model_safe,
    cursor_resume_command, cursor_store, cursor_worker_id, cursor_worker_ran, cursor_worker_write,
    CursorLaunch, CursorStore,
};
use nightshift_domain::allowance::Reading;
use nightshift_domain::asked_agent::one_request;
use nightshift_domain::control_room::{Conversation, Doing};
use nightshift_domain::conversation_size::ConversationSize;
use nightshift_domain::told::Heard;

use crate::crew::worker::{Ask, Refused};
use crate::host::accounts::Settings;
use crate::host::hosts::{Listing, Registration};
use crate::host::usage;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::rules::verdicts::Verdicts;
use crate::shift::shift_records::session_line;

pub use antigravity::Antigravity;
pub(crate) use claude::read_transcript;
pub use claude::{Claude, CLAUDE_STREAM_ARGS};
pub(crate) use codex::rollout_folder;
pub use codex::{codex_outside_git, resume_args, unattended_args, Codex, CODEX_READS_INPUT};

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

    /// What was said in `session`, whose agent has its settings in `settings`, when only the agent
    /// itself can read its record: the part before the place `before`, or the last one. `None` for a
    /// host that is not asked.
    fn said(
        &self,
        _session: &str,
        _settings: &Path,
        _before: Option<&str>,
    ) -> Option<std::io::Result<nightshift_domain::said::Part>> {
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

    /// The model `record`, a conversation's own record, names; empty when it names none.
    fn model_named(&self, _record: &Path) -> String {
        String::new()
    }

    /// The model this host's records name for the conversation in hand, when it keeps no
    /// transcript `model_named` can read; empty when they name none.
    fn conversation_model(&self, _site: Option<&Site>) -> String {
        String::new()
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

    /// [`Self::asks_first`] for a worker of the shift of `site`, which works in `project` or in a
    /// worktree Start makes from it.
    fn asks_first_in_shift(&self, _site: &Site, project: &Path) -> Option<PathBuf> {
        self.asks_first(project)
    }

    /// Why a worker Nightshift starts on this host in the background may ask before a command,
    /// whatever the settings [`Self::asks_first`] reads say. `None` when only those settings
    /// can tell.
    fn asks_in_background(&self) -> Option<&'static str> {
        None
    }

    /// Whether this host's hooks show the owner the fresh-session offer themselves, in the core's
    /// words, instead of leaving that to the model.
    fn shows_offer_itself(&self) -> bool {
        false
    }

    /// Where this host keeps the Nightshift copies it installed with the settings `at`, best first, and whether those places could be looked at. A host that says nothing
    /// cannot be inspected.
    fn install_places(&self, _at: &Settings) -> Places {
        Places::default()
    }

    /// Whether this host runs the hooks of the copy at `root`, from the host's own record for
    /// that copy; another host's copy and a cache the host no longer uses say nothing.
    fn hooks(&self, _at: &Settings, _root: &Path) -> HooksState {
        HooksState::Unknown
    }

    /// The signed-in account a model list belongs to, from the host's own records for `env`.
    /// `None` when those records name none, so a list is kept by the CLI and the environment alone.
    fn listed_account(&self, _env: &[(String, String)]) -> Option<String> {
        None
    }

    /// The models the CLI at `cli` lists with `env` added to its environment, without spending
    /// tokens; `None` when the host has no list. The descriptor's `MODELS_ARGS` is the list most
    /// hosts have.
    fn list_models(&self, cli: &Path, env: &[(String, String)]) -> Option<Listing> {
        let args =
            crate::host::hosts::field(self.name(), "MODELS_ARGS").filter(|a| !a.is_empty())?;
        let text = crate::host::hosts::probe_with(&cli.display().to_string(), &args, false, env);
        Some(Listing {
            models: crate::host::hosts::listed_models(&text),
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
        crate::crew::coordinator::reported_reset(record)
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

    /// The id of the conversation this command runs in, as the host puts it in the command's
    /// environment. `None` when the host names no conversation to a command.
    fn conversation(&self) -> Option<String> {
        None
    }

    /// Whether the host names the conversation to the commands it runs, as [`Self::conversation`]
    /// reads it.
    fn names_conversation(&self) -> bool {
        false
    }

    /// The variable that names the conversation to what its agent runs, as [`Self::conversation`]
    /// reads it.
    fn conversation_variable(&self) -> Option<String> {
        None
    }

    /// The conversations a running agent of this host holds, by what the host keeps of them with the
    /// settings `at`. Empty when it keeps nothing that says.
    fn held_by(&self, _at: &Settings, _agent: &Held<'_>) -> Vec<Conversation> {
        Vec::new()
    }

    /// The model the last reply of `record`, a conversation's own record, came from; empty when it
    /// names none. Only the end of the record is read.
    fn last_model(&self, record: &Path) -> String {
        self.model_named(record)
    }

    /// How big the conversation this command runs in has grown, by the host's own record of it,
    /// found from the conversation's id. `None` when the host names no conversation to a command, or
    /// its record gives no reading.
    fn conversation_size(&self) -> Option<ConversationSize> {
        None
    }

    /// How big the conversation `id` has grown, by this host's own record of it. `None` when the
    /// host keeps no such record, or it gives no reading.
    fn conversation_size_of(&self, id: &str) -> Option<ConversationSize> {
        (self.conversation().as_deref() == Some(id))
            .then(|| self.conversation_size())
            .flatten()
    }

    /// The host's own record of the conversation `id`, kept by the settings `at`. `None` when there is
    /// none, or the host keeps none that says what its agent was given.
    fn record_of(&self, _at: &Settings, _id: &str) -> Option<PathBuf> {
        None
    }

    /// The folder of the project whose agents saved the memories in `folder`. `None` when the host does
    /// not say.
    fn project_of_memories(&self, _folder: &Path) -> Option<String> {
        None
    }

    /// What `record`, a conversation's own record, says its agent was given.
    ///
    /// # Errors
    /// The record cannot be read.
    fn heard(&self, _record: &Path) -> io::Result<Heard> {
        Ok(Heard::default())
    }
}

/// A running agent, as its adapter is asked about it.
pub struct Held<'a> {
    /// The process the agent began with.
    pub pid: u32,
    /// Its own processes.
    pub own: &'a [u32],
    /// The words its command was given.
    pub words: &'a [&'a str],
}

impl Held<'_> {
    /// The files of its own processes that are open and that `names` a conversation by, each
    /// conversation once.
    fn open_records(&self, names: impl Fn(&Path) -> Option<String>) -> Vec<(String, PathBuf)> {
        let mut found: Vec<(String, PathBuf)> = Vec::new();
        for path in self.own.iter().flat_map(|pid| process::open_files(*pid)) {
            if let Some(id) = names(&path) {
                if found.iter().all(|(known, _)| *known != id) {
                    found.push((id, path));
                }
            }
        }
        found
    }

    /// The word after one of `flags`, or joined to it by `=`.
    fn given(&self, flags: &[&str]) -> Option<&str> {
        self.words.iter().enumerate().find_map(|(at, word)| {
            if flags.contains(word) {
                return self.words.get(at + 1).copied();
            }
            let (flag, value) = word.split_once('=')?;
            flags.contains(&flag).then_some(value)
        })
    }

    /// A conversation it holds, of a host whose records do not say what the agent does now. One that
    /// was asked for a single answer works until it ends.
    fn conversation(&self, host: &str, id: String, record: PathBuf) -> Conversation {
        let is_asked_once = crate::host::asked_agent::cli(host)
            .is_some_and(|cli| one_request(self.words.iter().copied(), &cli.asks));
        Conversation {
            id,
            title: None,
            folder: self.folder(),
            doing: if is_asked_once {
                Doing::Working
            } else {
                Doing::Unknown
            },
            since: None,
            record: Some(record),
        }
    }

    /// The folder its first process works in.
    fn folder(&self) -> Option<String> {
        process::cwd(&self.pid.to_string())
    }
}

/// When the file at `path` was last written, in milliseconds since 1970.
fn written_at(path: &Path) -> Option<i64> {
    let at = fs::metadata(path).ok()?.modified().ok()?;
    let passed = at.duration_since(std::time::UNIX_EPOCH).ok()?;
    i64::try_from(passed.as_millis()).ok()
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
    /// The host allowed the hooks of the copy as it was before an update, and holds them until a
    /// person allows them again.
    Held,
    /// The host keeps no record this can read.
    Unknown,
}

/// Whether `host` runs the hooks of its copy at `root`: what the host's own record says, and, where
/// it keeps none this can read, whether a copy of that version was seen to answer one.
#[must_use]
pub fn hooks_state(host: &str, root: &Path) -> HooksState {
    hooks_state_in(host, None, root)
}

/// [`hooks_state`] in the settings folder `account`, else in the one this process uses.
#[must_use]
pub fn hooks_state_in(host: &str, account: Option<&Path>, root: &Path) -> HooksState {
    let (Some(adapter), Some(at)) = (crate::host::hosts::adapter(host), Settings::of(account))
    else {
        return HooksState::Unknown;
    };
    match adapter.hooks(&at, root) {
        HooksState::Unknown
            if crate::host::hooks_seen::ran(
                host,
                &crate::installed::plugin::version(root, Some(host)),
            ) =>
        {
            HooksState::On
        }
        state => state,
    }
}

impl HooksState {
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::On => "on",
            Self::Off => "off",
            Self::Held | Self::Unknown => "unknown",
        }
    }
}

/// The CLI a host runs, as the first word of a command line: its full path when it was found.
fn cli(host: &str) -> String {
    crate::host::cli::of(host)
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
        if let Err(e) = crate::host::allowance::observe_output(site, adapter, &session, &log) {
            eprintln!("nightshift: the worker's allowance was not recorded: {e}");
        }
    }
}

/// What the last launch of the site's worker printed into `log`, which every launch appends to.
fn printed_last(site: &Site, log: &Path) -> String {
    let from = crate::crew::worker::output_from(site);
    crate::host::limits::tail_of_lines_from(log, from, u64::MAX).unwrap_or_default()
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

/// Cursor.
pub struct Cursor;

/// The hosts the plugin ships: each one's descriptor and its adapter. A host added to the plugin
/// is one more line.
#[must_use]
pub fn shipped() -> Vec<Registration> {
    vec![
        Registration {
            descriptor: include_str!("../../../../../plugins/nightshift/hosts/antigravity.conf"),
            adapter: &Antigravity,
        },
        Registration {
            descriptor: include_str!("../../../../../plugins/nightshift/hosts/claude.conf"),
            adapter: &Claude,
        },
        Registration {
            descriptor: include_str!("../../../../../plugins/nightshift/hosts/codex.conf"),
            adapter: &Codex,
        },
        Registration {
            descriptor: include_str!("../../../../../plugins/nightshift/hosts/cursor.conf"),
            adapter: &Cursor,
        },
    ]
}

/// The conversation this command runs in, with its host: the one the environment names. `None` where
/// that host names no conversation to a command.
#[must_use]
pub fn conversation_here() -> Option<(&'static str, String)> {
    let host = crate::host::hosts::here()?;
    let id = for_host(host)?.conversation()?;
    (!id.is_empty()).then_some((host, id))
}

/// The adapter of a registered host.
#[must_use]
pub fn for_host(host: &str) -> Option<&'static dyn HostAdapter> {
    crate::host::hosts::adapter(host).map(|a| a as &dyn HostAdapter)
}
