//! Cursor: its adapter, how its CLI and stream report a worker's model and usage, where it keeps
//! a worker's conversation, and the commands that launch and resume one.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::allowance::{self as said, Reading};
use nightshift_domain::control_room::Conversation;
use serde_json::Value;

use super::{cli, record_line, Cursor, Held, HostAdapter, Places};
use crate::crew::worker::{Ask, Refused};
use crate::host::accounts::Settings;
use crate::host::usage;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::rules::verdicts::Verdicts;
use crate::shift::fence::lease_pid_live;
use crate::shift::gate_usage;
use crate::shift::lease;
use crate::shift::shift_records::session_line;

/// The file the CLI keeps a conversation in.
const STORE: &str = "store.db";

impl HostAdapter for Cursor {
    fn project_folders(&self) -> Vec<String> {
        crate::project::projects::cursor_folders()
    }

    fn project_hooks(&self) -> Option<(&'static str, &'static str)> {
        Some((
            ".cursor/hooks.json",
            r"hooks/(run\.sh cursor |cursor/(hardhat|pulse|clock-out-gate|session-end|before-submit)\.sh)",
        ))
    }

    fn name(&self) -> &'static str {
        "cursor"
    }

    /// The copies under Cursor's plugin cache, then its local plugin folder, the newest of each
    /// first. Cursor's CLI lists no installed plugins, so these folders are the only record: when
    /// neither is there, nothing is known.
    fn install_places(&self, at: &Settings) -> Places {
        let base = at
            .home
            .join(crate::host::hosts::field(self.name(), "PLUGIN_DIR").unwrap_or_default());
        let kinds = [base.join("cache"), base.join("local")];
        let mut candidates = Vec::new();
        for kind in kinds.iter().filter(|k| k.holds_folder()) {
            candidates.extend(crate::installed::installs::newest_first(
                crate::installed::installs::plugin_roots(kind),
            ));
        }
        Places {
            candidates,
            inspected: kinds.iter().any(|k| fs::read_dir(k).is_ok()),
            verify: "Open Cursor, then Settings and Plugins, and look for Nightshift; a copy for one workspace is under that workspace's .cursor/plugins.".to_owned(),
        }
    }

    /// A model is `--model`; the worker runs in a CLI chat minted for it and recorded where the
    /// watchman resumes it.
    fn worker_command(&self, site: &Site, ask: &Ask) -> Result<(Vec<String>, String), Refused> {
        if ask.scope != "host-default" {
            return Err(Refused::NoCommand(String::new()));
        }
        let program = cli(self.name());
        if program.is_empty() && !ask.plan {
            return Err(Refused::NoCommand(
                crate::host::cli::missing(self.name()).unwrap_or_default(),
            ));
        }
        let minted = if ask.plan {
            "chat".to_owned()
        } else {
            let id = crate::crew::worker::mint_cursor_chat(&program)?;
            crate::crew::worker::cursor_record(site, &id)
                .map_err(|_| Refused::NoCommand(String::new()))?;
            id
        };
        let session = if ask.plan {
            String::new()
        } else {
            minted.clone()
        };
        let argv = vec![
            program,
            format!("--resume={minted}"),
            "-p".to_owned(),
            "--workspace".to_owned(),
            ask.project.display().to_string(),
            "--output-format".to_owned(),
            "stream-json".to_owned(),
        ];
        Ok((argv, session))
    }

    /// The account Cursor's CLI settings name.
    fn listed_account(&self, env: &[(String, String)]) -> Option<String> {
        let named = env.iter().find_map(|(name, value)| {
            (name == "CURSOR_CONFIG_DIR" && !value.is_empty()).then(|| PathBuf::from(value))
        });
        let folder = named.or_else(cursor_config_dir)?;
        said::cursor_account(&settings(&folder.join("cli-config.json"))?)
    }

    /// Cursor's CLI runs what its allow list names, unless its mode runs everything or has its own
    /// reviewer decide. A project's `.cursor/cli.json` adds to the list.
    fn asks_first(&self, project: &Path) -> Option<PathBuf> {
        let file = cursor_config_dir()?.join("cli-config.json");
        let own = settings(&file)?;
        let shared = settings(&cursor_folder_settings(project));
        asks(&own, shared.as_ref()).then_some(file)
    }

    fn permissions(&self, _site: &Site, _target: &Path, v: &mut Verdicts) -> bool {
        v.warn("permissions arm the Cursor watchman only; revival mints or resumes a CLI worker in .shift-worker and never passes the IDE conversation id to agent --resume");
        true
    }

    /// The live Stop button sends `aborted`; `error` is not the owner.
    fn stop_released(&self, stop_status: &str) -> bool {
        stop_status == "aborted"
    }

    /// The origin IDE tab once a CLI worker that a revival ran holds the shift.
    fn stale_origin(&self, site: &Site, session: &str) -> bool {
        let record = session_line(site, 1);
        let worker = cursor_worker_id(site);
        !record.is_empty()
            && !worker.is_empty()
            && !session.is_empty()
            && session == record
            && session != worker
            && cursor_worker_ran(site)
    }

    fn stale_origin_message(&self, site: &Site, workspace: &Path) -> Option<String> {
        let cmd = cursor_resume_command(site, workspace)?;
        Some(format!(
            "BLOCKED: this shift session died and continued in a recovered CLI session. To see it, run this in a terminal: {cmd}. To stop it from this chat, ask Nightshift to stop."
        ))
    }

    /// The owner asking this tab to end the shift, not ordinary work on the dead thread.
    fn prompt_allowed_at_stale_origin(&self, prompt: &str) -> bool {
        regex::RegexBuilder::new(
            r"ask[[:space:]]+nightshift[[:space:]]+to[[:space:]]+stop|[[:space:]/]nightshift[[:space:]]+stop|/nightshift:stop|stop[[:space:]]+the[[:space:]]+shift",
        )
        .case_insensitive(true)
        .build()
        .is_ok_and(|re| re.is_match(prompt))
    }

    /// The CLI worker's once one has run, otherwise the recorded conversation's, and only for a
    /// session the record names as Cursor's.
    fn session_end_owner(&self, site: &Site, session: &str) -> Option<bool> {
        let Some(file) = site.path("session").filter(|p| is_plain_file(p)) else {
            return Some(true);
        };
        let record = line_of(&file, 1);
        let worker = cursor_worker_id(site);
        if !worker.is_empty() && cursor_worker_ran(site) {
            if session.is_empty() || session != worker {
                return Some(false);
            }
        } else if !record.is_empty() && !session.is_empty() && session != record {
            return Some(false);
        }
        let host = line_of(&file, 5);
        Some(host.is_empty() || host == "cursor")
    }

    /// The figures on the payload. Each Cursor generation is one agent turn with its own counter,
    /// so a turn that reads higher than the last is still its own spend.
    fn read_usage(&self, site: &Site, session: &str, source: &str) -> io::Result<()> {
        gate_usage::mark_arm(site, &[])?;
        let Some(reading) = usage::read_cursor(source) else {
            return Ok(());
        };
        let cells: Vec<&str> = reading.split('\t').collect();
        let cell = |n: usize| cells.get(n).copied().unwrap_or("");
        let mut identity = format!("cursor:{session}");
        if !cell(3).is_empty() && cell(3) != "0" {
            identity = format!("{identity}:{}", cell(3));
        }
        record_line(site, "cursor", "stop-payload", &identity, &reading, true)?;
        cursor_turn(site, &identity, cell(0), cell(2))
    }

    /// A finished CLI worker's stream-json log. A model named the way Cursor's picker names it
    /// ("Grok 4.7 256K Extra High") is recorded as one word; with no result the model is kept and
    /// the tokens stay unavailable.
    /// The CLI keeps the store of the conversation it holds open: `<id>/store.db`.
    fn held_by(&self, _at: &Settings, agent: &Held<'_>) -> Vec<Conversation> {
        let named = |path: &Path| {
            let id = path.parent()?.file_name()?.to_str()?;
            (path.file_name()? == STORE).then(|| id.to_owned())
        };
        agent
            .open_records(named)
            .into_iter()
            .map(|(id, record)| agent.conversation(self.name(), id, record))
            .collect()
    }

    fn worker_usage(&self, site: &Site, log: &Path) -> io::Result<()> {
        let text = super::printed_last(site, log);
        let Some((model, fields)) = cursor_stream_usage(&text) else {
            return Ok(());
        };
        let model = model.lines().next().unwrap_or("").replace(' ', "-");
        let model = if model
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._:+-".contains(&b))
        {
            model
        } else {
            String::new()
        };
        let id = {
            let w = cursor_worker_id(site);
            if w.is_empty() {
                "worker".to_owned()
            } else {
                w
            }
        };
        let identity = format!("cursor:{id}");
        if fields.is_empty() {
            if model.is_empty() {
                return Ok(());
            }
            return usage::record(
                site,
                &nightshift_domain::usage::Reading {
                    host: "cursor",
                    model: &model,
                    source: "stop-payload",
                    id: &identity,
                    offset: "0",
                    fields: "unmeasured",
                    carry: "",
                },
            );
        }
        usage::record(
            site,
            &nightshift_domain::usage::Reading {
                host: "cursor",
                model: &model,
                source: "stop-payload",
                id: &identity,
                offset: "0",
                fields: &fields,
                carry: "",
            },
        )?;
        cursor_turn(site, &identity, &fields, &model)
    }

    fn allowance(&self, record: &Path, _limited: &[Reading]) -> Vec<Reading> {
        crate::host::allowance::last_line(record)
            .and_then(|(line, at)| said::cursor(&line, at))
            .into_iter()
            .collect()
    }

    /// The CLI's settings name its account. The editor signs in by itself, so only a CLI worker's
    /// account is known.
    fn allowance_account(&self, site: &Site, session: &str) -> Option<String> {
        if session != cursor_worker_id(site) {
            return None;
        }
        said::cursor_account(&settings(&cursor_config_dir()?.join("cli-config.json"))?)
    }

    /// The model the shift's Cursor launch record names, else the one its usage names; empty when
    /// neither names one.
    fn conversation_model(&self, site: Option<&Site>) -> String {
        let Some(site) = site else {
            return String::new();
        };
        if let Some(model) = cursor_launch(site)
            .model
            .as_deref()
            .map(nightshift_domain::usage_read::known_model)
            .filter(|model| !model.is_empty())
        {
            return nightshift_domain::model_names::shown(model);
        }
        cursor_usage_model(site)
    }

    /// The first Cursor hook freezes the CLI ancestor's `--model`, `--force` and `--trust`; a
    /// non-empty `recovery.cursorFlags` list replaces the two permission flags. A field that
    /// cannot be read is left out, and a later hook changes nothing.
    fn after_pulse(&self, site: &Site) -> io::Result<()> {
        let Some(record) = site.path("cursor-launch") else {
            return Ok(());
        };
        if record.is_named() {
            return Ok(());
        }
        let mut body = String::new();
        let mut force = None;
        let mut trust = None;
        if let Some(cli) = cursor_cli_observed(crate::system::env::process_id()) {
            if cli.model_known {
                writeln!(body, "model={}", cli.model).expect("a String takes any text");
            }
            force = Some(cli.force);
            trust = Some(cli.trust);
        }
        if let Some((f, t)) = cursor_rules_override(site) {
            force = Some(f);
            trust = Some(t);
        }
        if let Some(f) = force {
            writeln!(body, "force={}", u8::from(f)).expect("a String takes any text");
        }
        if let Some(t) = trust {
            writeln!(body, "trust={}", u8::from(t)).expect("a String takes any text");
        }
        if let Ok(effort) = crate::system::env::var("NIGHTSHIFT_WORKER_EFFORT") {
            if !effort.is_empty() {
                writeln!(body, "effort={effort}").expect("a String takes any text");
            }
        }
        if let Some(dir) = record.parent() {
            fs::create_dir_all(dir)?;
        }
        crate::system::write::replace(&record, &body)
    }
}

