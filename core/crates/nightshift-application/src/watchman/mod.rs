//! `ns watchman --host <host>`: the night watchman. It wakes every `watchMinutes`, stands down
//! on a stop-work order, an ended shift or the owner's own session end, clocks out a shift whose
//! work is done or whose deadline passed, and revives a session that died, wedged, went idle or
//! stopped at a usage limit, moving the coordinator along its fallback where the owner set one.
//! What differs between hosts is behind [`WatchHost`].

mod antigravity;
mod claude;
mod codex;
mod cursor;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use nightshift_domain::state_kind::{refuse_message, StateKind};
use nightshift_infra::process::{self, Alive};
use nightshift_infra::shift_end::rule;
use nightshift_infra::site::Site;
use nightshift_infra::state_dir::is_plain_file;
use nightshift_infra::watch::{self, Growth, Install};
use nightshift_infra::{coordinator, idle, lease, punch_file, shift_log, shift_records, usage};

/// How a revival attempt ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spawned {
    Revived,
    /// Session activity appeared while the revival was prepared.
    Aborted,
    Failed,
}

/// How a clock-out attempt ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clocked {
    Ended,
    /// The session is still working; the clock-out waits.
    Waits,
    Failed,
    /// Failed, and the host already said why.
    FailedQuiet,
}

/// What a host's watchman does differently.
pub(crate) trait WatchHost {
    /// What the clock-out is, in the shift log's words.
    fn clock_out_how(&self) -> &'static str {
        "spawning the clock-out (attempt 1/1)"
    }
    /// Whether a stop-work order is clocked out by the watchman rather than stood down on.
    fn stop_clocks_out(&self) -> bool {
        false
    }
    /// The host's command when the owner named none, and where its records live.
    fn setup(&mut self, w: &mut Watch);
    /// The site's verdict, and the limit's reset when the verdict waits on one.
    fn verdict(&mut self, w: &Watch, peek: bool) -> (String, Option<i64>);
    /// One revival attempt.
    fn spawn(&mut self, w: &mut Watch, attempt: usize, total: usize) -> Spawned;
    /// One clock-out attempt for `why` (`ticked`, `deadline`, `stop`).
    fn clock_out(&mut self, w: &mut Watch, why: &str) -> Clocked;
    /// The revival rung, as the shift log names it.
    fn rung_label(&self, w: &Watch, attempt: usize, total: usize) -> String;
    /// Give a dead revival's lease back to the recorded conversation.
    fn restore_lease(&self, w: &Watch) {
        lease::report("restored", lease::restore_interactive(&w.site));
    }
    /// The notice a revival leaves the owner, after its log line; `None` for none.
    fn revived_notice(&self, w: &Watch, how: &str) -> Option<String>;
    /// Mark the wake's baseline for growth checks.
    fn rebaseline(&mut self, w: &Watch) {
        touch(&w.tick);
    }
    /// Whether failed revivals back off (an API limit in the transcript).
    fn backoff_due(&self, _w: &Watch) -> bool {
        false
    }
    /// The record the host keeps of the conversation: its transcript or rollout.
    fn transcript(&self, w: &Watch) -> String {
        shift_records::session_line(&w.site, 2)
    }
    /// The command that resumes the conversation by hand.
    fn resume_command(&self, w: &Watch) -> String;
    /// Whether this wake holds without a verdict.
    fn hold(&mut self, _w: &mut Watch) -> bool {
        false
    }
}

/// The watchman's state across wakes.
pub struct Watch {
    pub host: &'static str,
    pub site: Site,
    pub project: PathBuf,
    pub work_target: PathBuf,
    pub interval_min: u64,
    pub agent: String,
    pub agent_is_default: bool,
    pub max_wakes: u64,
    pub retry_spacing: String,
    pub prompt_resume: String,
    pub prompt_fresh: String,
    /// The owner's fresh revival prompt as the rules give it, before the handoff is added.
    pub prompt_fresh_base: String,
    pub notify: String,
    pub tick: PathBuf,
    pub pidfile: PathBuf,
    pub program: PathBuf,
    pub root: PathBuf,
    /// When this watchman started: a pulse older than that is not this watch's evidence.
    pub started: i64,
    pub recovery_refused: bool,
    pub transcripts: PathBuf,
    growth: Growth,
}

fn touch(p: &Path) {
    if let Err(e) = std::fs::write(p, "") {
        eprintln!("nightshift: {} was not written: {e}", p.display());
    }
}

/// A record's size at the wake's baseline, to tell whether it grew since.
#[derive(Default)]
pub struct Baseline(Option<u64>);

fn size(path: &str) -> Option<u64> {
    std::fs::metadata(path)
        .ok()
        .filter(std::fs::Metadata::is_file)
        .map(|m| m.len())
}

impl Baseline {
    pub fn mark(&mut self, path: &str) {
        self.0 = size(path);
    }

    pub fn clear(&mut self) {
        self.0 = None;
    }

    pub fn grew(&self, path: &str) -> bool {
        matches!((self.0, size(path)), (Some(seen), Some(now)) if now != seen)
    }
}

/// Whether a process named one of `programs` works in the project; `None` when the processes
/// cannot be read.
fn program_in_project(w: &Watch, programs: &[&str]) -> Option<bool> {
    let project = w.project.display().to_string();
    let mut any = false;
    for name in programs {
        any |= process::named(name)?
            .iter()
            .any(|p| process::cwd(p).as_deref() == Some(project.as_str()));
    }
    Some(any)
}

/// How a host shows up among processes: the programs its sessions run as, and the one whose
/// process tree marks the recorded session's own.
pub struct Programs {
    pub names: &'static [&'static str],
    pub tree: &'static str,
}

/// The verdict of a host known by its process alone: activity first, then the recorded
/// process (idle-checked unless `peek`), then a live session of the host elsewhere in the
/// project.
pub fn process_verdict(
    w: &Watch,
    programs: &Programs,
    record: &str,
    grew: bool,
    peek: bool,
) -> (String, Option<i64>) {
    if grew || w.pulse_alive() {
        return ("alive".into(), None);
    }
    let (pid, _) = w.recorded_pid();
    let rec = w.recorded_alive();
    let in_project = program_in_project(w, programs.names);
    if rec == Alive::Yes {
        let roots: Vec<u32> = pid.parse().into_iter().collect();
        if in_project == Some(true)
            && idle::host_outside_tree(programs.tree, &w.project.display().to_string(), &roots)
        {
            return ("tabs".into(), None);
        }
        if peek {
            return ("silent".into(), None);
        }
        return (
            idle_verdict(idle::take(&w.site, record, false, &roots)).into(),
            None,
        );
    }
    if in_project == Some(true) {
        return ("tabs".into(), None);
    }
    if rec == Alive::Unknown || (in_project.is_none() && rec != Alive::No) {
        return ("unavailable".into(), None);
    }
    ("dead".into(), None)
}

