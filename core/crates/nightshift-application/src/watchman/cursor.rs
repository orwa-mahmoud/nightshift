//! The Cursor watchman. A dead IDE conversation is never passed to `agent --resume`: the revival
//! resumes the CLI worker this shift already minted, the recorded CLI conversation, or a CLI
//! worker minted for it, and relaunches that worker while it keeps ticking boxes. A headless
//! `agent -p` turn never meets the stop hook, so a shift that is over is clocked out from here,
//! with no agent, once the bound session is gone or idle.

use std::path::PathBuf;

use nightshift_domain::progress::Snapshot;
use nightshift_infra::host_adapter::{self, CursorStore};
use nightshift_infra::lock::PidLock;
use nightshift_infra::ownership::{self, Caller, Mode, Verdict};
use nightshift_infra::process::{self, Alive};
use nightshift_infra::prompt::Prompt;
use nightshift_infra::recovery::{self, Hold};
use nightshift_infra::revival::{self, Child, Revival};
use nightshift_infra::shift_records::session_line;
use nightshift_infra::site::Site;
use nightshift_infra::state_dir::is_plain_file;
use nightshift_infra::{
    closing, evidence, idle, lease, list_history, progress, punch_file, shift_end, shift_log, watch,
};

use super::{Baseline, Clocked, Spawned, Watch, WatchHost};

/// The site lock's attempts before a clock-out gives up on it.
const LOCK_TRIES: u32 = 20;

#[derive(Default)]
pub struct Cursor {
    transcript_seen: Baseline,
    /// Where a failed mint is recorded, so the next wake does not mint again.
    mint_failed: PathBuf,
    /// The CLI conversation the revival runs in, and whether this revival minted it.
    worker: String,
    worker_fresh: bool,
    /// The recorded model is gone from Cursor's list: revivals leave it out.
    model_gone: bool,
    said: Said,
}

/// What the shift log was already told this watch.
#[derive(Default)]
struct Said {
    launch: bool,
    model: bool,
}

/// How the bound session stands before a clock-out.
enum Quiet {
    /// No process of the shift is left.
    Gone,
    /// Its idle processes were stopped.
    Idle,
    /// Still working, or not idle long enough.
    Working,
    /// Idle, but its processes could not be stopped.
    Unstoppable,
}

fn transcript(w: &Watch) -> String {
    session_line(&w.site, 2)
}

impl Cursor {
    fn grew(&self, w: &Watch) -> bool {
        self.transcript_seen.grew(&transcript(w))
    }

    fn mint_failed(&self) -> bool {
        is_plain_file(&self.mint_failed)
    }

    fn site_alive(&self, w: &Watch) -> bool {
        w.recorded_alive() == Alive::Yes || self.grew(w) || w.lease_pid_live() || w.pulse_alive()
    }

    /// The CLI conversation to revive in. `false` when none can be had.
    fn resolve_worker(&mut self, w: &Watch) -> bool {
        self.worker = host_adapter::cursor_worker_id(&w.site);
        self.worker_fresh = false;
        if !self.worker.is_empty() {
            return true;
        }
        if self.mint_failed() {
            return false;
        }
        self.worker_fresh = true;
        let origin = w.session();
        if host_adapter::cursor_store(&transcript(w)) == CursorStore::Cli && !origin.is_empty() {
            self.worker = origin;
            return true;
        }
        if !w.agent_is_default {
            self.worker = std::env::var("NIGHTSHIFT_CURSOR_TEST_WORKER")
                .unwrap_or_else(|_| "minted-cli-worker".into());
            return true;
        }
        let Ok(minted) = nightshift_infra::worker::mint_cursor_chat("agent") else {
            w.log("watchman: could not mint a CLI worker — not passing the IDE conversation to agent --resume");
            if self.mint_failed.is_symlink() {
                if let Err(e) = std::fs::remove_file(&self.mint_failed) {
                    eprintln!(
                        "nightshift: {} was not removed: {e}",
                        self.mint_failed.display()
                    );
                }
            }
            if let Err(e) = std::fs::write(
                &self.mint_failed,
                format!("{}\n", nightshift_infra::clock::epoch_now()),
            ) {
                eprintln!(
                    "nightshift: {} was not written: {e}",
                    self.mint_failed.display()
                );
            }
            return false;
        };
        self.worker = minted;
        true
    }

