//! What each host does differently at hook time, behind one trait. The shared hooks ask the
//! adapter and never name a host; a new host is one more adapter and its descriptor.

use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::fence::lease_pid_live;
use crate::lease;
use crate::shift_records::session_line;
use crate::site::Site;
use crate::state_dir::is_plain_file;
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

    /// Take one usage reading from wherever this host keeps its figures: the transcript the
    /// payload names, or the payload itself (`source`). A host that reports nothing reads nothing.
    ///
    /// # Errors
    /// A reading could not be recorded.
    fn read_usage(&self, _site: &Site, _session: &str, _source: &str) -> io::Result<()> {
        Ok(())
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

    /// The schedule preflight's lines for this host: whether a headless run of `agent` in
    /// `project` (the task root `home`) can work unattended.
    fn schedule_check(&self, _project: &Path, _home: &Path, _agent: &str) -> Vec<String> {
        Vec::new()
    }
}

/// Record the usage of the run's headless worker once it has ended: its host and log from the
/// worker-result record, else the session record's host and the run's worker output. A failure is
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

/// Claude Code.
pub struct Claude;
/// Codex.
pub struct Codex;
/// Cursor.
pub struct Cursor;
/// Antigravity.
pub struct Antigravity;

impl HostAdapter for Claude {
    /// A headless Claude Code run needs its permissions granted in one of the settings files.
    fn schedule_check(&self, project: &Path, home: &Path, _agent: &str) -> Vec<String> {
        let granted = [project, home]
            .iter()
            .flat_map(|d| {
                ["settings.local.json", "settings.json"].map(|f| d.join(".claude").join(f))
            })
            .any(|f| {
                fs::read_to_string(&f)
                    .is_ok_and(|t| t.contains("bypassPermissions") || t.contains("allow"))
            });
        vec![if granted {
            "OK   headless permissions look granted".to_owned()
        } else {
            "WARN no bypassPermissions/allow in .claude/settings*.json — a headless Claude run may stall".to_owned()
        }]
    }

    fn name(&self) -> &'static str {
        "claude"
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

    /// Claude Code's limit note, its override of a blocking stop hook, or a usage-limit API error.
    fn limit_turn_ended(&self, record: &Path, override_too: bool) -> bool {
        crate::limits::claude_limit_turn(record, override_too)
            || crate::limits::claude_api_usage_limited(record)
    }

    /// The transcript's appended bytes, and each subagent transcript beside it as a segment of
    /// its own, so a child that replays history it did not spend cannot inflate the shift.
    fn read_usage(&self, site: &Site, _session: &str, source: &str) -> io::Result<()> {
        let transcript = Path::new(source);
        let agents = usage::subagents(transcript);
        let mut armed: Vec<&Path> = vec![transcript];
        armed.extend(agents.iter().map(PathBuf::as_path));
        gate_usage::mark_arm(site, &armed)?;
        for path in std::iter::once(transcript).chain(agents.iter().map(PathBuf::as_path)) {
            let id = path.display().to_string();
            let Some(reading) =
                usage::read_claude(path, &usage::offset(site, &id), &usage::carry(site, &id))
            else {
                continue;
            };
            record_line(
                site,
                "claude",
                "transcript-incremental",
                &id,
                &reading,
                false,
            )?;
        }
        Ok(())
    }
}

impl HostAdapter for Codex {
    /// A Codex agent needs a sandbox grant to run headless.
    fn schedule_check(&self, _project: &Path, _home: &Path, agent: &str) -> Vec<String> {
        let recommended = crate::hosts::field("codex", "SCHEDULE_AGENT").unwrap_or_default();
        let mut lines = vec![format!("OK   recommended agent: {recommended}")];
        if agent.contains("codex") {
            lines.push(if agent.contains("danger-full-access") || agent.contains("bypass") {
                "OK   --agent carries a headless sandbox grant".to_owned()
            } else {
                "WARN --agent names Codex without a headless grant; the run may stall on the first tool".to_owned()
            });
        }
        lines
    }

    fn name(&self) -> &'static str {
        "codex"
    }

    /// The rollout's last completed turn failed with the usage-limit error.
    fn limit_turn_ended(&self, record: &Path, _override_too: bool) -> bool {
        crate::limits::codex_turn_error(record) == "usage_limit_exceeded"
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

    /// Cancelling the turn in the agent panel sends `USER_CANCELED`.
    fn stop_released(&self, stop_status: &str) -> bool {
        stop_status == "USER_CANCELED"
    }
}