/// The verdict an idle check gives.
pub fn idle_verdict(idle: idle::Idle) -> &'static str {
    match idle {
        idle::Idle::Revive => "dead",
        idle::Idle::Unavailable => "unavailable",
        idle::Idle::Stuck => "stuck",
        idle::Idle::Quiet | idle::Idle::Unstoppable => "silent",
    }
}

/// After a clock-out revival returned: the shift ended and its lease is released, or the lease
/// goes back to the recorded conversation and the clock-out failed.
pub fn clock_out_pending(w: &Watch) -> Clocked {
    if w.plain("ended") {
        lease::report("released", lease::release(&w.site));
        return Clocked::Ended;
    }
    touch(&w.tick);
    lease::report("restored", lease::restore_interactive(&w.site));
    Clocked::Failed
}

impl Watch {
    pub fn log(&self, line: &str) {
        if let Err(e) = shift_log::append(&self.site, line) {
            eprintln!("nightshift: the shift log was not written ({line}): {e}");
        }
    }

    pub fn note(&self, code: &str, detail: &str) {
        watch::note(&self.site, code, detail);
    }

    fn path(&self, key: &str) -> Option<PathBuf> {
        self.site.path(key)
    }

    fn plain(&self, key: &str) -> bool {
        self.path(key).is_some_and(|p| is_plain_file(&p))
    }

    fn exists(&self, key: &str) -> bool {
        self.path(key).is_some_and(|p| p.is_file())
    }

    pub fn open_boxes(&self) -> Option<usize> {
        self.path("punch-list")
            .and_then(|p| punch_file::count(&p, ' '))
    }

    pub fn session(&self) -> String {
        shift_records::session_line(&self.site, 1)
    }

    fn all_done(&self) -> bool {
        self.open_boxes() == Some(0) && nightshift_infra::evidence::hold(&self.site).is_none()
    }

    fn deadline_passed(&self) -> bool {
        let file = self
            .path("deadline")
            .filter(|p| is_plain_file(p))
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|t| t.chars().filter(|c| !c.is_whitespace()).collect::<String>())
            .and_then(|t| t.parse::<i64>().ok());
        let policy = nightshift_infra::work_target::policy_deadline(&self.site);
        let target = match (file, policy) {
            (Some(f), Some(p)) => Some(f.min(p)),
            (f, p) => f.or(p),
        };
        target.is_some_and(|t| nightshift_infra::clock::epoch_now() >= t)
    }

    /// The recorded conversation's process: its pid and start time.
    pub fn recorded_pid(&self) -> (String, String) {
        (
            shift_records::session_line(&self.site, 3)
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect(),
            shift_records::session_line(&self.site, 4).trim().to_owned(),
        )
    }

    /// Whether the recorded process is the one still running; `No` when none is recorded.
    pub fn recorded_alive(&self) -> Alive {
        let (pid, start) = self.recorded_pid();
        if pid.is_empty() {
            Alive::No
        } else {
            process::recorded(&pid, &start)
        }
    }

    /// Whether the lease's own process is alive.
    pub fn lease_pid_live(&self) -> bool {
        lease::load(&self.site).is_some_and(|l| nightshift_infra::fence::lease_pid_live(&l))
    }

    /// A pulse since this watch began, or one too recent to call stale.
    pub fn pulse_alive(&self) -> bool {
        watch::pulse_fresh(&self.site, self.interval_min)
            || !watch::pulse_stale(&self.site, self.interval_min, Some(self.started))
    }

    /// The live processes of the shift: the recorded one, then the lease's when it differs.
    pub fn live_pids(&self) -> Vec<u32> {
        let (pid, start) = self.recorded_pid();
        let mut pids: Vec<u32> = Vec::new();
        if !pid.is_empty() && process::recorded(&pid, &start) == Alive::Yes {
            pids.extend(pid.parse::<u32>().ok());
        }
        if let Some(l) = lease::load(&self.site) {
            if nightshift_infra::fence::lease_pid_live(&l) && l.pid != pid {
                pids.extend(l.pid.parse::<u32>().ok());
            }
        }
        pids
    }

    /// Refuse a revival under `scope`, saying why and what the owner can do. `stop_retries`
    /// ends the retry ladder too.
    pub fn refuse_scope(&mut self, scope: &str, stop_retries: bool) {
        if stop_retries {
            self.recovery_refused = true;
        }
        let refusal = nightshift_infra::recovery::refusal(scope).unwrap_or_default();
        self.log(&format!(
            "watchman: {refusal}. Recovery cannot restore this configured scope."
        ));
        self.log(&format!(
            "watchman: the work is untouched. {}",
            nightshift_infra::recovery::repair(&self.site, scope)
        ));
        self.note("recovery-scope-unavailable", "");
    }

    /// Refresh the work-target link a revival starts in.
    pub fn link_work_target(&self) {
        if let Err(e) = nightshift_infra::setup::ensure_work_target_link(&self.site) {
            eprintln!("nightshift: the work-target link was not refreshed: {e}");
        }
    }

    fn limit_record(&self, h: &dyn WatchHost) -> PathBuf {
        let t = h.transcript(self);
        PathBuf::from(if t.is_empty() {
            shift_records::session_line(&self.site, 2)
        } else {
            t
        })
    }
}

fn usage_error(message: &str) -> ExitCode {
    eprintln!("watchman: {message}");
    ExitCode::from(1)
}

/// The command line: every flag is optional but the host.
#[derive(Default)]
struct Args {
    host: String,
    project: PathBuf,
    run: Option<String>,
    interval: Option<String>,
    agent: Option<String>,
    max_wakes: u64,
}