    /// Forget a worker this revival minted and could not run.
    fn forget_fresh_worker(&self, w: &Watch) {
        if !self.worker_fresh || host_adapter::cursor_worker_id(&w.site) != self.worker {
            return;
        }
        if let Some(rec) = w.site.path("worker") {
            if let Err(e) = std::fs::remove_file(&rec) {
                eprintln!("nightshift: {} was not removed: {e}", rec.display());
            }
        }
    }

    /// Whether the recorded model is to be left out: Cursor no longer lists it.
    fn model_omitted(&mut self, w: &Watch, model: &str) -> bool {
        if self.model_gone {
            return true;
        }
        if model.is_empty() || !host_adapter::cursor_model_missing(model) {
            return false;
        }
        self.model_gone = true;
        if !self.said.model {
            self.said.model = true;
            w.log(&format!("watchman: recorded model {model} is not in the Cursor model list — using the CLI default"));
            watch::park(&w.site, &format!("the Cursor model {model} is not available; the revival uses the host default and does not name another model"));
        }
        true
    }

    /// The `agent` command line that resumes the worker with the launch the shift was started
    /// under.
    fn default_argv(&mut self, w: &Watch) -> Vec<String> {
        let launch = host_adapter::cursor_launch(&w.site);
        if (launch.model.is_none() || launch.force.is_none()) && !self.said.launch {
            self.said.launch = true;
            w.log("watchman: launch options that could not be read use the CLI default");
        }
        let mut argv = vec![
            "agent".to_owned(),
            format!("--resume={}", self.worker),
            "-p".into(),
            "--workspace".into(),
            w.project.display().to_string(),
            "--output-format".into(),
            "stream-json".into(),
        ];
        if let Some(model) = launch.model.filter(|m| !m.is_empty()) {
            if !self.model_omitted(w, &model) {
                argv.extend(["--model".to_owned(), model]);
            }
        }
        if launch.force == Some(true) {
            argv.push("--force".into());
        }
        if launch.trust != Some(false) {
            argv.push("--trust".into());
        }
        argv
    }

    fn launch_worker(&mut self, w: &Watch, prompt: &Prompt) -> Child {
        let argv = if w.agent_is_default {
            self.default_argv(w)
        } else {
            w.agent.split_whitespace().map(str::to_owned).collect()
        };
        revival::run_child(
            &w.site,
            &Revival {
                host: "cursor",
                session: &self.worker,
                work_target: &w.work_target,
                project_env: "CURSOR_PROJECT_DIR",
                project: &w.project,
                argv,
                is_owners: !w.agent_is_default,
                prompt,
            },
        )
    }

    /// The scope a revival runs under; `None`, said in the shift log, when it is refused.
    fn usable_scope(w: &mut Watch) -> Option<String> {
        if !w.agent_is_default {
            return Some(String::new());
        }
        let scope = recovery::effective_scope(&w.site, "cursor");
        if scope.starts_with("unavailable:") {
            w.refuse_scope(&scope, false);
            return None;
        }
        Some(scope)
    }

    /// Whether the worker exited while the shift still has work it was making headway on.
    fn relaunch_due(w: &Watch, before: &Snapshot) -> bool {
        if !w.exists("armed")
            || w.exists("stop")
            || !w.exists("punch-list")
            || w.plain("ended")
            || w.plain("session-end")
        {
            return false;
        }
        if w.deadline_passed() {
            return false;
        }
        if w.open_boxes().is_none_or(|open| open == 0) || !watch::moved_itself(&w.site, before) {
            return false;
        }
        lease::load(&w.site).is_some_and(|l| {
            (!l.nonce.is_empty() || l.pid.is_empty())
                && !nightshift_infra::fence::lease_pid_live(&l)
        })
    }

