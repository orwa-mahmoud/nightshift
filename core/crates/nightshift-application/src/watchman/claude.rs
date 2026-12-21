//! The Claude Code watchman: it reads the conversation's transcript and process, resumes the
//! recorded conversation first, then `--continue`, then a fresh session, and knows Claude Code's
//! own usage-limit behaviour.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use nightshift_infra::host_adapter::CLAUDE_STREAM_ARGS;
use nightshift_infra::limits;
use nightshift_infra::process::{self, Alive};
use nightshift_infra::progress;
use nightshift_infra::prompt::Prompt;
use nightshift_infra::revival::{self, Child, Revival};
use nightshift_infra::shift_records::session_line;
use nightshift_infra::watch;

use super::{Clocked, Spawned, Watch, WatchHost};

/// The longest project folder name Claude Code writes before it shortens it.
const PROJECT_NAME_MAX: usize = 200;

#[derive(Default)]
pub struct Claude;

/// Where Claude Code keeps this project's transcripts: its config folder's `projects/`, under the
/// project path with every character outside ASCII letters and digits turned to `-`.
fn project_dir(project: &Path) -> Option<PathBuf> {
    let root = nightshift_infra::host_checks::claude_config_dir().join("projects");
    let slug: String = project
        .display()
        .to_string()
        .chars()
        .flat_map(|c| {
            if c.is_ascii_alphanumeric() {
                vec![c]
            } else if c.len_utf16() > 1 {
                vec!['-', '-']
            } else {
                vec!['-']
            }
        })
        .collect();
    if slug.is_empty() {
        return None;
    }
    if slug.len() <= PROJECT_NAME_MAX {
        return Some(root.join(slug));
    }
    let prefix = format!("{}-", &slug[..PROJECT_NAME_MAX]);
    let mut found = None;
    for entry in fs::read_dir(&root).ok()?.filter_map(Result::ok) {
        if entry.file_name().to_string_lossy().starts_with(&prefix) && entry.path().is_dir() {
            if found.is_some() {
                return None;
            }
            found = Some(entry.path());
        }
    }
    found
}