fn parse(args: &[String]) -> Result<Args, ExitCode> {
    let mut a = Args {
        project: std::env::current_dir().unwrap_or_default(),
        ..Args::default()
    };
    let mut i = 0;
    while i < args.len() {
        let value = || {
            args.get(i + 1)
                .cloned()
                .ok_or_else(|| usage_error(&format!("{} needs a value", args[i])))
        };
        match args[i].as_str() {
            "--host" => a.host = value()?,
            "--project" => a.project = PathBuf::from(value()?),
            "--run" => a.run = Some(value()?),
            "--interval" => a.interval = Some(value()?),
            "--agent" => a.agent = Some(value()?),
            "--max-wakes" => {
                a.max_wakes = value()?
                    .parse()
                    .map_err(|_| usage_error("--max-wakes takes whole wakes"))?;
            }
            other => return Err(usage_error(&format!("unknown argument: {other}"))),
        }
        i += 2;
    }
    Ok(a)
}

/// The watchman adapters of the hosts the plugin ships, by host name.
pub(crate) fn shipped() -> Vec<(&'static str, crate::host_registry::WatchmanFactory)> {
    vec![
        ("claude", || Box::new(claude::Claude)),
        ("codex", || Box::new(codex::Codex::default())),
        ("cursor", || Box::new(cursor::Cursor::default())),
        ("antigravity", || {
            Box::new(antigravity::Antigravity::default())
        }),
    ]
}

fn host_for(name: &str) -> Option<Box<dyn WatchHost>> {
    crate::host_registry::watchman(name)
}

/// `ns watchman --host <host> [--project DIR] [--run NAME] [--interval MIN] [--agent CMD]
/// [--max-wakes N]`.
pub fn run(args: &[String]) -> u8 {
    match start(args) {
        Ok(code) | Err(code) => code,
    }
}

fn exit_code(code: ExitCode) -> u8 {
    u8::from(code != ExitCode::SUCCESS)
}

/// The site the watch runs on, refused when its state is not one this copy reads.
fn open_site(project: &Path, run: Option<String>) -> Result<(PathBuf, Site), u8> {
    let Ok(project) = std::fs::canonicalize(project) else {
        eprintln!("watchman: cannot cd to {}", project.display());
        return Err(1);
    };
    if !project
        .join(nightshift_domain::layout::STATE_FOLDER)
        .is_dir()
    {
        eprintln!("watchman: no .nightshift at {}", project.display());
        return Err(1);
    }
    let Ok(site) = Site::open(&project, run.or_else(crate::verbs::named_run)) else {
        eprintln!("watchman: the layout table cannot be read");
        return Err(1);
    };
    let kind = nightshift_infra::state_dir::kind(&project);
    if matches!(kind, StateKind::Malformed | StateKind::Future) {
        watch::note(
            &site,
            "unsupported-state",
            if kind == StateKind::Future {
                "future"
            } else {
                "malformed"
            },
        );
        eprintln!("watchman: {}", refuse_message(kind));
        return Err(1);
    }
    Ok((project, site))
}

const SETUP_HINT: &str = "run Setup again (/nightshift:setup on Claude Code; ask Nightshift to set up on Codex or Cursor)";

/// What the rules say the watch runs with.
struct Knobs {
    interval_min: u64,
    agent: String,
    agent_is_default: bool,
    retry_spacing: String,
    prompt_resume: String,
    prompt_fresh: String,
}

/// The knobs from the command line and the rules; a rule the watch cannot arm without is refused,
/// with the note and the line that say which.
fn knobs(
    site: &Site,
    project: &Path,
    interval: Option<String>,
    agent: Option<String>,
) -> Result<Knobs, u8> {
    let interval = interval.unwrap_or_else(|| rule(site, "watchMinutes", "NIGHTSHIFT_WATCH"));
    let Ok(interval_min) = interval.parse::<u64>() else {
        watch::note(site, "unreadable-rules", "watchMinutes");
        eprintln!("watchman: watchMinutes missing or not whole minutes — {} absent or incomplete; {SETUP_HINT}", site.name("rules"));
        return Err(1);
    };
    let (agent, agent_is_default) = if let Some(a) = agent {
        (a, false)
    } else {
        let named = rule(site, "watchAgent", "NIGHTSHIFT_WATCH_AGENT");
        let default = named.is_empty();
        (named, default)
    };
    let expand = |t: &str| {
        nightshift_domain::layout::expand_injected(
            site.table(),
            &project.display().to_string(),
            nightshift_domain::layout::layout_version(site.state()),
            &site.selected_run().unwrap_or_default(),
            t,
        )
    };
    let k = Knobs {
        interval_min,
        agent,
        agent_is_default,
        retry_spacing: rule(site, "watchRetrySeconds", "NIGHTSHIFT_WATCH_RETRY"),
        prompt_resume: expand(&rule(site, "revivalPrompt", "NIGHTSHIFT_REVIVAL_PROMPT")),
        prompt_fresh: expand(&rule(site, "freshRevivalPrompt", "NIGHTSHIFT_FRESH_PROMPT")),
    };
    for (key, value) in [
        ("watchRetrySeconds", &k.retry_spacing),
        ("revivalPrompt", &k.prompt_resume),
        ("freshRevivalPrompt", &k.prompt_fresh),
    ] {
        if value.is_empty() {
            watch::note(site, "unreadable-rules", key);
            eprintln!(
                "watchman: {key} missing — {} absent or incomplete; {SETUP_HINT}",
                site.name("rules")
            );
            if let Err(e) = shift_log::append(
                site,
                &format!("watchman: rules.json is missing {key} — cannot arm; {SETUP_HINT}"),
            ) {
                eprintln!("nightshift: the shift log was not written: {e}");
            }
            return Err(1);
        }
    }
    Ok(k)
}