    fn relaunch(&mut self, w: &mut Watch, mut before: Snapshot) {
        while Self::relaunch_due(w, &before) {
            before = progress::read(&w.site).snapshot;
            if Self::usable_scope(w).is_none() {
                break;
            }
            let open = w.open_boxes().map_or_default(|n| n.to_string());
            w.log(&format!(
                "watchman: CLI worker {} exited with {open} open — relaunching it",
                self.worker
            ));
            let prompt = w.prompt_resume.clone();
            match self.launch_worker(w, &prompt) {
                Child::LeaseRefused => {
                    w.log("watchman: process lease transfer failed — not spawning beside an unfenced session");
                    break;
                }
                Child::HandedOver => break,
                Child::Exited(_) | Child::NotStarted => {}
            }
        }
    }

    /// Whether the bound session is gone, or idle long enough to stop and clock out.
    fn quiet(&self, w: &Watch) -> Quiet {
        if self.grew(w) || w.pulse_alive() {
            return Quiet::Working;
        }
        let pids = w.live_pids();
        if pids.is_empty() {
            return Quiet::Gone;
        }
        match idle::take_for_clock_out(&w.site, &transcript(w), &pids) {
            idle::Idle::Revive => Quiet::Idle,
            idle::Idle::Unstoppable => Quiet::Unstoppable,
            idle::Idle::Quiet | idle::Idle::Unavailable | idle::Idle::Stuck => Quiet::Working,
        }
    }
}

/// Ends the shift whose own background worker has just ended with every item ticked and no closing
/// record missing. Called by the worker's launcher, so nobody waits for the watchman to find the
/// session quiet. A shift that another process took over meanwhile is left to it.
pub fn worker_ended(site: &Site, nonce: &str) {
    let Some(lease) = lease::load(site).filter(|l| l.host == "cursor") else {
        return;
    };
    // The nonce names the worker's own lease even before its pid is on it, which a worker that
    // ends at once can beat.
    let ours = !nonce.is_empty() && lease.nonce == nonce;
    let launcher = process::parent(&std::process::id().to_string()).unwrap_or_default();
    let mine =
        ours || lease.pid == launcher || process::recorded(&lease.pid, &lease.start) == Alive::No;
    let count = |mark| {
        site.path("punch-list")
            .and_then(|p| punch_file::count(&p, mark))
            .unwrap_or(0)
    };
    let armed = site.path("armed").is_some_and(|a| a.exists());
    if armed && mine && count('x') > 0 && count(' ') == 0 {
        end_shift(site, "worker", "ticked", "ended");
    }
}

/// The summary and detail of the ending `why`, after the deadline's own notes. A shift with no
/// open box and no blocking evidence missing that quitting time ends without its closing records
/// is done, as at the clock-out gate: the shift log names what is missing, and no stop-work order
/// is written.
fn ending_words(
    site: &Site,
    why: &str,
    how: &str,
    ticked: usize,
    total: usize,
) -> (String, String) {
    match why {
        "stop" => {
            let reason = site
                .path("stop")
                .and_then(|f| std::fs::read_to_string(f).ok())
                .and_then(|t| t.lines().next().map(|l| l.trim().to_owned()))
                .filter(|r| !r.is_empty())
                .map_or_default(|r| format!(" ({r})"));
            (
                format!("shift ended{reason}: {ticked}/{total} done"),
                format!("stop-work order, session {how}"),
            )
        }
        "deadline" => {
            let detail = format!("deadline passed, session {how}");
            let otherwise_done = ticked == total && evidence::hold(site).is_none();
            let unrecorded = otherwise_done
                .then(|| closing::quitting_time_line(site))
                .flatten();
            if let Some(line) = unrecorded {
                shift_log::note(site, &line);
                return (format!("shift done: {ticked}/{total}"), detail);
            }
            if let Some(stop) = site.path("stop") {
                if let Err(e) = std::fs::write(&stop, "deadline\n") {
                    eprintln!("nightshift: {} was not written: {e}", stop.display());
                }
            }
            shift_log::note(
                site,
                &format!("quitting time — shift ended, {ticked}/{total} done, items left open"),
            );
            (
                format!("quitting time: {ticked}/{total} done, items left open"),
                detail,
            )
        }
        _ => (
            format!("shift done: {ticked}/{total}"),
            format!("every box ticked, session {how}"),
        ),
    }
}

