//! A worker that is alive but doing nothing: the watchman samples its process tree's CPU and the
//! transcript, and once the idle window passes with no work it stops the tree and revives. Two
//! failed recoveries in one episode stop the retries with one notice. The record lives in the
//! run's `idle-watch` file.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::shift::shift_log;
use crate::shift::watch;
use crate::system::agent_records;
use crate::system::process;

/// Programs that are work in themselves: a tree running one is busy.
static WORK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(make|gmake|ninja|cmake|xcodebuild|gradle|mvn|mvnw|tsc|webpack|esbuild|rollup|vite|cargo|go|docker|podman|npm|pnpm|yarn|bun|bats|pytest|py\.test|jest|vitest|mocha|phpunit|rspec|ctest|playwright|chrome|chromium|firefox|safari|msedge|google-chrome|chromium-browser)$")
        .expect("a fixed pattern compiles")
});
/// CPU a tree must spend between samples to count as working, in centiseconds.
const CPU_MIN: i64 = 100;
/// The idle window when nothing sets it, in minutes.
pub(crate) const WINDOW_DEFAULT: i64 = 30;

/// The run's idle record.
#[derive(Debug, Default, Clone)]
pub struct Record {
    since: String,
    cpu: String,
    bytes: String,
    pids: String,
    fails: u32,
    episode: bool,
    stuck: bool,
    noticed: bool,
    evidence: String,
}

/// What the idle check concluded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Idle {
    /// Working, or not idle long enough yet.
    Quiet,
    /// Idle past the window, and stopped where it had a process: revive.
    Revive,
    /// Idle, but its process could not be stopped: do not revive beside it.
    Unstoppable,
    /// The evidence could not be read.
    Unavailable,
    /// Two recoveries failed: no more retries.
    Stuck,
}

fn load(site: &Site) -> Record {
    let mut r = Record::default();
    let Some(text) = site
        .path("idle-watch")
        .filter(|f| is_plain_file(f))
        .and_then(|f| fs::read_to_string(f).ok())
    else {
        return r;
    };
    for line in text.lines() {
        let (k, v) = line.split_once('=').unwrap_or((line, ""));
        match k {
            "since" => v.clone_into(&mut r.since),
            "cpu" => v.clone_into(&mut r.cpu),
            "bytes" => v.clone_into(&mut r.bytes),
            "pids" => v.clone_into(&mut r.pids),
            "fails" => r.fails = v.parse().unwrap_or(0),
            "episode" => r.episode = v == "1",
            "stuck" => r.stuck = v == "1",
            "noticed" => r.noticed = v == "1",
            "evidence" => v.clone_into(&mut r.evidence),
            _ => {}
        }
    }
    r
}

fn save(site: &Site, r: &Record) -> std::io::Result<()> {
    let file = site
        .path("idle-watch")
        .ok_or_else(|| std::io::Error::other("this layout keeps no idle record"))?;
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let b = |x: bool| if x { "1" } else { "0" };
    crate::system::write::replace(
        &file,
        &format!(
            "since={}\ncpu={}\nbytes={}\npids={}\nfails={}\nepisode={}\nstuck={}\nnoticed={}\nevidence={}\n",
            r.since, r.cpu, r.bytes, r.pids, r.fails, b(r.episode), b(r.stuck), b(r.noticed), r.evidence
        ),
    )
}

/// The worker answered: forget the idle episode.
pub fn note_busy(site: &Site) {
    let Some(file) = site.path("idle-watch") else {
        return;
    };
    if file.is_link() || !file.is_there() {
        return;
    }
    if let Err(e) = fs::remove_file(&file) {
        eprintln!("nightshift: {} was not removed: {e}", file.display());
    }
}

/// Whether retries have stopped after two failed recoveries.
#[must_use]
pub fn revival_blocked(site: &Site) -> bool {
    load(site).stuck
}