/// A Cursor worker's stream-json log: the model the first init event names, and the token fields
/// of the last result that carries usage; `None` when it names neither.
pub(super) fn cursor_stream_usage(log: &str) -> Option<(String, String)> {
    let mut model = String::new();
    let mut last: Option<serde_json::Value> = None;
    for v in log
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
    {
        if model.is_empty() {
            if let Some(m) = init_model(&v) {
                m.clone_into(&mut model);
            }
        }
        let kind = v.get("type").and_then(serde_json::Value::as_str);
        if kind == Some("result") && v.get("usage").is_some() {
            last = Some(v);
        }
    }
    if model.is_empty() && last.is_none() {
        return None;
    }
    let fields = last
        .as_ref()
        .and_then(|v| v.get("usage"))
        .map_or_default(cursor_usage_fields);
    Some((model, fields))
}

/// The model an init event of a Cursor stream-json log names.
pub(super) fn init_model(v: &serde_json::Value) -> Option<&str> {
    let kind = v.get("type").and_then(serde_json::Value::as_str);
    let sub = v.get("subtype").and_then(serde_json::Value::as_str);
    if kind != Some("init") && sub != Some("init") {
        return None;
    }
    v.get("model").and_then(serde_json::Value::as_str)
}

/// A Cursor result's `usage` as `name=count` token fields, comma separated.
pub(super) fn cursor_usage_fields(usage: &serde_json::Value) -> String {
    let mut fields: Vec<String> = Vec::new();
    for (name, key) in [
        ("input", "inputTokens"),
        ("cache_write", "cacheWriteTokens"),
        ("cache_read", "cacheReadTokens"),
        ("output", "outputTokens"),
        ("reasoning", "reasoningTokens"),
    ] {
        if let Some(n) = usage.get(key).and_then(serde_json::Value::as_u64) {
            fields.push(format!("{name}={n}"));
        }
    }
    fields.join(",")
}

