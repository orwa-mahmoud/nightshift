//! The Codex watchman: it reads the rollout the session record names, resumes a resumable
//! thread first and otherwise starts a fresh `codex exec`, and reads Codex's own usage-limit
//! errors and resets.

use crate::system::fs::OnDisk as _;
use std::io::BufRead as _;
use std::path::{Path, PathBuf};

use crate::crew::agent_news::{self, News};
use crate::host::codex_chat;
use crate::host::host_adapter::{unattended_args, CODEX_READS_INPUT};
use crate::host::hosts;
use crate::host::limits;
use crate::host::limits::CodexTurn;
use crate::host::ownership::{self, Caller};
use crate::shift::lease;
use crate::shift::progress;
use crate::shift::revival::Revival;
use crate::shift::shift_records::{self, session_line};
use crate::shift::watch;
use nightshift_domain::progress::Snapshot;
use nightshift_domain::session_words::codex_identity_kind;

use super::codex_wake::{self, Woken};
use super::host::{Baseline, Clocked, Programs, Spawned, WatchHost};
use super::watched::{detail, Watch};

const PROGRAMS: Programs = Programs {
    names: &["codex"],
    tree: "codex",
    is_service,
};

/// Codex's options that take their value as the next word, of those that come before its command.
const OPTIONS_WITH_VALUE: [&str; 4] = ["-c", "--config", "--enable", "--disable"];

/// Codex's commands that serve its apps. They stay in the folder they were started from and run on
/// when no conversation works there; whether a chat they hold is open is [`codex_chat::is_open`]'s to
/// say.
const SERVICES: [&str; 2] = ["app-server", "exec-server"];

/// Whether a Codex command line is one of its [`SERVICES`].
fn is_service(line: &str) -> bool {
    let Some((_, given)) = line.split_once("codex ") else {
        return false;
    };
    let mut words = given.split_whitespace();
    while let Some(word) = words.next() {
        if OPTIONS_WITH_VALUE.contains(&word) {
            words.next();
        } else if !word.starts_with('-') {
            return SERVICES.contains(&word);
        }
    }
    false
}

/// A conversation that was woken and did not go on with the shift.
struct Silent {
    chat: String,
    /// When that was known, in epoch seconds: a sign of life before it is none any more.
    at: i64,
    why: String,
}

#[derive(Default)]
pub struct Codex {
    /// When the last errored turn this watchman logged completed.
    wedge_seen: Option<i64>,
    /// The rollout's size at the wake's baseline.
    rollout_seen: Baseline,
    silent: Option<Silent>,
    /// The news of its agents the session was last woken for.
    called: Vec<News>,
    /// The conversation that was woken in the round of tries under way.
    woke: bool,
    /// Why the shift's own conversation did not go on, in this round of tries.
    refused: Vec<String>,
    /// The session the owner was told the shift moved to.
    told_of: String,
}

/// A message a conversation that ended its turn may have missed: `ns wait-agents` looks every two
/// seconds, so what an agent did in the last ones of a turn is told after it.
const TURN_MARGIN: i64 = 5;

/// How long a silent conversation is not woken again, in seconds.
const STAYS_SILENT: i64 = 10 * 60;

fn rollout(w: &Watch) -> String {
    session_line(&w.site, 2)
}

/// The folder the conversation of `rollout` was started in, as the rollout's first line has it.
fn started_in(rollout: &str) -> Option<PathBuf> {
    let file = crate::system::fs::File::open(rollout).ok()?;
    let first = std::io::BufReader::new(file).lines().next()?.ok()?;
    let meta: serde_json::Value = serde_json::from_str(&first).ok()?;
    let dir = PathBuf::from(meta.pointer("/payload/cwd")?.as_str()?);
    dir.holds_folder().then_some(dir)
}

/// Whether the last turn of the shift's conversation ended on a usage limit, which every session of
/// the account meets.
fn is_limited(w: &Watch) -> bool {
    limits::codex_turn_error(Path::new(&rollout(w))) == "usage_limit_exceeded"
}

/// The id of the session the last try started, as Codex prints it when a session begins.
fn printed_session(w: &Watch) -> Option<String> {
    let from = w.last_try.borrow().output_from;
    let said = limits::tail_of_lines_from(&w.path("worker-output")?, from, u64::MAX)?;
    codex_chat::begun(&said).map(str::to_owned)
}