/// After a revival in an idle episode: forget it once revived; count a failure, and after the
/// second stop retrying with one notice. `true` when retries have stopped.
#[must_use]
pub fn after_revival(site: &Site, revived: bool) -> bool {
    let mut r = load(site);
    if revived {
        note_busy(site);
        return false;
    }
    if !r.episode {
        return false;
    }
    if r.stuck {
        return true;
    }
    r.fails += 1;
    if r.fails >= 2 {
        r.stuck = true;
        r.noticed = true;
        if save(site, &r).is_err() {
            return false;
        }
        watch::note(site, "idle-stuck", "two recoveries failed");
        if let Err(e) = shift_log::append(
            site,
            "watchman: idle recovery failed twice — one notice, no further retries",
        ) {
            eprintln!("nightshift: the shift log was not written: {e}");
        }
        watch::park(site, "an idle worker was stopped and revival failed twice. The watchman will not try again until that worker is busy again or the shift is started again.");
        return true;
    }
    if let Err(e) = save(site, &r) {
        eprintln!("nightshift: the idle record was not saved: {e}");
    }
    false
}

/// The tree's CPU, whether every root and time read, and whether it runs a work program.
fn sample(pids: &[u32]) -> (i64, bool, bool) {
    let Some(table) = process::table() else {
        return (0, false, false);
    };
    let mut known = pids.iter().all(|p| table.iter().any(|row| row.pid == *p));
    let (mut cpu, mut busy) = (0, false);
    let members = process::tree(&table, pids);
    if members.is_empty() {
        return (0, false, false);
    }
    for row in members {
        match row.cpu {
            Some(t) => cpu += t,
            None => known = false,
        }
        busy |= WORK.is_match(&row.name);
    }
    (cpu, known, busy)
}

/// The idle window the site's rules set, in minutes.
#[must_use]
pub fn window(site: &Site) -> i64 {
    crate::shift::shift_end::rule(site, "idleWindowMinutes", "NIGHTSHIFT_IDLE_WINDOW")
        .parse::<i64>()
        .ok()
        .filter(|w| *w > 0)
        .unwrap_or(WINDOW_DEFAULT)
}

fn transcript_bytes(transcript: &str) -> u64 {
    agent_records::written(Path::new(transcript))
}

/// The verdict over one sample: busy, still pending inside the window, due, or unreadable.
#[derive(PartialEq, Eq)]
enum Verdict {
    Busy,
    Pending,
    Due,
    Unavailable,
}

/// What one sample saw.
struct Seen {
    /// The pulse is fresh or the transcript changed since the episode began.
    moved: bool,
    known: bool,
    delta: i64,
    busy: bool,
}

fn verdict(seen: &Seen, since: Option<i64>, now: i64, window: i64) -> Verdict {
    if seen.moved {
        return Verdict::Busy;
    }
    if !seen.known {
        return Verdict::Unavailable;
    }
    if seen.busy {
        return Verdict::Busy;
    }
    let delta = seen.delta;
    let Some(since) = since else {
        return Verdict::Pending;
    };
    if !(0..CPU_MIN).contains(&delta) {
        return Verdict::Busy;
    }
    if now - since >= window * 60 {
        Verdict::Due
    } else {
        Verdict::Pending
    }
}

/// The idle check for a worker with no process to sample: the pulse and the transcript alone.
#[must_use]
pub fn mark_quiet(site: &Site, transcript: &str, fresh: bool) -> Idle {
    let mut r = load(site);
    if r.stuck {
        return Idle::Stuck;
    }
    let bytes = transcript_bytes(transcript).to_string();
    let changed = !r.since.is_empty() && r.bytes != bytes;
    let now = crate::system::clock::epoch_now();
    let seen = Seen {
        moved: fresh || changed,
        known: true,
        delta: 0,
        busy: false,
    };
    let v = verdict(&seen, r.since.parse().ok(), now, window(site));
    match v {
        Verdict::Busy => {
            note_busy(site);
            Idle::Quiet
        }
        Verdict::Pending | Verdict::Due => {
            begin_quiet(&mut r, now, "0".into(), bytes);
            r.evidence = "pulse stale, transcript unchanged, no recorded process".into();
            if save(site, &r).is_err() {
                return Idle::Unavailable;
            }
            if v == Verdict::Pending {
                return Idle::Quiet;
            }
            shift_log::note(
                site,
                &format!(
                    "watchman: worker quiet for {} min — {} — reviving",
                    quiet_minutes(&r, now),
                    r.evidence
                ),
            );
            start_episode(site, &mut r);
            Idle::Revive
        }
        Verdict::Unavailable => Idle::Unavailable,
    }
}