/// The shared ending of a shift no agent clocks out, run by `who` under the site lock. `false`, said
/// in the shift log, when the shift could not be ended.
pub(crate) fn end_shift(site: &Site, who: &str, why: &str, how: &str) -> bool {
    let log = |line: &str| shift_log::note(site, &format!("{who}: {line}"));
    let caller = Caller {
        host: "cursor".into(),
        nonce: std::env::var("NIGHTSHIFT_LEASE_NONCE").unwrap_or_default(),
        generation: std::env::var("NIGHTSHIFT_LEASE_GENERATION").unwrap_or_default(),
        ..Caller::default()
    };
    if let Verdict::Refuse(m) = ownership::unbound(site, &caller, Mode::Gate, false) {
        log(&format!("clock-out refused: ownership — {m}"));
        return false;
    }
    if let Verdict::Refuse(m) = ownership::ownership(site, &caller, Mode::Gate) {
        log(&format!("clock-out refused: ownership — {m}"));
        return false;
    }
    let punch = site.path("punch-list");
    let open = punch
        .as_deref()
        .and_then(|p| punch_file::count(p, ' '))
        .unwrap_or(0);
    let ticked = punch
        .as_deref()
        .and_then(|p| punch_file::count(p, 'x'))
        .unwrap_or(0);
    let total = open + ticked;
    if why == "ticked" {
        // Whether the list moved only decides the shift-log line the note writes itself.
        let _ = list_history::note(site);
        match evidence::park_unreadable(site) {
            Ok(note) if !note.is_empty() => log(&note),
            Ok(_) => {}
            Err(e) => log(&e),
        }
        if let Some(hold) = evidence::hold(site) {
            log(&format!("clock-out refused: {hold}"));
            return false;
        }
        if let Some(hold) = closing::hold(site) {
            log(&format!("clock-out refused: {hold}"));
            return false;
        }
    }
    let Some(_held) = site
        .path("lock")
        .and_then(|l| PidLock::acquire(&l, LOCK_TRIES))
    else {
        log("clock-out refused: site lock stayed busy");
        return false;
    };
    nightshift_infra::deadline::settle(site);
    let passed = nightshift_infra::deadline::in_force(site)
        .is_some_and(|at| nightshift_infra::clock::epoch_now() >= at);
    if why == "deadline" && !passed {
        return false;
    }
    let (summary, detail) = ending_words(site, why, how, ticked, total);
    log(&format!("clocking out — {detail}"));
    if !shift_end::end(site, &summary) {
        log("clock-out refused: the ended marker was not written");
        return false;
    }
    if let Some(run) = site.selected_shift() {
        crate::verbs::clean::after(
            site.workspace(),
            &run,
            crate::verbs::clean::After::Completion,
        );
    }
    true
}