fn start(args: &[String]) -> Result<u8, u8> {
    let a = parse(args).map_err(exit_code)?;
    let Some(host) = nightshift_infra::hosts::names()
        .into_iter()
        .find(|h| *h == a.host)
    else {
        eprintln!("watchman: no host named {}", a.host);
        return Err(1);
    };
    let Some(mut adapter) = host_for(host) else {
        eprintln!("watchman: {host} has no native watchman yet");
        return Err(1);
    };
    let root = nightshift_infra::plugin::root().unwrap_or_default();
    let owner = nightshift_infra::hosts::installing_host(&root);
    if owner != "any" && owner != host {
        return Ok(0);
    }
    let (project, site) = open_site(&a.project, a.run)?;
    // The watch runs from its workspace, so it holds no other folder open for as long as it lives.
    if let Err(e) = std::env::set_current_dir(&project) {
        eprintln!("watchman: cannot cd to {}: {e}", project.display());
        return Err(1);
    }
    let k = knobs(&site, &project, a.interval, a.agent)?;
    if k.interval_min == 0 {
        return Ok(0);
    }
    let work_target =
        nightshift_infra::work_target::work_target(&site).unwrap_or_else(|_| project.clone());
    let (Some(tick), Some(pidfile)) = (site.path("watchman-tick"), site.path("watchman")) else {
        eprintln!("watchman: this layout keeps no watchman records");
        return Err(1);
    };
    let mut w = Watch {
        host,
        notify: rule(&site, "notifyCommand", "NIGHTSHIFT_NOTIFY_CMD"),
        site,
        project,
        work_target,
        interval_min: k.interval_min,
        agent: k.agent,
        agent_is_default: k.agent_is_default,
        max_wakes: a.max_wakes,
        retry_spacing: k.retry_spacing,
        prompt_resume: k.prompt_resume,
        prompt_fresh_base: k.prompt_fresh.clone(),
        prompt_fresh: k.prompt_fresh,
        tick,
        pidfile,
        program: std::env::current_exe().unwrap_or_default(),
        root,
        started: nightshift_infra::clock::epoch_now(),
        recovery_refused: false,
        transcripts: PathBuf::new(),
        growth: Growth::default(),
    };
    adapter.setup(&mut w);
    if let Err(m) = watch::claim(&w.pidfile, &w.program, &w.root, host) {
        eprintln!("{m}");
        return Err(1);
    }
    let code = watch_loop(&mut w, adapter.as_mut());
    if watch::holds(&w.pidfile) {
        if let Err(e) = std::fs::remove_file(&w.pidfile) {
            eprintln!("nightshift: {} was not removed: {e}", w.pidfile.display());
        }
    }
    Ok(code)
}

/// Why a stand-down or retry stops: the first reason the site no longer needs a revival.
fn hold_reason(w: &Watch, h: &mut dyn WatchHost) -> Option<String> {
    if w.exists("stop") {
        return Some("stop-work order".into());
    }
    if w.plain("ended") || !w.exists("punch-list") {
        return Some("shift ended".into());
    }
    if w.all_done() {
        return Some("all boxes ticked".into());
    }
    if w.deadline_passed() {
        return Some("deadline passed".into());
    }
    if w.plain("session-end") {
        return Some("clean session end".into());
    }
    let (v, _) = h.verdict(w, true);
    Some(match v.as_str() {
        "alive" => "session activity".into(),
        "esc" => "owner Esc".into(),
        "tabs" => format!("a live {} session in the project", w.host),
        "unavailable" => "process evidence unavailable".into(),
        "wait" => "a usage limit that has not reset".into(),
        "auto-continue" => "Claude Code waiting for the usage limit to reset".into(),
        _ => return None,
    })
}

/// The loop's own changing state.
struct Pace {
    wake: u64,
    standby_prev: String,
    down_notified: bool,
    limit_far_reset: Option<i64>,
    wait_min: u64,
    clock_wait_said: bool,
}

impl Pace {
    fn standby(&mut self, w: &Watch, verdict: &str, code: &str, line: &str, detail: &str) {
        w.note(code, detail);
        if self.standby_prev != verdict {
            w.log(&format!("watchman: {line}"));
        }
        verdict.clone_into(&mut self.standby_prev);
        self.down_notified = false;
    }

    fn back_off(&mut self, interval: u64) {
        let cap = 60.max(interval);
        self.wait_min = (self.wait_min * 2).min(cap);
    }
}

fn sleep_for(w: &Watch, pace: &Pace) {
    let base = std::env::var("NIGHTSHIFT_WATCH_SLEEP")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(w.interval_min * 60);
    let seconds = base * pace.wait_min / w.interval_min.max(1);
    std::thread::sleep(std::time::Duration::from_secs(seconds));
}

/// What a wake decided: stand down with this code, or carry on.
enum Wake {
    Exit(u8),
    Next,
}

fn watch_loop(w: &mut Watch, h: &mut dyn WatchHost) -> u8 {
    w.log(&format!("watchman armed · every {}m", w.interval_min));
    h.rebaseline(w);
    touch(&w.tick);
    let mut pace = Pace {
        wake: 0,
        standby_prev: String::new(),
        down_notified: false,
        limit_far_reset: None,
        wait_min: w.interval_min,
        clock_wait_said: false,
    };
    let mut immediate = std::env::var("NIGHTSHIFT_WATCH_IMMEDIATE").as_deref() == Ok("1");
    loop {
        if immediate {
            immediate = false;
        } else {
            sleep_for(w, &pace);
        }
        pace.wake += 1;
        if let Wake::Exit(code) = wake(w, h, &mut pace) {
            return code;
        }
        let record = h.transcript(w);
        watch::hooks_observe(&w.site, w.host, &record, &mut w.growth);
        h.rebaseline(w);
        touch(&w.tick);
        if w.max_wakes > 0 && pace.wake >= w.max_wakes {
            return 7;
        }
    }
}

/// The armed marker gone, or the last worker ended blocked: `Some` ends the watch.
fn disarmed_or_blocked(w: &Watch, h: &dyn WatchHost) -> Option<u8> {
    if !w.exists("armed") {
        w.note("owner-disarm", "");
        w.log("watchman: the armed marker is gone — standing down");
        return Some(0);
    }
    if w.plain("worker-blocked") {
        let host = shift_records::session_host(&w.site);
        let limited = nightshift_infra::host_adapter::for_host(&host)
            .is_some_and(|a| a.limit_turn_ended(&w.limit_record(h), false));
        if limited {
            if let Some(f) = w.path("worker-blocked") {
                if let Err(e) = std::fs::remove_file(&f) {
                    eprintln!("nightshift: {} was not removed: {e}", f.display());
                }
            }
        } else {
            w.note("stand-down", "the last worker ended blocked");
            w.log("watchman: the last worker ended blocked and parked why — not reviving until Start is run again");
            return Some(0);
        }
    }
    None
}