/// What Codex said when the last try failed: its own error, else the cause the try is counted under.
fn answer(w: &Watch) -> String {
    let from = w.last_try.borrow().output_from;
    w.path("worker-output")
        .and_then(|log| limits::tail_of_lines_from(&log, from, u64::MAX))
        .and_then(|said| {
            let line = said.lines().rfind(|l| l.starts_with("Error: "))?;
            Some(line.trim_start_matches("Error: ").trim().to_owned())
        })
        .unwrap_or_else(|| {
            if w.last_try.borrow().exit == Some(0) {
                "it ended without going on with the shift".to_owned()
            } else {
                w.cause()
            }
        })
}

/// Name `session` as the one the shift is worked in. Whether it was recorded.
fn record_session(w: &Watch, session: &str) -> bool {
    let transcript = codex_chat::rollout(session).map_or_default(|r| r.display().to_string());
    let caller = Caller {
        host: w.host.to_owned(),
        ..Caller::default()
    };
    match ownership::session_replace(&w.site, &caller, session, &transcript) {
        Ok(()) => true,
        Err(e) => {
            w.tell(&format!(
                "watchman: the session {session} was not recorded: {e}"
            ));
            false
        }
    }
}

/// Hand the shift, which nobody works now, to the conversation `chat`. Whether it has it.
fn give_to(w: &Watch, chat: &str) -> bool {
    if w.session() != chat && !record_session(w, chat) {
        return false;
    }
    lease::report("given to the conversation", lease::give_to(&w.site, chat));
    true
}

/// How a revival starts Codex.
struct Launch {
    argv: Vec<String>,
    /// Whether it resumes the recorded conversation.
    resumes: bool,
    dir: PathBuf,
}

impl Codex {
    fn grew(&self, w: &Watch) -> bool {
        self.rollout_seen.grew(&rollout(w))
    }

    /// The verdict a failed last turn gives, or `None` when the last turn did not fail.
    fn turn_verdict(&mut self, w: &Watch, peek: bool) -> Option<(String, Option<i64>)> {
        let path = rollout(w);
        let error = limits::codex_turn_error(Path::new(&path));
        if error.is_empty() || self.grew(w) {
            return None;
        }
        let limit = error == "usage_limit_exceeded";
        let reset = limit
            .then(|| limits::codex_limit_reset(Path::new(&path)))
            .filter(|r| *r > 0);
        if !peek {
            self.note_failed_turn(w, &path, &error, limit && reset.is_none());
        }
        if limit {
            if let Some(verdict) = Self::limit_verdict(w, reset) {
                return Some((verdict.into(), reset));
            }
        }
        if !peek {
            w.note("api-error", &error);
        }
        Some(("wedge".into(), reset))
    }

    /// Records a failed turn once: the pause it began, and the log lines that say the session is
    /// wedged on `error`, and whether a usage limit's reset is `reset_unknown`.
    fn note_failed_turn(&mut self, w: &Watch, path: &str, error: &str, reset_unknown: bool) {
        let failed = limits::codex_turn_error_at(Path::new(path));
        if failed == self.wedge_seen {
            return;
        }
        self.wedge_seen = failed;
        if let Err(e) = crate::host::usage::pause(
            &w.site,
            &format!("the session stopped on an API error ({error})"),
            failed,
        ) {
            eprintln!("nightshift: the pause was not recorded: {e}");
        }
        w.tell(&format!("watchman: the last turn ended on an API error ({error}) — the session is wedged, not working"));
        if reset_unknown {
            w.tell("watchman: Codex usage limit reset time is unknown");
        }
    }