/// A model id Cursor accepts as `--model`.
#[must_use]
pub fn cursor_model_safe(model: &str) -> bool {
    !model.is_empty()
        && !model.starts_with('-')
        && model.len() <= 80
        && model
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b))
}

/// What a Cursor CLI process was started with.
pub(super) struct CursorCli {
    model: String,
    model_known: bool,
    force: bool,
    trust: bool,
}

/// The flags of an `agent` or `cursor-agent` command line; `None` for any other program.
pub(super) fn cursor_args(line: &str) -> Option<CursorCli> {
    let mut words = line.split_whitespace();
    words
        .by_ref()
        .find(|w| matches!(w.rsplit('/').next(), Some("agent" | "cursor-agent")))?;
    let (mut model, mut seen, mut force, mut trust, mut want) =
        (String::new(), false, false, false, false);
    for w in words {
        if want {
            want = false;
            if !w.starts_with('-') {
                take_model(&mut model, w);
            }
            continue;
        }
        match w {
            "--" => break,
            "--model" => {
                want = true;
                seen = true;
            }
            "--force" | "--yolo" => force = true,
            "--trust" => trust = true,
            _ => {
                if let Some(m) = w.strip_prefix("--model=") {
                    seen = true;
                    take_model(&mut model, m);
                }
            }
        }
    }
    Some(CursorCli {
        model_known: !seen || !model.is_empty(),
        model,
        force,
        trust,
    })
}