/// The stand-downs every wake checks first. `Some` ends the watch.
fn stand_downs(w: &Watch, h: &dyn WatchHost) -> Option<u8> {
    if let Some(code) = disarmed_or_blocked(w, h) {
        return Some(code);
    }
    if !watch::holds(&w.pidfile) {
        if is_plain_file(&w.pidfile) {
            w.note("stand-down", "watchman pidfile taken over");
            w.log("watchman: another watchman owns this site — standing down");
        } else {
            w.note("stand-down", "watchman pidfile gone");
            w.log("watchman: the watchman pidfile is gone — standing down");
        }
        return Some(0);
    }
    if w.exists("stop") && !h.stop_clocks_out() {
        w.note("owner-stop", "");
        w.log("watchman: stop-work order — standing down");
        return Some(0);
    }
    if w.plain("ended") {
        w.note("completed", "");
        return Some(0);
    }
    if !w.exists("punch-list") {
        w.note("stand-down", "punch list missing");
        return Some(0);
    }
    let owner = shift_records::session_host(&w.site);
    if owner != w.host {
        w.note("wrong-host", &owner);
        w.log(&format!(
            "watchman: shift is owned by {owner} — standing down"
        ));
        return Some(0);
    }
    None
}

/// Re-run the watchman from another plugin copy's binary, replacing this process's work.
fn reexec(w: &Watch, root: &Path) -> Option<u8> {
    let program = nightshift_infra::plugin::core_exe(root)?;
    let mut cmd = std::process::Command::new(&program);
    cmd.args(["watchman", "--host", w.host, "--project"])
        .arg(&w.project)
        .args([
            "--interval",
            &w.interval_min.to_string(),
            "--max-wakes",
            &w.max_wakes.to_string(),
        ])
        .env("NIGHTSHIFT_WATCH_IMMEDIATE", "1")
        .env("NIGHTSHIFT_PLUGIN_ROOT", root);
    if !w.agent_is_default {
        cmd.args(["--agent", &w.agent]);
    }
    if let Err(e) = std::fs::remove_file(&w.pidfile) {
        eprintln!("nightshift: {} was not released: {e}", w.pidfile.display());
    }
    match cmd.status() {
        Ok(s) => Some(u8::try_from(s.code().unwrap_or(1)).unwrap_or(1)),
        Err(e) => {
            w.log(&format!(
                "watchman: could not re-run {}: {e}",
                program.display()
            ));
            None
        }
    }
}

/// Which copy runs this watch: `Some` ends this process's watch.
fn settle(w: &Watch) -> Result<(), Option<u8>> {
    match watch::install_plan(&w.site, w.host, &w.root) {
        Install::Stay => Ok(()),
        Install::Reexec { root, message } => {
            w.log(&message);
            reexec(w, &root).map_or(Ok(()), |code| Err(Some(code)))
        }
        Install::Pending { reason, message } => {
            w.note("install-pending", reason);
            w.log(&format!("{message} — checking once more on the next wake"));
            Err(None)
        }
        Install::StandDown { reason, message } => {
            let cmd = nightshift_infra::installs::watchman_start_command(
                w.host,
                &w.project,
                Some(&w.root),
            );
            let code = if reason == "hooks-unusable" {
                "install-mismatch"
            } else {
                "install-removed"
            };
            w.note(code, reason);
            w.log(&format!("{message} — standing down. Run {cmd}"));
            watch::park(&w.site, &format!("{message}. Run {cmd}"));
            Err(Some(0))
        }
    }
}

fn clock_out(w: &mut Watch, h: &mut dyn WatchHost, why: &str, pace: &mut Pace) -> Wake {
    match why {
        "ticked" => w.log(&format!(
            "watchman: every box ticked but the shift never clocked out — {}",
            h.clock_out_how()
        )),
        "deadline" => w.log(&format!(
            "watchman: quitting time passed with the site quiet — {}",
            h.clock_out_how()
        )),
        _ => w.log(&format!(
            "watchman: stop-work order with the site quiet — {}",
            h.clock_out_how()
        )),
    }
    match h.clock_out(w, why) {
        Clocked::Ended => {
            w.note(
                match why {
                    "ticked" => "completed",
                    "deadline" => "deadline",
                    _ => "owner-stop",
                },
                "",
            );
            Wake::Exit(0)
        }
        Clocked::Waits => {
            if !pace.clock_wait_said {
                w.log("watchman: clock-out waits — session still working");
            }
            pace.clock_wait_said = true;
            Wake::Next
        }
        Clocked::Failed => {
            w.note("clock-out-failed", "");
            w.log("watchman: clock-out attempt 1/1 returned without releasing the shift — standing down");
            Wake::Exit(0)
        }
        Clocked::FailedQuiet => {
            w.note("clock-out-failed", "");
            Wake::Exit(0)
        }
    }
}

fn wake(w: &mut Watch, h: &mut dyn WatchHost, pace: &mut Pace) -> Wake {
    if let Some(code) = stand_downs(w, h) {
        return Wake::Exit(code);
    }
    match settle(w) {
        Ok(()) => {}
        Err(Some(code)) => return Wake::Exit(code),
        Err(None) => return Wake::Next,
    }
    if h.hold(w) {
        return Wake::Next;
    }
    if let Some(why) = shift_over(w) {
        if !h.stop_clocks_out() && clock_out_waits(w, h, pace) {
            return Wake::Next;
        }
        return clock_out(w, h, why, pace);
    }
    if w.plain("session-end") {
        w.note("clean-session-end", "");
        w.log("watchman: clean session end — the owner closed it; standing down (start re-arms)");
        return Wake::Exit(0);
    }
    revive_or_stand_by(w, h, pace)
}

/// Why the shift is over, when it is: an order to stop, every item ticked, or the deadline.
fn shift_over(w: &Watch) -> Option<&'static str> {
    if w.exists("stop") {
        Some("stop")
    } else if w.all_done() {
        Some("ticked")
    } else if w.deadline_passed() {
        Some("deadline")
    } else {
        None
    }
}