    /// The verdict a usage limit gives: wait for a reset still ahead, or stay usage-limited when
    /// the owner turned off watching after one; `None` to treat it as any failed turn.
    fn limit_verdict(w: &Watch, reset: Option<i64>) -> Option<&'static str> {
        if reset.is_some_and(|r| crate::system::clock::epoch_now() < r) {
            return Some("wait");
        }
        (crate::shift::shift_end::rule(
            &w.site,
            "watchAfterUsageLimit",
            "NIGHTSHIFT_WATCH_AFTER_USAGE_LIMIT",
        ) == "false")
            .then_some("usage-limited")
    }

    /// Whether `chat` was woken a moment ago and stayed silent.
    fn stays_silent(&self, chat: &str) -> bool {
        self.silent.as_ref().is_some_and(|s| {
            s.chat == chat && crate::system::clock::seconds_since(s.at) < STAYS_SILENT
        })
    }

    /// Wake `chat` where it is open in Codex with `words`, and keep why it stayed silent.
    fn wake(&mut self, w: &Watch, chat: &str, words: &str) -> Woken {
        let failed = limits::codex_turn_error(Path::new(&rollout(w)));
        let woken = codex_wake::wake(w, chat, words);
        match &woken {
            Woken::GoesOn => {
                self.silent = None;
                w.woken(&failed);
            }
            Woken::Cut => {}
            Woken::Silent(why) => {
                self.silent = Some(Silent {
                    chat: chat.to_owned(),
                    at: crate::system::clock::epoch_now(),
                    why: why.clone(),
                });
                w.did_not_start(why);
                // What it wrote of a turn that came to nothing is no sign of life.
                self.rollout_seen.mark(&rollout(w));
            }
        }
        woken
    }

    /// Say in the shift log why `chat` did not go on, once, and keep it for the owner.
    fn refuse(&mut self, w: &Watch, how: &str, chat: &str, why: &str) {
        w.tell(&format!(
            "watchman: the chat {chat} could not be {how}: {why}"
        ));
        self.refused.push(format!("it could not be {how} ({why})"));
    }

    /// Wake `chat`, which is open in Codex, to go on with the shift; `None` when it stays silent.
    fn wake_to_go_on(&mut self, w: &Watch, chat: &str) -> Option<Spawned> {
        let woken = if self.stays_silent(chat) {
            Woken::Silent(self.silent.as_ref().map_or_default(|s| s.why.clone()))
        } else {
            let words = w.prompt_resume.shown();
            self.wake(w, chat, &words)
        };
        match woken {
            Woken::GoesOn => {
                self.woke = true;
                Some(Spawned::Revived)
            }
            Woken::Cut => Some(Spawned::Aborted),
            Woken::Silent(why) => {
                self.refuse(w, "woken", chat, &why);
                None
            }
        }
    }

    /// Bring the shift back in a conversation it has already: the owner's own first, then the one that
    /// took it on. Each is woken where it is open in Codex, and resumed when it is not or stays
    /// silent.
    fn bring_back(&mut self, w: &mut Watch) -> Spawned {
        let now = w.session();
        let mut chats = vec![shift_records::owners_chat(&w.site), now.clone()];
        chats.dedup();
        chats.retain(|chat| codex_identity_kind(chat) == "resumable");
        if chats.is_empty() {
            return self.spawn_rung(w, 1);
        }
        for chat in &chats {
            if !give_to(w, chat) {
                continue;
            }
            if codex_chat::is_open(chat) {
                if let Some(ended) = self.wake_to_go_on(w, chat) {
                    return ended;
                }
            }
            if is_limited(w) {
                break;
            }
            w.begin_try();
            match self.spawn_rung(w, 1) {
                Spawned::Failed => self.refuse(w, "resumed", chat, &answer(w)),
                ended => return ended,
            }
            if is_limited(w) {
                break;
            }
        }
        give_to(w, &now);
        Spawned::Failed
    }

    /// Follow the session a revival printed the id of: the shift's record names it even when no
    /// hook runs there, and the owner is told of a new one once it works on the shift.
    fn follow(&mut self, w: &Watch, before: &Snapshot, is_new: bool) {
        let Some(session) = printed_session(w) else {
            return;
        };
        if session != w.session() {
            record_session(w, &session);
        }
        let is_owners = session == shift_records::owners_chat(&w.site);
        if !is_new || is_owners || session == self.told_of {
            return;
        }
        let works = codex_chat::rollout(&session)
            .is_some_and(|r| limits::codex_turn_since(&r, 0) == CodexTurn::Works);
        if !works && !watch::moved_itself(&w.site, before) {
            return;
        }
        let open = hosts::resume_command(w.host, &session, &w.project);
        let why = if self.refused.is_empty() {
            "its own chat is none that Codex can open again".to_owned()
        } else {
            format!("in its own chat, {}", self.refused.join(", then "))
        };
        w.log(&format!(
            "watchman: the shift goes on in another Codex session, {session}: {why}"
        ));
        let shift = w.site.selected_shift().unwrap_or_default();
        let message = format!("The shift {shift} goes on in another Codex session, {session}, and no longer in its own chat. Why: {why}. Once that session has stopped, this opens it: `{open}`");
        w.tell_owner(&message);
        self.told_of = session;
    }

    fn spawn_rung(&mut self, w: &mut Watch, rung: usize) -> Spawned {
        w.link_work_target();
        let before = progress::read(&w.site).snapshot;
        let scope = crate::shift::recovery::effective_scope(&w.site, "codex");
        if crate::shift::recovery::refusal(&scope).is_some() {
            w.refuse_scope(&scope);
            return Spawned::Failed;
        }
        let sid = w.session();
        let launch = if w.agent_is_default {
            let Some(launch) = Self::launch(w, rung, &scope, &sid) else {
                return Spawned::Failed;
            };
            launch
        } else {
            Launch {
                argv: w.agent.split_whitespace().map(str::to_owned).collect(),
                resumes: rung == 1,
                dir: w.work_target.clone(),
            }
        };
        let watch: &Watch = w;
        let is_followed = watch.agent_is_default;
        let mut seen = || {
            if is_followed {
                self.follow(watch, &before, !launch.resumes);
            }
        };
        let child = watch.run_child_seen(
            &Revival {
                host: "codex",
                session: &sid,
                work_target: &launch.dir,
                project_env: "CODEX_PROJECT_DIR",
                project: &watch.project,
                argv: launch.argv,
                is_owners: !watch.agent_is_default,
                prompt: if launch.resumes {
                    &watch.prompt_resume
                } else {
                    &watch.prompt_fresh
                },
            },
            &mut seen,
        );
        seen();
        if let Some(ended) = w.cut_short(child) {
            return ended;
        }
        let limited = is_limited(w);
        if watch::revival_proved(&w.site, w.interval_min, &before, limited) {
            return Spawned::Revived;
        }
        detail("watchman: revival child returned without moving the shift — not counting it as a resume");
        Spawned::Failed
    }

    /// The `codex exec` command for a revival under `scope`: the first rung resumes the
    /// recorded thread `sid` when it is resumable, any other starts a fresh session on the
    /// project. A resumed thread goes on in the folder it was started in, which is the one its
    /// sandbox opens to it. `None` for a scope that names no sandbox to launch in.
    fn launch(w: &Watch, rung: usize, scope: &str, sid: &str) -> Option<Launch> {
        let sandbox = scope.strip_prefix("recorded:");
        let kind = codex_identity_kind(sid);
        let resume = rung == 1 && kind == "resumable";
        if !resume && kind != "resumable" && kind != "missing" {
            w.tell(&format!("watchman: recorded Codex identity is {kind} — starting a fresh session; the punch list is the handover"));
        }
        detail(&format!("watchman: reviving under launch scope {scope}"));
        if scope != "host-default" && sandbox.is_none() {
            return None;
        }
        let access = unattended_args(&w.site, &w.project, None, sandbox);
        let dir = resume
            .then(|| started_in(&rollout(w)))
            .flatten()
            .unwrap_or_else(|| w.work_target.clone());
        let outside = crate::host::host_adapter::codex_outside_git(&dir);
        let mut argv: Vec<String> = vec!["codex".into(), "exec".into()];
        if resume {
            argv.push("resume".into());
            argv.extend(outside);
            // `exec resume` takes no `-s` or `--add-dir`: the same access as config words.
            let mut words = access.iter();
            while let Some(word) = words.next() {
                match word.as_str() {
                    "-s" => {
                        if let Some(mode) = words.next() {
                            argv.extend(["-c".into(), format!("sandbox_mode=\"{mode}\"")]);
                        }
                    }
                    "--add-dir" => {
                        words.next();
                    }
                    _ => argv.push(word.clone()),
                }
            }
            argv.push(sid.to_owned());
        } else {
            argv.extend(access);
            argv.extend(outside);
            argv.extend(["--add-dir".into(), w.project.display().to_string()]);
        }
        argv.push(CODEX_READS_INPUT.to_owned());
        Some(Launch {
            argv,
            resumes: resume,
            dir,
        })
    }
}