/// The start, CPU reading and transcript size of a quiet spell, each kept from when it began.
fn begin_quiet(r: &mut Record, now: i64, cpu: String, bytes: String) {
    if r.since.is_empty() {
        r.since = now.to_string();
    }
    if r.cpu.is_empty() {
        r.cpu = cpu;
    }
    if r.bytes.is_empty() {
        r.bytes = bytes;
    }
}

/// Keep the idle check current while the worker waits for agents at work, without judging it: its
/// quiet time is no idleness then. Once the wait is over the worker has `grace` seconds to go on by
/// itself before a check can find the window passed.
pub fn rest(site: &Site, transcript: &str, pids: &[u32], grace: i64) {
    let mut r = load(site);
    if r.stuck || r.episode {
        return;
    }
    let bytes = transcript_bytes(transcript).to_string();
    if r.bytes != bytes {
        r = Record::default();
    }
    let now = crate::system::clock::epoch_now();
    let since = r.since.parse().unwrap_or(now);
    r.since = since
        .max(now - window(site) * 60 + grace)
        .min(now)
        .to_string();
    let (cpu, known, _) = sample(pids);
    r.cpu = if known || pids.is_empty() {
        cpu.to_string()
    } else {
        String::new()
    };
    r.bytes = bytes;
    if let Err(e) = save(site, &r) {
        eprintln!("nightshift: the idle record was not saved: {e}");
    }
}

/// How much longer than asked a nap may take on a busy computer, in seconds.
const NAP_OVERRUN: u64 = 120;

/// Whether a nap of `nap` seconds that took from `from` to `to` is one the computer slept through:
/// its timers stand still meanwhile, and its clock goes on.
#[must_use]
pub fn computer_slept(nap: u64, from: i64, to: i64) -> bool {
    u64::try_from(to - from).is_ok_and(|took| took > nap + NAP_OVERRUN)
}

/// Leave the time the computer slept, `from` to `to`, out of a quiet spell: the worker could not work
/// in it, so it has the rest of its window from the moment the computer woke.
///
/// # Errors
/// The idle record cannot be written.
pub fn leave_out_sleep(site: &Site, from: i64, to: i64) -> std::io::Result<()> {
    let mut r = load(site);
    let Ok(since) = r.since.parse::<i64>() else {
        return Ok(());
    };
    if r.stuck || r.episode {
        return Ok(());
    }
    r.since = (since + (to - from).max(0)).min(to).to_string();
    save(site, &r)
}

/// How long the worker has been quiet, in whole minutes, at least one.
fn quiet_minutes(r: &Record, now: i64) -> i64 {
    ((now - r.since.parse::<i64>().unwrap_or(now)) / 60).max(1)
}

/// The idle record marked as a revival episode and saved; a failed save is told.
fn start_episode(site: &Site, r: &mut Record) {
    r.episode = true;
    if let Err(e) = save(site, r) {
        eprintln!("nightshift: the idle record was not saved: {e}");
    }
}

fn cpu_label(c: i64) -> String {
    let sign = if c < 0 { "-" } else { "+" };
    let c = c.abs();
    format!("{sign}{}.{:02}s", c / 100, c % 100)
}

/// The idle check for a worker whose processes `pids` are alive: their tree's CPU, a work
/// program, the pulse and the transcript. Past the window the tree is stopped before a revival.
#[must_use]
pub fn take(site: &Site, transcript: &str, fresh: bool, pids: &[u32]) -> Idle {
    examine(site, transcript, fresh, pids, Purpose::Revive)
}

/// The idle check before a clock-out: the same evidence as [`take`], and past the window the tree
/// is stopped so the shift can be ended, without starting a revival episode.
#[must_use]
pub fn take_for_clock_out(site: &Site, transcript: &str, pids: &[u32]) -> Idle {
    examine(site, transcript, false, pids, Purpose::ClockOut)
}

/// What an idle check past the window leads to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Purpose {
    Revive,
    ClockOut,
}