/// `m` as the model, when it is a name Cursor's flag can safely carry.
pub(super) fn take_model(model: &mut String, m: &str) {
    if cursor_model_safe(m) {
        m.clone_into(model);
    }
}

/// The nearest `agent` or `cursor-agent` ancestor's flags, climbing at most 16 parents.
pub(super) fn cursor_cli_observed(from: u32) -> Option<CursorCli> {
    const CLIMB: usize = 16;
    let mut pid = from.to_string();
    for _ in 0..CLIMB {
        if pid.parse::<u64>().ok()? <= 1 {
            return None;
        }
        let args = crate::system::process::command_line(&pid).unwrap_or_default();
        if let Some(cli) = cursor_args(args.trim()) {
            return Some(cli);
        }
        pid = crate::system::process::parent(&pid)?;
    }
    None
}

/// The file that holds the settings Cursor's CLI takes from the folder it works in.
#[must_use]
pub fn cursor_folder_settings(folder: &Path) -> PathBuf {
    folder.join(".cursor").join("cli.json")
}

/// The folder Cursor's CLI keeps its settings in.
fn cursor_config_dir() -> Option<PathBuf> {
    let named = |name| {
        crate::system::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    named("CURSOR_CONFIG_DIR")
        .or_else(|| named("XDG_CONFIG_HOME").map(|d| d.join("cursor")))
        .or_else(|| crate::project::paths::home().map(|h| h.join(".cursor")))
}

fn settings(file: &Path) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(file).ok()?).ok()
}

/// Whether the person's settings, with the project's, leave a command to be asked about.
fn asks(own: &Value, shared: Option<&Value>) -> bool {
    own["approvalMode"].as_str().unwrap_or("allowlist") == "allowlist"
        && !allows_every_command(own)
        && !shared.is_some_and(allows_every_command)
}

/// Whether a list of Cursor permissions allows any command, not only the ones it names.
fn allows_every_command(settings: &Value) -> bool {
    settings["permissions"]["allow"]
        .as_array()
        .is_some_and(|rules| {
            rules
                .iter()
                .filter_map(Value::as_str)
                .any(|rule| matches!(rule, "Shell(*)" | "Shell(**)"))
        })
}