impl Claude {
    /// The conversation's transcript: the recorded one, else the newest in the project folder.
    fn resolve_transcript(w: &Watch) -> String {
        let recorded = session_line(&w.site, 2);
        if !recorded.is_empty() && Path::new(&recorded).is_file() {
            return recorded;
        }
        let Ok(entries) = fs::read_dir(&w.transcripts) else {
            return String::new();
        };
        entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "jsonl") && p.is_file())
            .max_by_key(|p| fs::metadata(p).and_then(|m| m.modified()).ok())
            .map_or_default(|p| p.display().to_string())
    }

    /// Any `claude` process working in the project: `Some(true)`, `Some(false)`, or `None` when
    /// the processes cannot be read.
    fn project_has_claude(w: &Watch) -> Option<bool> {
        for pid in process::named("claude")? {
            let Some(cwd) = process::cwd(&pid) else {
                continue;
            };
            let project = w.project.display().to_string();
            if cwd == project || cwd.starts_with(&format!("{project}/")) {
                return Some(true);
            }
        }
        Some(false)
    }

    /// Whether Claude Code's agent registry lists the recorded conversation.
    fn registry_state(id: &str) -> Option<bool> {
        if id.is_empty() {
            return None;
        }
        let out = Command::new("claude")
            .args(["agents", "--json"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&out.stdout);
        if !out.status.success() || !text.starts_with('[') {
            return None;
        }
        Some(text.contains(&format!("\"{id}\"")))
    }

    fn dead_limit_verdict(w: &Watch, t: &str) -> String {
        let record = Path::new(t);
        if !(limits::claude_limit_turn(record, false) || limits::claude_api_usage_limited(record)) {
            return "dead".into();
        }
        let action = limits::claude_idle_action(record, &w.project);
        if action != "silent" {
            return action.into();
        }
        let reset = limits::claude_limit_reset(record);
        if reset > 0 && nightshift_infra::clock::epoch_now() < reset {
            "auto-continue".into()
        } else {
            "limited".into()
        }
    }

    fn stopped_turn(w: &Watch, t: &str) -> String {
        if limits::claude_errored_tail(Path::new(t)) {
            if limits::claude_api_usage_limited(Path::new(t)) {
                "usage-limited".into()
            } else {
                "wedge".into()
            }
        } else {
            limits::claude_idle_action(Path::new(t), &w.project).into()
        }
    }

    /// The session's own subagents wrote since the last wake and are still at work: the session
    /// is waiting on them, not idle. Without a last wake, the watch interval stands in for it.
    fn subagents_working(w: &Watch, t: &Path) -> bool {
        let since = fs::metadata(&w.tick)
            .and_then(|m| m.modified())
            .unwrap_or_else(|_| {
                std::time::SystemTime::now()
                    .checked_sub(std::time::Duration::from_secs(w.interval_min * 60))
                    .unwrap_or(std::time::UNIX_EPOCH)
            });
        limits::claude_live_subagents(t, since) > 0
    }

    fn site_verdict(w: &Watch, t: &str) -> String {
        if !t.is_empty() && limits::claude_owner_paused(Path::new(t)) {
            return "esc".into();
        }
        let grew = !t.is_empty()
            && (newer(Path::new(t), &w.tick) || Self::subagents_working(w, Path::new(t)));
        if grew || watch::pulse_fresh(&w.site, w.interval_min) {
            return "alive".into();
        }
        let id = w.session();
        if !id.is_empty() {
            return Self::session_verdict(w, t, &id);
        }
        if !t.is_empty() && limits::claude_errored_tail(Path::new(t)) {
            return "wedge".into();
        }
        match Self::project_has_claude(w) {
            Some(true) => "tabs".into(),
            None => "unavailable".into(),
            Some(false) => "dead".into(),
        }
    }

    /// The verdict on the recorded session `id`: by its process, then by the host's registry of
    /// sessions, then by whether the project has Claude open at all.
    fn session_verdict(w: &Watch, t: &str, id: &str) -> String {
        let (pid, start) = w.recorded_pid();
        let ps = if pid.is_empty() {
            Alive::Invalid
        } else {
            process::recorded(&pid, &start)
        };
        if ps == Alive::Yes {
            return Self::stopped_turn(w, t);
        }
        let reg = Self::registry_state(id);
        if reg == Some(true) {
            return Self::stopped_turn(w, t);
        }
        if ps == Alive::No || reg == Some(false) {
            return Self::dead_limit_verdict(w, t);
        }
        match Self::project_has_claude(w) {
            Some(true) => "tabs".into(),
            None => "unavailable".into(),
            Some(false) if ps == Alive::Unknown => "unavailable".into(),
            Some(false) => Self::dead_limit_verdict(w, t),
        }
    }

    fn rung_agent(w: &Watch, attempt: usize, total: usize) -> String {
        if !w.agent_is_default {
            return w.agent.clone();
        }
        if attempt >= total && total > 1 {
            return "claude -p".into();
        }
        let id = w.session();
        if attempt == 1 && !id.is_empty() {
            format!("claude --resume {id} -p")
        } else {
            "claude --continue -p".into()
        }
    }

    fn rung_prompt(w: &Watch, attempt: usize, total: usize) -> Prompt {
        if attempt >= total && total > 1 {
            w.prompt_fresh.clone()
        } else {
            w.prompt_resume.clone()
        }
    }

    fn spawn_agent(w: &mut Watch, agent: &str, order: &Prompt) -> Spawned {
        w.link_work_target();
        let scope = nightshift_infra::recovery::effective_scope(&w.site, "claude");
        if nightshift_infra::recovery::refusal(&scope).is_some() {
            w.refuse_scope(&scope, true);
            return Spawned::Failed;
        }
        w.log(&format!("watchman: reviving under launch scope {scope}"));
        let before = progress::read(&w.site).snapshot;
        let mut argv: Vec<String> = agent.split_whitespace().map(str::to_owned).collect();
        if w.agent_is_default {
            // The default rung ends in `-p`; the project goes in before it.
            if argv.last().map(String::as_str) == Some("-p") {
                argv.pop();
            }
            argv.extend(["--add-dir".to_owned(), w.project.display().to_string()]);
            argv.extend(CLAUDE_STREAM_ARGS.map(str::to_owned));
            argv.push("-p".to_owned());
        }
        let child = revival::run_child(
            &w.site,
            &Revival {
                host: "claude",
                session: &w.session(),
                work_target: &w.work_target,
                project_env: "CLAUDE_PROJECT_DIR",
                project: &w.project,
                argv,
                is_owners: !w.agent_is_default,
                prompt: order,
            },
        );
        if child == Child::HandedOver {
            return Spawned::Aborted;
        }
        if child == Child::LeaseRefused {
            w.log(
                "watchman: process lease transfer failed — not spawning beside an unfenced session",
            );
            return Spawned::Failed;
        }
        let t = Self::resolve_transcript(w);
        let limited = limits::claude_limit_turn(Path::new(&t), false)
            || limits::claude_api_usage_limited(Path::new(&t));
        if watch::revival_proved(&w.site, w.interval_min, &before, limited) {
            return Spawned::Revived;
        }
        w.log("watchman: revival child returned without moving the shift — not counting it as a resume");
        Spawned::Failed
    }
}