fn examine(site: &Site, transcript: &str, fresh: bool, pids: &[u32], purpose: Purpose) -> Idle {
    let mut r = load(site);
    if r.stuck {
        return Idle::Stuck;
    }
    let bytes = transcript_bytes(transcript).to_string();
    let changed = !r.since.is_empty() && r.bytes != bytes;
    let (cpu, known, busy) = sample(pids);
    let delta = if !r.cpu.is_empty() && known {
        cpu - r.cpu.parse::<i64>().unwrap_or(cpu)
    } else {
        0
    };
    let now = crate::system::clock::epoch_now();
    let seen = Seen {
        moved: fresh || changed,
        known,
        delta,
        busy,
    };
    let v = verdict(&seen, r.since.parse().ok(), now, window(site));
    match v {
        Verdict::Busy => {
            note_busy(site);
            Idle::Quiet
        }
        Verdict::Unavailable => Idle::Unavailable,
        Verdict::Pending | Verdict::Due => {
            begin_quiet(&mut r, now, cpu.to_string(), bytes);
            r.pids = pids
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(" ");
            r.evidence = quiet_evidence(delta);
            if save(site, &r).is_err() {
                return Idle::Unavailable;
            }
            if v == Verdict::Pending {
                return Idle::Quiet;
            }
            stop_idle(site, &mut r, pids, purpose, now)
        }
    }
}

/// What shows that a worker is idle, `cpu` being what its processes spent since it fell quiet.
fn quiet_evidence(cpu: i64) -> String {
    format!(
        "pulse stale, transcript unchanged, cpu {}, no busy child",
        cpu_label(cpu)
    )
}

fn tell_stopped(site: &Site, minutes: i64, evidence: &str) {
    shift_log::note(
        site,
        &format!(
            "watchman: worker alive but idle for {minutes} min — {evidence} — stopped it, reviving"
        ),
    );
}

/// The quiet spell of a session the watchman brought back itself. The watchman waits for that one
/// to end, so it makes no wakes that would find it idle.
#[derive(Default)]
pub struct Spell(Option<Quiet>);

/// How the session stood when it fell quiet.
#[derive(Clone, Copy)]
struct Quiet {
    since: i64,
    cpu: i64,
    bytes: u64,
}

impl Spell {
    /// Look at the session `pid`, which prints to `output` and whose pulse is `fresh` or not: once
    /// it was idle for the whole window, by the evidence of [`take`], its processes are stopped.
    pub fn look(&mut self, site: &Site, output: &str, fresh: bool, pid: u32) {
        let now = crate::system::clock::epoch_now();
        let bytes = transcript_bytes(output);
        let (cpu, known, busy) = sample(&[pid]);
        let begun = *self.0.get_or_insert(Quiet {
            since: now,
            cpu,
            bytes,
        });
        let seen = Seen {
            moved: fresh || bytes != begun.bytes,
            known,
            delta: cpu - begun.cpu,
            busy,
        };
        match verdict(&seen, Some(begun.since), now, window(site)) {
            Verdict::Pending => {}
            Verdict::Busy | Verdict::Unavailable => self.0 = None,
            Verdict::Due => {
                if stop_tree(&[pid]) {
                    let minutes = (now - begun.since) / 60;
                    tell_stopped(site, minutes, &quiet_evidence(seen.delta));
                }
            }
        }
    }
}

/// An idle worker that is due stopped: a clock-out only stops it, a revival logs it and marks the
/// episode. [`Idle::Unstoppable`] when it would not stop.
fn stop_idle(site: &Site, r: &mut Record, pids: &[u32], purpose: Purpose, now: i64) -> Idle {
    if purpose == Purpose::ClockOut {
        return if stop_tree(pids) {
            Idle::Revive
        } else {
            Idle::Unstoppable
        };
    }
    if stop_tree(pids) {
        tell_stopped(site, quiet_minutes(r, now), &r.evidence);
        start_episode(site, r);
        return Idle::Revive;
    }
    shift_log::note_once(
        site,
        "watchman: idle worker could not be stopped — not reviving beside it",
    );
    Idle::Unstoppable
}

/// Whether `pid` is this process or one of its ancestors, which the watchman never stops.
fn protected(pid: u32) -> bool {
    if pid <= 1 {
        return true;
    }
    let mut p = crate::system::env::process_id();
    for _ in 0..16 {
        if p == pid {
            return true;
        }
        if p <= 1 {
            return false;
        }
        match process::parent(&p.to_string()).and_then(|t| t.parse().ok()) {
            Some(pp) => p = pp,
            None => return false,
        }
    }
    false
}

/// Signal `pid`. Whether it was delivered is not the question: a process already gone is the
/// outcome wanted, and any other failure shows in the liveness check after.
fn signal(how: process::Signal, pid: u32) {
    let _delivered = process::signal(pid, how);
}