impl WatchHost for Codex {
    fn setup(&mut self, _w: &mut Watch) {
        *self = Self::default();
    }

    fn verdict(&mut self, w: &Watch, peek: bool) -> (String, Option<i64>) {
        if let Some(v) = self.turn_verdict(w, peek) {
            return v;
        }
        let record = rollout(w);
        let is_alive = w.pulse_alive()
            && !self.silent.as_ref().is_some_and(|s| {
                s.chat == w.session()
                    && shift_records::pulse_epoch(&w.site).is_none_or(|at| at <= s.at)
            });
        let moved = self.grew(w) || is_alive;
        let (verdict, reset) = super::process_verdict(w, &PROGRAMS, &record, moved, peek);
        // A long command in an open conversation writes nothing until it ends.
        let is_busy = verdict == "dead"
            && codex_chat::is_open(&w.session())
            && limits::codex_turn_over(Path::new(&record)) == Some(false)
            && !codex_wake::is_stuck(w, Path::new(&record));
        (if is_busy { "silent".into() } else { verdict }, reset)
    }

    /// Codex records the end of a command a conversation left running, and begins no turn for it.
    fn unheard(&self, w: &Watch) -> Vec<News> {
        if !w.agent_is_default || !codex_chat::is_open(&w.session()) {
            return Vec::new();
        }
        let Some(ended) = limits::codex_turn_ended(Path::new(&rollout(w))) else {
            return Vec::new();
        };
        let news = agent_news::unheard_since(&w.site, ended - TURN_MARGIN);
        if news == self.called {
            Vec::new()
        } else {
            news
        }
    }