/// `(force, trust)` when `recovery.cursorFlags` names a permission flag; `--yolo` is the
/// documented alias of `--force`. An empty list is not an override.
pub(super) fn cursor_rules_override(site: &Site) -> Option<(bool, bool)> {
    site.path("rules").filter(|p| is_plain_file(p))?;
    let rules = crate::rules::rules_loader::load(
        site,
        crate::rules::rules_loader::Strictness::Lenient,
        &crate::record::decisions::ParkNotice,
    )
    .ok()?;
    let raw = rules.get_in("recovery", "cursorFlags")?;
    let force = raw.contains("\"--force\"") || raw.contains("\"--yolo\"");
    let trust = raw.contains("\"--trust\"");
    (force || trust).then_some((force, trust))
}

/// Record which items this Cursor turn covered: the items ticked inside it, whose sessions closed
/// before its reading arrived, take the reading now; the item still being worked takes it when it
/// closes.
pub(super) fn cursor_turn(
    site: &Site,
    identity: &str,
    fields: &str,
    model: &str,
) -> io::Result<()> {
    use nightshift_domain::usage_turns::{dec, enc};
    let model = if model
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"._:+-".contains(&b))
    {
        model
    } else {
        ""
    };
    let ticks = usage::cursor_turn(site, identity);
    let mut covered: Vec<String> = ticks
        .lines()
        .filter_map(|l| {
            let (label, nr) = l.split_once('\t')?;
            (!label.is_empty()).then(|| format!("{}@{nr}", enc(label)))
        })
        .collect();
    if let Some(active) = usage::active(site).filter(|a| !a.is_empty()) {
        if !ticks
            .lines()
            .any(|l| l.split('\t').next() == Some(active.as_str()))
        {
            covered.push(format!("{}@open", enc(&active)));
        }
    }
    usage::turn_note(site, identity, fields, &covered.join(";"))?;
    let covered = usage::turn_covered(site, identity);
    let generation = usage::generation(
        site,
        crate::checkout::work_target::policy_shift_id(site).as_deref(),
    );
    let mut any = false;
    for entry in covered.split(';') {
        let Some((label, nr)) = entry.rsplit_once('@') else {
            continue;
        };
        if nr.is_empty() || !nr.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let label = dec(label);
        let receipt = crate::receipt::receipts::path(site, &label, None);
        crate::receipt::receipt_ledger::set_turns(
            &receipt,
            &label,
            &format!("{generation}:{nr}"),
            &usage::turns_for(site, &label, nr),
            model,
        )?;
        any = true;
    }
    if any {
        crate::receipt::receipts_index::write_index(site, false)?;
    }
    Ok(())
}

pub(super) fn line_of(file: &Path, n: usize) -> String {
    fs::read_to_string(file)
        .ok()
        .and_then(|t| t.lines().nth(n - 1).map(str::to_owned))
        .unwrap_or_default()
}

/// The CLI conversation a Cursor revival minted, from the worker record's first line.
#[must_use]
pub fn cursor_worker_id(site: &Site) -> String {
    site.path("worker")
        .filter(|p| is_plain_file(p))
        .map_or_default(|p| line_of(&p, 1))
}

/// Whether the punch list moved under a Cursor worker: the shift ended, or a box is ticked.
pub(super) fn cursor_shift_moved(site: &Site) -> bool {
    if site.path("ended").is_some_and(|e| is_plain_file(&e)) {
        return true;
    }
    site.path("punch-list")
        .and_then(|p| crate::shift::punch_file::count(&p, 'x'))
        .is_some_and(|n| n > 0)
}

/// Whether a recorded Cursor worker holds the shift: a revival ran it (the lease carries a
/// recovery nonce and its process), and that process is alive or the shift moved under it.
#[must_use]
pub fn cursor_worker_ran(site: &Site) -> bool {
    if cursor_worker_id(site).is_empty() {
        return false;
    }
    let Some(lease) = lease::load(site) else {
        return false;
    };
    if lease.host != "cursor" || lease.nonce.is_empty() || lease.pid.is_empty() {
        return false;
    }
    lease_pid_live(&lease) || cursor_shift_moved(site)
}

/// Where a Cursor conversation is kept: the IDE's agent transcripts or the CLI's chats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorStore {
    Ide,
    Cli,
    Unknown,
}

/// The store a Cursor transcript path belongs to.
#[must_use]
pub fn cursor_store(transcript: &str) -> CursorStore {
    if transcript.contains("/agent-transcripts/") {
        CursorStore::Ide
    } else if transcript.contains("/.cursor/chats/") || transcript.ends_with("/.cursor/chats") {
        CursorStore::Cli
    } else {
        CursorStore::Unknown
    }
}