fn newer(file: &Path, than: &Path) -> bool {
    let modified = |p: &Path| fs::metadata(p).and_then(|meta| meta.modified()).ok();
    match (modified(file), modified(than)) {
        (Some(x), Some(y)) => x > y,
        (Some(_), None) => true,
        _ => false,
    }
}

impl WatchHost for Claude {
    fn setup(&mut self, w: &mut Watch) {
        if w.agent_is_default {
            "claude --continue -p".clone_into(&mut w.agent);
        }
        w.transcripts = std::env::var("NIGHTSHIFT_WATCH_TRANSCRIPTS")
            .ok()
            .filter(|t| !t.is_empty())
            .map(PathBuf::from)
            .or_else(|| project_dir(&w.project))
            .unwrap_or_default();
    }

    fn verdict(&mut self, w: &Watch, peek: bool) -> (String, Option<i64>) {
        let t = Self::resolve_transcript(w);
        let mut v = Self::site_verdict(w, &t);
        let reset = (v == "auto-continue")
            .then(|| limits::claude_limit_reset(Path::new(&t)))
            .filter(|r| *r > 0);
        if v != "silent" || peek {
            return (v, reset);
        }
        let pids = w.live_pids();
        let fresh = !watch::pulse_stale(&w.site, w.interval_min, Some(w.started));
        let idle = if pids.is_empty() {
            nightshift_infra::idle::mark_quiet(&w.site, &t, fresh)
        } else {
            nightshift_infra::idle::take(&w.site, &t, fresh, &pids)
        };
        v = super::idle_verdict(idle).into();
        (v, reset)
    }

    fn spawn(&mut self, w: &mut Watch, attempt: usize, total: usize) -> Spawned {
        let agent = Self::rung_agent(w, attempt, total);
        let order = Self::rung_prompt(w, attempt, total);
        Self::spawn_agent(w, &agent, &order)
    }

    fn clock_out(&mut self, w: &mut Watch, _why: &str) -> Clocked {
        let agent = Self::rung_agent(w, 1, 2);
        let order = Self::rung_prompt(w, 1, 2);
        // The clock-out revival's own outcome is read from the ended marker that follows.
        let _ = Self::spawn_agent(w, &agent, &order);
        super::clock_out_pending(w)
    }

    fn rung_label(&self, w: &Watch, attempt: usize, total: usize) -> String {
        if !w.agent_is_default {
            return "owner agent".into();
        }
        if attempt >= total && total > 1 {
            return "fresh-session fallback".into();
        }
        if attempt == 1 && !w.session().is_empty() {
            "resuming the recorded conversation".into()
        } else {
            "--continue fallback".into()
        }
    }

    /// Give a dead revival's lease back to the recorded conversation and its process, when that
    /// process is still the recorded one.
    fn restore_lease(&self, w: &Watch) {
        let (pid, start) = w.recorded_pid();
        let alive = !pid.is_empty() && process::recorded(&pid, &start) == Alive::Yes;
        let process = alive.then_some((pid.as_str(), start.as_str()));
        let result = nightshift_infra::lease::restore_to(&w.site, &w.session(), process, |l| {
            l.nonce.is_empty()
                || l.pid.is_empty()
                || process::recorded(&l.pid, &l.start) == Alive::No
        });
        nightshift_infra::lease::report("restored", result);
    }

    fn revived_notice(&self, w: &Watch, how: &str) -> Option<String> {
        let id = w.session();
        if id.is_empty() {
            w.log("watchman: resumed session returned — re-checking next wake");
            return Some(format!(
                "the shift session {how} and the watchman revived it (details in shift-log.md)."
            ));
        }
        w.log(&format!("watchman: resumed session returned — the night is one thread: claude --resume {id} · vscode://anthropic.claude-code/open?session={id}"));
        Some(format!("the shift session {how} and the watchman revived it. One thread: claude --resume {id} · cursor://anthropic.claude-code/open?session={id} · vscode://anthropic.claude-code/open?session={id}"))
    }

    fn backoff_due(&self, w: &Watch) -> bool {
        let t = Self::resolve_transcript(w);
        !t.is_empty() && limits::claude_api_limited_tail(Path::new(&t))
    }

    fn transcript(&self, w: &Watch) -> String {
        Self::resolve_transcript(w)
    }

    fn resume_command(&self, w: &Watch) -> String {
        let id = w.session();
        if id.is_empty() {
            String::new()
        } else {
            format!("claude --resume {id}")
        }
    }
}
