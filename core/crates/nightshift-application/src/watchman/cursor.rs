//! The Cursor watchman. A dead IDE conversation is never passed to `agent --resume`: the revival
//! resumes the CLI worker this shift already minted, the recorded CLI conversation, or a CLI
//! worker minted for it, and relaunches that worker while it keeps ticking boxes. A headless
//! `agent -p` turn never meets the stop hook, so a shift that is over is clocked out with no agent,
//! once the bound session is gone or idle.

use crate::system::fs::OnDisk as _;
use std::path::PathBuf;

use crate::host::host_adapter::{self, CursorStore};
use crate::host::prompt::Prompt;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::shift::idle;
use crate::shift::lease;
use crate::shift::progress;
use crate::shift::recovery::{self, Hold};
use crate::shift::revival::{Child, Revival};
use crate::shift::shift_records::session_line;
use crate::shift::watch;
use crate::system::process::Alive;
use nightshift_domain::progress::Snapshot;

use super::ending::{end_shift, every_box_ticked};
use super::host::{Baseline, Clocked, Spawned, WatchHost};
use super::watched::{detail, Watch};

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
            self.worker = crate::system::env::var("NIGHTSHIFT_CURSOR_TEST_WORKER")
                .unwrap_or_else(|_| "minted-cli-worker".into());
            return true;
        }
        let program = crate::host::hosts::cli_of("cursor");
        let Ok(minted) = crate::crew::worker::mint_cursor_chat(&program) else {
            w.did_not_start("Cursor opened no CLI conversation for it");
            if self.mint_failed.is_link() {
                if let Err(e) = crate::system::fs::remove_file(&self.mint_failed) {
                    eprintln!(
                        "nightshift: {} was not removed: {e}",
                        self.mint_failed.display()
                    );
                }
            }
            if let Err(e) = crate::system::fs::write(
                &self.mint_failed,
                format!("{}\n", crate::system::clock::epoch_now()),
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
            if let Err(e) = crate::system::fs::remove_file(&rec) {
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
            w.tell(&format!("watchman: recorded model {model} is not in the Cursor model list — using the CLI default"));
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
            w.tell("watchman: launch options that could not be read use the CLI default");
        }
        let mut argv = vec![
            crate::host::hosts::cli_of("cursor"),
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
        w.run_child(&Revival {
            host: "cursor",
            session: &self.worker,
            work_target: &w.work_target,
            project_env: "CURSOR_PROJECT_DIR",
            project: &w.project,
            argv,
            is_owners: !w.agent_is_default,
            prompt,
        })
    }

    /// The scope a revival runs under; `None`, said in the shift log, when it is refused.
    fn usable_scope(w: &mut Watch) -> Option<String> {
        if !w.agent_is_default {
            return Some(String::new());
        }
        let scope = recovery::effective_scope(&w.site, "cursor");
        if scope.starts_with("unavailable:") {
            w.refuse_scope(&scope);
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
            (!l.nonce.is_empty() || l.pid.is_empty()) && !crate::shift::fence::lease_pid_live(&l)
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
            let child = self.launch_worker(w, &prompt);
            if w.cut_short(child).is_some() {
                break;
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

/// Ends the shift whose conversation has just ended with every item ticked and no closing record
/// missing, where no stop hook ran. Called by the session-end hook of the conversation that holds it.
pub fn session_ended(site: &Site) {
    if every_box_ticked(site) {
        end_shift(site, "cursor", "session end", "ticked", "ended");
    }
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
            detail(&format!("watchman: reviving under launch scope {scope}"));
        }
        let child = self.launch_worker(w, &prompt);
        if let Some(ended) = w.cut_short(child) {
            self.forget_fresh_worker(w);
            return ended;
        }
        if !watch::revival_proved(&w.site, w.interval_min, &before, false) {
            detail("watchman: revival child returned without moving the shift — not counting it as a resume");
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
        if end_shift(&w.site, w.host, "watchman", why, how) {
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

    fn log_revived(&self, w: &Watch, how: &str) {
        let Some(cmd) = host_adapter::cursor_resume_command(&w.site, &w.project) else {
            return;
        };
        w.log(&format!("watchman: revived in a CLI worker after the session {how} — to see it, run this in a terminal: {cmd}; to stop it, ask Nightshift to stop"));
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