/// Whether the clock-out waits: while the session is still working, or stopped on a usage limit
/// that has not reset.
fn clock_out_waits(w: &mut Watch, h: &mut dyn WatchHost, pace: &mut Pace) -> bool {
    let (v, reset) = h.verdict(w, true);
    if v == "alive" {
        if !pace.clock_wait_said {
            w.log("watchman: clock-out waits — session still working");
        }
        pace.clock_wait_said = true;
        return true;
    }
    if v == "wait" {
        let detail = reset.map_or_default(|r| r.to_string());
        pace.standby(w, "wait", "usage-limit", "the session stopped on a usage limit that has not reset — the clock-out waits for the reset", &detail);
        return true;
    }
    false
}

fn verdict_after_limits(w: &Watch, verdict: String) -> String {
    if matches!(verdict.as_str(), "usage-limited" | "idle") {
        if rule(
            &w.site,
            "watchAfterUsageLimit",
            "NIGHTSHIFT_WATCH_AFTER_USAGE_LIMIT",
        ) == "false"
        {
            return "usage-limit".into();
        }
        if verdict == "usage-limited" {
            return "limited".into();
        }
    }
    verdict
}

fn revive_or_stand_by(w: &mut Watch, h: &mut dyn WatchHost, pace: &mut Pace) -> Wake {
    let (raw, mut reset) = h.verdict(w, false);
    let mut verdict = verdict_after_limits(w, raw);
    if matches!(verdict.as_str(), "alive" | "esc" | "tabs") {
        idle::note_busy(&w.site);
    }
    if verdict == "alive" {
        coordinator::clear(&w.site);
    }
    let record = w.limit_record(h);
    match coordinator::decide(&w.site, &verdict, &record) {
        coordinator::Decision::Switch { dest, why, reset } => {
            if let Some(code) = switch_coordinator(w, &dest, why, reset) {
                return Wake::Exit(code);
            }
        }
        coordinator::Decision::Hold(line) => {
            pace.standby(w, "hold", "usage-limit", &line, "");
            return Wake::Next;
        }
        coordinator::Decision::Stay => {}
    }
    match verdict.as_str() {
        "alive" => pace.limit_far_reset = None,
        "wait" | "auto-continue" | "idle" | "limited" => {
            if pace.limit_far_reset.is_none() {
                let far = reset.unwrap_or_else(|| coordinator::limit_reset(w.host, &record));
                if coordinator::reset_too_far(&w.site, far) {
                    pace.limit_far_reset = Some(far);
                }
            }
            if pace.limit_far_reset.is_some() {
                verdict = "limit-far".into();
            }
        }
        _ => {}
    }
    let detail = reset.take().map_or_default(|r| r.to_string());
    if matches!(verdict.as_str(), "wedge" | "limited" | "dead" | "idle") {
        return revive(w, h, pace, &verdict);
    }
    stand_by(w, pace, &verdict, detail)
}

/// A verdict that does not revive: carry on, stand by for it, or end the watch.
fn stand_by(w: &Watch, pace: &mut Pace, verdict: &str, detail: String) -> Wake {
    match verdict {
        "gone" => return Wake::Exit(0),
        "alive" => {
            pace.standby_prev.clear();
            pace.down_notified = false;
            pace.wait_min = w.interval_min;
        }
        "esc" => {
            w.note("esc-standby", "");
            if pace.standby_prev != "esc" {
                pause(w, "owner pressed Esc");
                w.log("watchman: owner pressed Esc — standing by, not resuming (STOP ends the shift; resuming re-arms)");
            }
            "esc".clone_into(&mut pace.standby_prev);
            pace.down_notified = false;
        }
        "silent" => pace.standby(
            w,
            "silent",
            "silent-standby",
            "the shift session is alive with a quiet transcript — long silent work; standing by",
            "",
        ),
        "tabs" => pace.standby(
            w,
            "tabs",
            "silent-standby",
            &format!("a {} session is live in this project — standing by", w.host),
            "",
        ),
        "wait" => pace.standby(
            w,
            "wait",
            "usage-limit",
            "the session stopped on a usage limit that has not reset — standing by until it does",
            &detail,
        ),
        "auto-continue" => pace.standby(
            w,
            "auto-continue",
            "idle-after-limit",
            "idle-after-limit — Claude Code is waiting for the usage limit to reset; standing by",
            &detail,
        ),
        "usage-limit" => {
            if pace.standby_prev != "usage-limit" {
                pause(w, "usage limit");
            }
            let d = if detail.is_empty() {
                "revival after a usage limit is off".to_owned()
            } else {
                detail
            };
            pace.standby(w, "usage-limit", "usage-limit", "the session stopped on a usage limit and revival after a usage limit is off (watchAfterUsageLimit) — standing by for the owner", &d);
        }
        "limit-far" => {
            if pace.standby_prev != "limit-far" {
                pause(w, "usage limit");
            }
            let far = pace.limit_far_reset.unwrap_or(0);
            let when = nightshift_infra::clock::local_time(
                far,
                nightshift_infra::clock::Precision::Minute,
            )
            .unwrap_or_default();
            pace.standby(w, "limit-far", "usage-limit", &format!("the usage limit resets {when}, more than {}h away (watchLimitMaxWaitHours) — not reviving; standing by for the owner", coordinator::max_wait_hours(&w.site)), &far.to_string());
        }
        "unavailable" => pace.standby(
            w,
            "unavailable",
            "process-evidence-unavailable",
            "process evidence unavailable — standing down, not reviving",
            "",
        ),
        "stuck" => pace.standby(
            w,
            "stuck",
            "idle-stuck",
            "idle recovery failed twice — not reviving again",
            "",
        ),
        _ => {}
    }
    Wake::Next
}

fn pause(w: &Watch, why: &str) {
    if let Err(e) = usage::pause(&w.site, why, None) {
        eprintln!("nightshift: the pause was not recorded: {e}");
    }
}

/// What a fresh session is started with: the owner's revival prompt, then the short handoff made
/// from the run's records as they stand now.
fn fresh_prompt(w: &Watch) -> String {
    format!(
        "{}\n\n{}",
        w.prompt_fresh_base,
        nightshift_infra::handoff::brief(&w.site)
    )
}