    fn call_back(&mut self, w: &mut Watch) -> bool {
        let news = self.unheard(w);
        if news.is_empty() {
            return false;
        }
        let chat = w.session();
        let lines: Vec<&str> = news.iter().map(|n| n.line.as_str()).collect();
        let lines = lines.join("; ");
        self.called.clone_from(&news);
        w.begin_try();
        let words = format!("{lines}. {}", w.prompt_resume_base.shown());
        match self.wake(w, &chat, &words) {
            Woken::GoesOn => {
                w.log(&format!(
                    "watchman: {lines} - the Coordinator's chat was woken in Codex and goes on"
                ));
                for one in &news {
                    if let Err(e) = agent_news::tell(&w.site, one) {
                        eprintln!("nightshift: this may be told again: {e}");
                    }
                }
                true
            }
            Woken::Cut => false,
            Woken::Silent(why) => {
                w.log(&format!(
                    "watchman: {lines} - the Coordinator's chat {chat} was woken in Codex and did not go on: {why}"
                ));
                false
            }
        }
    }

    fn spawn(&mut self, w: &mut Watch, attempt: usize, _total: usize) -> Spawned {
        if attempt > 1 {
            return self.spawn_rung(w, 2);
        }
        self.refused.clear();
        self.woke = false;
        if w.agent_is_default {
            self.bring_back(w)
        } else {
            self.spawn_rung(w, 1)
        }
    }

    fn clock_out(&mut self, w: &mut Watch, _why: &str) -> Clocked {
        // The clock-out revival's own outcome is read from the ended marker that follows.
        let _ = self.spawn_rung(w, 1);
        super::clock_out_pending(w)
    }

    fn rung_label(&self, w: &Watch, attempt: usize, _total: usize) -> String {
        if !w.agent_is_default {
            return "owner agent".into();
        }
        if attempt == 1 && codex_identity_kind(&w.session()) == "resumable" {
            "resuming the recorded conversation".into()
        } else {
            "fresh session".into()
        }
    }

    fn log_revived(&self, w: &Watch, how: &str) {
        if self.woke {
            w.log(&format!(
                "watchman: the session {how}; its chat was woken in Codex and goes on"
            ));
            return;
        }
        let id = w.session();
        let kind = codex_identity_kind(&id);
        if w.agent_is_default && kind != "resumable" && kind != "missing" {
            w.note("fresh-fallback", "");
            w.log(&format!("watchman: revival returned after the session {how} — a fresh session; the punch list is the handover"));
            return;
        }
        w.revived(how);
    }

    fn rebaseline(&mut self, w: &Watch) {
        self.rollout_seen.mark(&rollout(w));
    }

    fn transcript(&self, w: &Watch) -> String {
        rollout(w)
    }

    fn resume_command(&self, w: &Watch) -> String {
        let id = w.session();
        if codex_identity_kind(&id) == "resumable" {
            hosts::resume_command(w.host, &id, &w.project)
        } else {
            String::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::is_service;

    #[test]
    fn a_service_is_told_from_a_session_that_only_names_it() {
        for service in [
            "/opt/codex/bin/codex app-server --listen unix:// --managed-daemon",
            "codex -c features.code_mode_host=true app-server --analytics-default-enabled",
            "codex --enable respect_system_proxy exec-server --concurrent-requests 32",
        ] {
            assert!(is_service(service), "{service}");
        }
        for session in [
            "codex",
            "codex exec look at the app-server",
            "codex fix the app-server",
            "codex -c app-server exec go on",
            "codex resume 01a2b26c-d389-7f30-9f32-4c7be45757ea",
        ] {
            assert!(!is_service(session), "{session}");
        }
    }
}