/// Record the CLI conversation a Cursor revival runs in.
///
/// # Errors
/// The id is empty or not one word a shell passes unquoted, or the record could not be written.
pub fn cursor_worker_write(site: &Site, id: &str) -> io::Result<()> {
    let unsafe_char = |c: char| c.is_whitespace() || c.is_control() || "/\\$`;|&<>*".contains(c);
    if id.is_empty() || id.chars().any(unsafe_char) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("not a Cursor conversation id: {id:?}"),
        ));
    }
    let record = site
        .path("worker")
        .ok_or_else(|| io::Error::other("this layout keeps no worker record"))?;
    if let Some(dir) = record.parent() {
        fs::create_dir_all(dir)?;
    }
    if record.is_link() {
        fs::remove_file(&record)?;
    }
    crate::system::write::replace(&record, &format!("{id}\n"))
}

/// What the first Cursor hook recorded of the CLI launch: each field is `None` when the record
/// does not name it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CursorLaunch {
    pub model: Option<String>,
    pub force: Option<bool>,
    pub trust: Option<bool>,
}

/// The one Cursor model the site's usage names; empty when it names none or more than one.
fn cursor_usage_model(site: &Site) -> String {
    let Some(totals) = usage::host_totals(site) else {
        return String::new();
    };
    let mut found: Vec<String> = Vec::new();
    for part in totals.split(';') {
        let mut seg = part.split('/');
        let host = seg.next().unwrap_or("");
        let rest = seg.next().unwrap_or("");
        let model = rest.split(':').next().unwrap_or("");
        let model = nightshift_domain::usage_read::known_model(model);
        if host == "cursor" && !model.is_empty() {
            let shown = nightshift_domain::model_names::shown(model);
            if !found.contains(&shown) {
                found.push(shown);
            }
        }
    }
    if found.len() == 1 {
        found.remove(0)
    } else {
        String::new()
    }
}

/// The shift's Cursor launch record; a model Cursor would not accept reads as named but empty.
#[must_use]
pub fn cursor_launch(site: &Site) -> CursorLaunch {
    let mut launch = CursorLaunch::default();
    let Some(text) = site
        .path("cursor-launch")
        .filter(|p| is_plain_file(p))
        .and_then(|p| fs::read_to_string(p).ok())
    else {
        return launch;
    };
    for line in text.lines() {
        let (key, value) = line.split_once('=').unwrap_or((line, ""));
        match key {
            "model" => {
                let safe = cursor_model_safe(value).then(|| value.to_owned());
                launch.model = Some(safe.unwrap_or_default());
            }
            "force" => launch.force = Some(value == "1"),
            "trust" => launch.trust = Some(value == "1"),
            _ => {}
        }
    }
    launch
}

/// Whether Cursor's own model list leaves `model` out; `false` when the list cannot be read.
#[must_use]
pub fn cursor_model_missing(model: &str) -> bool {
    if model.is_empty() {
        return false;
    }
    let program = crate::host::cli::of("cursor");
    if program.is_empty() {
        return false;
    }
    let (list, code) = crate::host::hosts::answer(&program, &["--list-models"]);
    // A list cut short by the time limit names too few.
    if code.is_none() || list.trim().is_empty() {
        return false;
    }
    !list.lines().map(|l| l.trim_end_matches('\r')).any(|l| {
        l.strip_prefix(model)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
    })
}

/// The command that opens the Cursor CLI worker by hand; `None` when no worker is recorded.
#[must_use]
pub fn cursor_resume_command(site: &Site, workspace: &Path) -> Option<String> {
    if workspace.as_os_str().is_empty() {
        return None;
    }
    let way = crate::host::hosts::resume_command("cursor", &cursor_worker_id(site), workspace);
    (!way.is_empty()).then_some(way)
}

#[cfg(test)]
mod tests {
    use super::asks;
    use serde_json::json;

    #[test]
    fn a_worker_is_asked_unless_the_settings_let_every_command_run() {
        let fresh =
            json!({ "permissions": { "allow": ["Shell(ls)"] }, "approvalMode": "allowlist" });
        let open = json!({ "permissions": { "allow": ["Shell(*)", "Read(**)"] } });
        assert!(asks(&fresh, None));
        assert!(asks(&json!({}), None));
        assert!(!asks(&open, None));
        assert!(!asks(&fresh, Some(&open)));
        assert!(!asks(&json!({ "approvalMode": "unrestricted" }), None));
        assert!(!asks(&json!({ "approvalMode": "auto-review" }), None));
    }
}