/// Stop every process in the trees under `pids`, deepest first: TERM, a grace, then KILL. `false`
/// when a protected process is among them or one survives.
fn stop_tree(pids: &[u32]) -> bool {
    let Some(table) = process::table() else {
        return false;
    };
    let targets: Vec<u32> = process::tree(&table, pids)
        .iter()
        .map(|row| row.pid)
        .collect();
    if targets.is_empty() || targets.iter().any(|p| protected(*p)) {
        return false;
    }
    let grace: u64 = crate::system::env::var("NIGHTSHIFT_IDLE_GRACE")
        .ok()
        .and_then(|g| g.parse().ok())
        .unwrap_or(5);
    for p in targets.iter().rev() {
        signal(process::Signal::Term, *p);
    }
    crate::system::clock::sleep(std::time::Duration::from_secs(grace));
    let alive = |p: &u32| process::pid_alive(&p.to_string()) == process::Alive::Yes;
    if targets.iter().any(alive) {
        for p in targets.iter().rev() {
            signal(process::Signal::Kill, *p);
        }
    }
    for _ in 0..10 {
        if !targets.iter().any(alive) {
            return true;
        }
        crate::system::clock::sleep(std::time::Duration::from_millis(100));
    }
    false
}

/// Whether one of `sessions` runs outside the trees under `roots`: another session of the host.
#[must_use]
pub fn any_outside_tree(sessions: &[u32], roots: &[u32]) -> bool {
    let table = process::table().unwrap_or_default();
    let members = process::tree(&table, roots);
    sessions
        .iter()
        .any(|pid| !members.iter().any(|row| row.pid == *pid))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use crate::system::process::Run as _;

    /// A project with one shift, and its folder.
    fn project(name: &str) -> (std::path::PathBuf, Site) {
        let root = std::env::temp_dir().join(format!("ns-idle-{name}-{}", std::process::id()));
        let state = root.join(nightshift_domain::layout::STATE_FOLDER);
        fs::create_dir_all(state.join("shifts/night/runtime")).expect("the shift's folder is made");
        fs::write(state.join("state-version"), "5\n").expect("the layout is written");
        let site = Site::open(&root, Some("night".to_owned())).expect("the site opens");
        (root, site)
    }

    #[cfg(unix)]
    #[test]
    fn a_session_the_watchman_brought_back_that_hangs_is_stopped_after_the_window_only() {
        let (root, site) = project("hangs");
        let session = process::Command::new("sleep")
            .arg("60")
            .spawn()
            .expect("the session starts");
        let pid = session.id();
        let ended = process::awaited(session);
        let mut spell = Spell::default();
        spell.look(&site, "no output", false, pid);
        let alive = |pid: u32| process::pid_alive(&pid.to_string());
        assert_eq!(alive(pid), process::Alive::Yes, "it has only fallen quiet");

        let quiet = spell.0.as_mut().expect("a quiet spell began");
        quiet.since -= WINDOW_DEFAULT * 60;
        spell.look(&site, "no output", false, pid);
        let waited = ended.recv_timeout(std::time::Duration::from_secs(20));
        assert!(waited.is_ok(), "it was stopped");
        fs::remove_dir_all(&root).expect("the fixture is removed");
    }

    #[test]
    fn only_a_nap_that_took_far_longer_than_asked_is_the_computer_asleep() {
        let nine_hours = 9 * 3_600;
        assert!(computer_slept(15, 1_000, 1_000 + nine_hours));
        assert!(!computer_slept(15, 1_000, 1_040), "a busy computer");
        assert!(!computer_slept(15, 1_000, 900), "its clock was set back");
    }

    #[test]
    fn a_night_the_computer_slept_through_is_no_idleness() {
        let (root, site) = project("sleep");
        let woke = crate::system::clock::epoch_now();
        let fell_asleep = woke - 9 * 3_600;
        let quiet = Record {
            since: (fell_asleep - 60).to_string(),
            cpu: "0".to_owned(),
            bytes: "0".to_owned(),
            ..Record::default()
        };
        save(&site, &quiet).expect("the idle record is saved");

        leave_out_sleep(&site, fell_asleep, woke).expect("the idle record is moved");

        let found = mark_quiet(&site, "no transcript", false);
        assert_eq!(found, Idle::Quiet, "one quiet minute, not nine hours");
        fs::remove_dir_all(&root).expect("the fixture is removed");
    }
}