impl WatchHost for Cursor {
    fn clock_out_how(&self) -> &'static str {
        "clocking out without an agent once the session is quiet"
    }

    fn stop_clocks_out(&self) -> bool {
        true
    }

    fn setup(&mut self, w: &mut Watch) {
        self.mint_failed = w.path("mint-failed").unwrap_or_default();
        self.transcript_seen.clear();
        self.worker.clear();
        self.worker_fresh = false;
    }

    fn verdict(&mut self, w: &Watch, peek: bool) -> (String, Option<i64>) {
        if self.grew(w) || w.pulse_alive() {
            return ("alive".into(), None);
        }
        let rec = w.recorded_alive();
        let lease_live = w.lease_pid_live();
        let pids = w.live_pids();
        if !pids.is_empty() {
            if peek {
                return ("silent".into(), None);
            }
            match idle::take(&w.site, &transcript(w), false, &pids) {
                idle::Idle::Revive => {}
                other => return (super::idle_verdict(other).into(), None),
            }
        }
        if rec == Alive::Unknown && !lease_live {
            return ("unavailable".into(), None);
        }
        if host_adapter::cursor_worker_id(&w.site).is_empty() && self.mint_failed() {
            return ("silent".into(), None);
        }
        ("dead".into(), None)
    }

    fn spawn(&mut self, w: &mut Watch, attempt: usize, _total: usize) -> Spawned {
        w.link_work_target();
        let before = progress::read(&w.site).snapshot;
        let Some(scope) = Self::usable_scope(w) else {
            return Spawned::Failed;
        };
        if !self.resolve_worker(w) {
            return Spawned::Failed;
        }
        if self.worker_fresh && self.site_alive(w) {
            w.log("watchman: session activity while the CLI worker was minted — not reviving");
            return Spawned::Aborted;
        }
        let prompt = if self.worker_fresh || attempt >= 2 {
            w.prompt_fresh.clone()
        } else {
            w.prompt_resume.clone()
        };
        if self.worker_fresh {
            if let Err(e) = host_adapter::cursor_worker_write(&w.site, &self.worker) {
                eprintln!("nightshift: the CLI worker was not recorded: {e}");
                return Spawned::Failed;
            }
        }
        if w.agent_is_default {
            w.log(&format!("watchman: reviving under launch scope {scope}"));
        }
        match self.launch_worker(w, &prompt) {
            Child::LeaseRefused => {
                w.log(
                    "watchman: process lease transfer failed — not spawning beside an unfenced session",
                );
                self.forget_fresh_worker(w);
                return Spawned::Failed;
            }
            Child::HandedOver => {
                self.forget_fresh_worker(w);
                return Spawned::Aborted;
            }
            Child::Exited(_) | Child::NotStarted => {}
        }
        if !watch::revival_proved(&w.site, w.interval_min, &before, false) {
            w.log("watchman: revival child returned without moving the shift — not counting it as a resume");
            self.forget_fresh_worker(w);
            lease::report("restored", lease::restore_interactive(&w.site));
            return Spawned::Failed;
        }
        self.relaunch(w, before);
        Spawned::Revived
    }

    fn clock_out(&mut self, w: &mut Watch, why: &str) -> Clocked {
        let how = match self.quiet(w) {
            Quiet::Working => return Clocked::Waits,
            Quiet::Unstoppable => {
                w.log("watchman: clock-out refused: idle worker could not be stopped");
                return Clocked::FailedQuiet;
            }
            Quiet::Gone => "gone",
            Quiet::Idle => "idle",
        };
        if end_shift(&w.site, "watchman", why, how) {
            Clocked::Ended
        } else {
            Clocked::FailedQuiet
        }
    }

    fn rung_label(&self, w: &Watch, _attempt: usize, _total: usize) -> String {
        let worker = host_adapter::cursor_worker_id(&w.site);
        if worker.is_empty() {
            "minting a CLI worker".into()
        } else {
            format!("resuming CLI worker {worker}")
        }
    }

    fn revived_notice(&self, w: &Watch, how: &str) -> Option<String> {
        let cmd = host_adapter::cursor_resume_command(&w.site, &w.project)?;
        w.log(&format!("watchman: revived in a CLI worker — {cmd}"));
        Some(format!("the shift session {how} and the watchman revived it in a CLI worker. To see it, run this in a terminal: {cmd}. To stop it, ask Nightshift to stop."))
    }

    fn rebaseline(&mut self, w: &Watch) {
        self.transcript_seen.mark(&transcript(w));
    }

    fn transcript(&self, w: &Watch) -> String {
        transcript(w)
    }

    fn resume_command(&self, w: &Watch) -> String {
        host_adapter::cursor_resume_command(&w.site, &w.project).unwrap_or_default()
    }

    fn hold(&mut self, w: &mut Watch) -> bool {
        if !w.agent_is_default {
            return false;
        }
        match recovery::hold(&w.site, "cursor") {
            Hold::Clear => false,
            Hold::Stuck => true,
            Hold::NewlyStuck(scope) => {
                let refusal = recovery::refusal(&scope).unwrap_or_default();
                w.log(&format!(
                    "watchman: {refusal}. Recovery cannot restore this configured scope."
                ));
                w.log(&format!(
                    "watchman: the work is untouched. {}",
                    recovery::repair(&w.site, &scope)
                ));
                w.log("watchman: unattended revival and clock-out stay refused until recovery.launchScope changes");
                true
            }
        }
    }
}