/// Start the coordinator on its next destination as a background worker, then hand the watch to
/// that host's watchman. `Some` ends this watch.
fn switch_coordinator(
    w: &Watch,
    dest: &coordinator::Dest,
    why: &'static str,
    reset: Option<i64>,
) -> Option<u8> {
    let left = shift_records::session_host(&w.site);
    let scope = nightshift_infra::recovery::effective_scope(&w.site, &dest.host);
    let env_name = nightshift_infra::hosts::field(&dest.host, "PROJECT_ENV")
        .and_then(|e| e.split_whitespace().next().map(str::to_owned))
        .unwrap_or_else(|| "NIGHTSHIFT_PROJECT_DIR".into());
    let out = w
        .path("worker-output")
        .unwrap_or_else(|| w.site.state().root().join("worker-output.log"));
    // The new session starts from the run's records alone: nothing of the old conversation,
    // on whatever host or connection it was held, goes with it.
    let prompt = fresh_prompt(w);
    let failed = |w: &Watch| {
        lease::report("restored", lease::restore_interactive(&w.site));
        w.log(&format!(
            "watchman: could not start the coordinator on {}",
            dest.host
        ));
    };
    // A destination on another provider connection runs with that connection's own settings.
    let connection_env = if dest.connection.is_empty() {
        Vec::new()
    } else {
        match crate::app::agents::environment_for(&dest.host, Some(&dest.connection)) {
            Ok(env) => env,
            Err(why) => {
                w.log(&format!(
                    "watchman: the connection {} on {} cannot be used: {why}",
                    dest.connection, dest.host
                ));
                failed(w);
                return None;
            }
        }
    };
    let spec = nightshift_infra::worker::Spec {
        ns: &w.program,
        host: &dest.host,
        work: &w.work_target,
        project_env: &env_name,
        output: &out,
        scope: &scope,
        prompt: &prompt,
        model: &dest.model,
        effort: &dest.effort,
        extra: &[],
        env: &connection_env,
    };
    let Ok(pid) = nightshift_infra::worker::start_background(&w.site, &spec) else {
        failed(w);
        return None;
    };
    let session = w
        .path("worker-result")
        .and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|t| {
            t.lines()
                .filter_map(|l| l.strip_prefix("session="))
                .next_back()
                .map(str::to_owned)
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "switched".into());
    let start = lease::load(&w.site).map_or_default(|l| l.start);
    let caller = nightshift_infra::ownership::Caller {
        host: dest.host.clone(),
        pid: pid.to_string(),
        start,
        ..Default::default()
    };
    if nightshift_infra::ownership::session_replace_for(&w.site, &caller, &session).is_err() {
        // The started worker is stopped: no coordinator runs without its record.
        if !process::signal(pid, process::Signal::Term) {
            eprintln!("nightshift: the coordinator worker {pid} was not stopped");
        }
        failed(w);
        return None;
    }
    coordinator::announce(&w.site, &left, dest, why, reset);
    release_to(w, &dest.host);
    Some(0)
}

/// Start the new host's watchman once this one has exited, and release this watch.
fn release_to(w: &Watch, host: &str) {
    let argv = vec![
        w.program.display().to_string(),
        "start-watchman".to_owned(),
        "--project".to_owned(),
        w.project.display().to_string(),
        "--host".to_owned(),
        host.to_owned(),
    ];
    if let Err(e) = nightshift_infra::process::detach_after(
        std::process::id(),
        &w.project,
        &argv,
        &["NIGHTSHIFT_WATCH_AGENT"],
    ) {
        w.log(&format!(
            "watchman: the {host} watchman was not started: {e}"
        ));
    }
    if let Err(e) = std::fs::remove_file(&w.pidfile) {
        eprintln!("nightshift: {} was not released: {e}", w.pidfile.display());
    }
}

/// How the retry ladder ended.
#[derive(Default)]
struct Ladder {
    attempt: usize,
    total: usize,
    revived: bool,
    aborted: bool,
    limit_held: bool,
}

/// Climb the retry ladder: one attempt per spacing and one last, held when the site no longer
/// needs a revival. `Err` ends the watch.
fn climb(w: &mut Watch, h: &mut dyn WatchHost, verdict: &str) -> Result<Ladder, u8> {
    let mut spacing: Vec<String> = w
        .retry_spacing
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    spacing.push(String::new());
    let mut l = Ladder {
        total: spacing.len(),
        ..Ladder::default()
    };
    for gap in &spacing {
        l.attempt += 1;
        if !rung(w, h, verdict, &mut l)? {
            break;
        }
        h.rebaseline(w);
        let Ok(seconds) = gap.parse::<u64>() else {
            break;
        };
        std::thread::sleep(std::time::Duration::from_secs(seconds));
    }
    Ok(l)
}

/// One attempt of the ladder. Answers whether the climb goes on: not once the session is
/// revived, the attempts are held, or a usage limit or a refused recovery ends them. `Err` ends
/// the watch.
fn rung(w: &mut Watch, h: &mut dyn WatchHost, verdict: &str, l: &mut Ladder) -> Result<bool, u8> {
    if let Some(code) = disarmed_or_blocked(w, h) {
        return Err(code);
    }
    if l.attempt > 1 {
        if let Some(why) = hold_reason(w, h) {
            w.log(&format!(
                "watchman: {why} during retries — holding the remaining attempts"
            ));
            l.aborted = true;
            return Ok(false);
        }
    }
    let label = h.rung_label(w, l.attempt, l.total);
    if verdict == "idle" {
        w.log(&format!(
            "watchman: idle-after-limit — resume attempt {} ({label})",
            l.attempt
        ));
    } else {
        w.log(&format!(
            "watchman: site quiet {}m+ with open boxes — resume attempt {} ({label})",
            w.interval_min, l.attempt
        ));
    }
    match h.spawn(w, l.attempt, l.total) {
        Spawned::Revived => {
            l.revived = true;
            coordinator::clear(&w.site);
            return Ok(false);
        }
        Spawned::Aborted => {
            w.log("watchman: session activity while the revival was prepared — holding the remaining attempts");
            l.aborted = true;
            return Ok(false);
        }
        Spawned::Failed => {}
    }
    after_failed_rung(w, h, verdict, l)
}