impl HostAdapter for Cursor {
    fn name(&self) -> &'static str {
        "cursor"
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
    fn worker_usage(&self, site: &Site, log: &Path) -> io::Result<()> {
        let text = fs::read_to_string(log)?;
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

    /// The first Cursor hook freezes the CLI ancestor's `--model`, `--force` and `--trust`; a
    /// non-empty `recovery.cursorFlags` list replaces the two permission flags. A field that
    /// cannot be read is left out, and a later hook changes nothing.
    fn after_pulse(&self, site: &Site) -> io::Result<()> {
        let Some(record) = site.path("cursor-launch") else {
            return Ok(());
        };
        if fs::symlink_metadata(&record).is_ok() {
            return Ok(());
        }
        let mut body = String::new();
        let mut force = None;
        let mut trust = None;
        if let Some(cli) = cursor_cli_observed(std::process::id()) {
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
        if let Ok(effort) = std::env::var("NIGHTSHIFT_WORKER_EFFORT") {
            if !effort.is_empty() {
                writeln!(body, "effort={effort}").expect("a String takes any text");
            }
        }
        if let Some(dir) = record.parent() {
            fs::create_dir_all(dir)?;
        }
        crate::write::replace(&record, &body)
    }
}

/// A Cursor worker's stream-json log: the model the first init event names, and the token fields
/// of the last result that carries usage; `None` when it names neither.
fn cursor_stream_usage(log: &str) -> Option<(String, String)> {
    let mut model = String::new();
    let mut last: Option<serde_json::Value> = None;
    for line in log.lines() {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let kind = v.get("type").and_then(serde_json::Value::as_str);
        let sub = v.get("subtype").and_then(serde_json::Value::as_str);
        if model.is_empty() && (kind == Some("init") || sub == Some("init")) {
            if let Some(m) = v.get("model").and_then(serde_json::Value::as_str) {
                m.clone_into(&mut model);
            }
        }
        if kind == Some("result") && v.get("usage").is_some() {
            last = Some(v);
        }
    }
    if model.is_empty() && last.is_none() {
        return None;
    }
    let mut fields: Vec<String> = Vec::new();
    if let Some(usage) = last.as_ref().and_then(|v| v.get("usage")) {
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
    }
    Some((model, fields.join(",")))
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
struct CursorCli {
    model: String,
    model_known: bool,
    force: bool,
    trust: bool,
}

/// The flags of an `agent` or `cursor-agent` command line; `None` for any other program.
fn cursor_args(line: &str) -> Option<CursorCli> {
    let mut words = line.split_whitespace();
    words
        .by_ref()
        .find(|w| matches!(w.rsplit('/').next(), Some("agent" | "cursor-agent")))?;
    let (mut model, mut seen, mut force, mut trust, mut want) =
        (String::new(), false, false, false, false);
    for w in words {
        if want {
            want = false;
            if !w.starts_with('-') && cursor_model_safe(w) {
                w.clone_into(&mut model);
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
                    if cursor_model_safe(m) {
                        m.clone_into(&mut model);
                    }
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

/// The nearest `agent` or `cursor-agent` ancestor's flags, climbing at most 16 parents.
fn cursor_cli_observed(from: u32) -> Option<CursorCli> {
    const CLIMB: usize = 16;
    let mut pid = from.to_string();
    for _ in 0..CLIMB {
        if pid.parse::<u64>().ok()? <= 1 {
            return None;
        }
        let args = crate::process::ps_text(&pid, &["-ww", "-o", "args="])?;
        if let Some(cli) = cursor_args(args.trim()) {
            return Some(cli);
        }
        pid = crate::process::ps_text(&pid, &["-o", "ppid="])?
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
    }
    None
}

/// `(force, trust)` when `recovery.cursorFlags` names a permission flag; `--yolo` is the
/// documented alias of `--force`. An empty list is not an override.
fn cursor_rules_override(site: &Site) -> Option<(bool, bool)> {
    site.path("rules").filter(|p| is_plain_file(p))?;
    let rules = crate::rules_loader::load(
        site,
        crate::rules_loader::Strictness::Lenient,
        &crate::decisions::ParkNotice,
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
fn cursor_turn(site: &Site, identity: &str, fields: &str, model: &str) -> io::Result<()> {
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
    let generation = usage::generation(site, crate::work_target::policy_shift_id(site).as_deref());
    let mut any = false;
    for entry in covered.split(';') {
        let Some((label, nr)) = entry.rsplit_once('@') else {
            continue;
        };
        if nr.is_empty() || !nr.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let label = dec(label);
        let receipt = crate::receipts::path(site, &label, None);
        crate::receipt_ledger::set_turns(
            &receipt,
            &label,
            &format!("{generation}:{nr}"),
            &usage::turns_for(site, &label, nr),
            model,
        )?;
        any = true;
    }
    if any {
        crate::receipts_index::write_index(site, false)?;
    }
    Ok(())
}

fn line_of(file: &Path, n: usize) -> String {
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
        .map(|p| line_of(&p, 1))
        .unwrap_or_default()
}

/// Whether the punch list moved under a Cursor worker: the shift ended, or a box is ticked.
fn cursor_shift_moved(site: &Site) -> bool {
    if site.path("ended").is_some_and(|e| is_plain_file(&e)) {
        return true;
    }
    site.path("punch-list")
        .and_then(|p| crate::punch_file::count(&p, 'x'))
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
    if fs::symlink_metadata(&record).is_ok_and(|m| m.file_type().is_symlink()) {
        fs::remove_file(&record)?;
    }
    crate::write::replace(&record, &format!("{id}\n"))
}

/// What the first Cursor hook recorded of the CLI launch: each field is `None` when the record
/// does not name it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CursorLaunch {
    pub model: Option<String>,
    pub force: Option<bool>,
    pub trust: Option<bool>,
}

/// The run's Cursor launch record; a model Cursor would not accept reads as named but empty.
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
    let Ok(out) = std::process::Command::new("agent")
        .arg("--list-models")
        .stderr(std::process::Stdio::null())
        .output()
    else {
        return false;
    };
    let list = String::from_utf8_lossy(&out.stdout);
    if list.trim().is_empty() {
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
    let worker = cursor_worker_id(site);
    let workspace = workspace.display().to_string();
    (!worker.is_empty() && !workspace.is_empty())
        .then(|| format!("agent --resume=\"{worker}\" --workspace \"{workspace}\""))
}

/// The adapter for `host`, when it is one this plugin ships.
#[must_use]
pub fn for_host(host: &str) -> Option<&'static dyn HostAdapter> {
    match host {
        "claude" => Some(&Claude),
        "codex" => Some(&Codex),
        "cursor" => Some(&Cursor),
        "antigravity" => Some(&Antigravity),
        _ => None,
    }
}