/// After a failed attempt: a launch the host reports as failed for good, or launches that keep
/// failing at once, move the coordinator without waiting out a limit that is not there; a turn
/// that ended at a usage limit holds the rest. Answers whether the climb goes on.
fn after_failed_rung(
    w: &mut Watch,
    h: &mut dyn WatchHost,
    verdict: &str,
    l: &mut Ladder,
) -> Result<bool, u8> {
    let output = w
        .path("worker-output")
        .unwrap_or_else(|| w.site.state().root().join("worker-output.log"));
    if let Some(coordinator::Decision::Switch { dest, why, reset }) =
        coordinator::launch_failed(&w.site, &output)
    {
        if let Some(code) = switch_coordinator(w, &dest, why, reset) {
            return Err(code);
        }
    }
    if matches!(verdict, "idle" | "limited") {
        let host = shift_records::session_host(&w.site);
        if nightshift_infra::host_adapter::for_host(&host)
            .is_some_and(|a| a.limit_turn_ended(&w.limit_record(h), false))
        {
            l.limit_held = true;
            return Ok(false);
        }
    }
    if let Some(coordinator::Decision::Switch { dest, why, reset }) =
        coordinator::refuse(&w.site, &w.limit_record(h))
    {
        if let Some(code) = switch_coordinator(w, &dest, why, reset) {
            return Err(code);
        }
    }
    Ok(!w.recovery_refused)
}

fn revive(w: &mut Watch, h: &mut dyn WatchHost, pace: &mut Pace, verdict: &str) -> Wake {
    if idle::revival_blocked(&w.site) {
        w.note("idle-stuck", "");
        "stuck".clone_into(&mut pace.standby_prev);
        pace.down_notified = false;
        return Wake::Next;
    }
    pace.standby_prev.clear();
    // A session started fresh reads the run as it stands at this moment.
    w.prompt_fresh = fresh_prompt(w);
    let sid = w.session();
    let writer = nightshift_infra::events::writer(&format!("watchman-{}", w.host));
    if !matches!(verdict, "limited" | "idle") {
        nightshift_infra::events::record(
            &w.site,
            &writer,
            nightshift_infra::events::note(
                nightshift_domain::events::Kind::Interrupted,
                "",
                "",
                &format!("the watchman found the session {verdict}"),
            ),
        );
    }
    nightshift_infra::events::record(
        &w.site,
        &writer,
        nightshift_infra::events::note(
            nightshift_domain::events::Kind::Attempt,
            "",
            "",
            &format!("revival after {verdict}"),
        ),
    );
    match verdict {
        "wedge" => w.log("watchman: probable wedge — the session sits at an errored turn with nobody there; reviving its conversation"),
        "limited" => w.log("watchman: the session's turn ended at a usage limit and nothing continued it — reviving its conversation"),
        "idle" => w.log("watchman: idle-after-limit — the conversation's turn ended at a usage limit and nothing continued it — reviving"),
        _ => {}
    }
    let l = match climb(w, h, verdict) {
        Ok(l) => l,
        Err(code) => return Wake::Exit(code),
    };
    if !l.revived && l.attempt > 0 {
        h.restore_lease(w);
    }
    if l.aborted {
        idle::note_busy(&w.site);
    }
    if l.revived {
        nightshift_infra::events::record(
            &w.site,
            &writer,
            nightshift_infra::events::note(
                nightshift_domain::events::Kind::Revived,
                "",
                "",
                "the revival took",
            ),
        );
        revived(w, h, pace, verdict, sid.is_empty(), &l);
    } else if !w.recovery_refused && !l.aborted {
        failed_revival(w, h, pace, verdict, l.attempt, l.limit_held);
    }
    Wake::Next
}

/// A revival took: forget the idle episode, record how, and leave the owner the notice.
fn revived(
    w: &Watch,
    h: &dyn WatchHost,
    pace: &mut Pace,
    verdict: &str,
    unrecorded: bool,
    l: &Ladder,
) {
    // Whether an idle episode was open decides nothing once the revival took.
    let _ = idle::after_revival(&w.site, true);
    pace.down_notified = false;
    pace.wait_min = w.interval_min;
    let code = if (w.agent_is_default && l.attempt >= l.total && l.total > 1) || unrecorded {
        "fresh-fallback"
    } else if verdict == "idle" {
        "idle-after-limit"
    } else {
        "revived"
    };
    w.note(code, "");
    let how = match verdict {
        "wedge" => "stopped at an errored turn",
        "limited" | "idle" => "stopped at a usage limit",
        _ => "died",
    };
    if let Some(line) = h.revived_notice(w, how) {
        watch::park_minute(&w.site, &line);
    }
}

fn failed_revival(
    w: &Watch,
    h: &dyn WatchHost,
    pace: &mut Pace,
    verdict: &str,
    attempt: usize,
    limit_held: bool,
) {
    if !idle::after_revival(&w.site, false) {
        if limit_held || verdict == "idle" {
            w.note("idle-after-limit", "revival failed; knocking again");
        } else {
            w.note("exhausted-retry", "");
        }
    }
    let child = nightshift_infra::worker::child_last_line(&w.site);
    let child_note = if child.is_empty() {
        String::new()
    } else {
        format!(" ({child})")
    };
    let prefix = if verdict == "idle" {
        "idle-after-limit — "
    } else {
        ""
    };
    if limit_held {
        w.log("watchman: the revival met the usage limit again — waiting for the reset, then trying again");
    } else if h.backoff_due(w) {
        pace.back_off(w.interval_min);
        pause(w, "usage limit");
        w.log(&format!("watchman: {prefix}all {attempt} attempts failed{child_note} — backing off, knocking again in {}m", pace.wait_min));
    } else {
        w.log(&format!(
            "watchman: {prefix}all {attempt} attempts failed{child_note} — knocking again in {}m",
            pace.wait_min
        ));
    }
    if !limit_held && !w.notify.is_empty() && !pace.down_notified {
        pace.down_notified = true;
        notify_down(w, h);
    }
}

/// Runs the owner's notify command once the session is down and revival failed, with how to
/// resume it when the host has a way.
fn notify_down(w: &Watch, h: &dyn WatchHost) {
    let resume = h.resume_command(w);
    let summary = if resume.is_empty() {
        "nightshift: the shift session is down and revival failed — it needs you".to_owned()
    } else {
        format!("nightshift: the shift session is down and revival failed — it needs you: {resume}")
    };
    let status = process::owner_command(&w.notify, &[&summary])
        .env("NIGHTSHIFT_SUMMARY", &summary)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    match status {
        Ok(s) if s.success() => {}
        Ok(s) => w.log(&format!(
            "watchman: notifyCommand exited {}",
            s.code().unwrap_or(-1)
        )),
        Err(e) => w.log(&format!("watchman: notifyCommand did not run: {e}")),
    }
}
