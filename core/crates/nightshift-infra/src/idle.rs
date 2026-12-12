//! A worker that is alive but doing nothing: the watchman samples its process tree's CPU and the
//! transcript, and once the idle window passes with no work it stops the tree and revives. Two
//! failed recoveries in one episode stop the retries with one notice. The record lives in the
//! run's `idle-watch` file.

use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::process::{Command, Stdio};
use std::sync::LazyLock;

use regex::Regex;

use crate::site::Site;
use crate::state_dir::is_plain_file;
use crate::{shift_log, watch};

/// Programs that are work in themselves: a tree running one is busy.
static WORK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(make|gmake|ninja|cmake|xcodebuild|gradle|mvn|mvnw|tsc|webpack|esbuild|rollup|vite|cargo|go|docker|podman|npm|pnpm|yarn|bun|bats|pytest|py\.test|jest|vitest|mocha|phpunit|rspec|ctest|playwright|chrome|chromium|firefox|safari|msedge|google-chrome|chromium-browser)$")
        .expect("a fixed pattern compiles")
});
/// CPU a tree must spend between samples to count as working, in centiseconds.
const CPU_MIN: i64 = 100;
/// The idle window when nothing sets it, in minutes.
const WINDOW_DEFAULT: i64 = 30;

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
    crate::write::replace(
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
    if file.is_symlink() || !file.exists() {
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

/// `ps` CPU time (`[d-]hh:mm:ss.ff`) in centiseconds; `None` when it does not read.
fn centiseconds(raw: &str) -> Option<i64> {
    let t = raw.trim();
    let t = t.split_once('-').map_or(t, |(_, r)| r);
    if t.is_empty()
        || !t
            .chars()
            .all(|c| c.is_ascii_digit() || c == ':' || c == '.')
    {
        return None;
    }
    let parts: Vec<&str> = t.split(':').collect();
    let (h, m, rest) = match parts.as_slice() {
        [h, m, r] => (h.parse::<i64>().ok()?, m.parse::<i64>().ok()?, *r),
        [m, r] => (0, m.parse::<i64>().ok()?, *r),
        [r] => (0, 0, *r),
        _ => return None,
    };
    let (s, frac) = rest.split_once('.').unwrap_or((rest, ""));
    let s: i64 = s.parse().ok()?;
    let frac: i64 = format!("{frac}00")[..2].parse().unwrap_or(0);
    Some(h * 360_000 + m * 6000 + s * 100 + frac)
}

/// Every process by pid: its parent, CPU and program name.
type Table = BTreeMap<u32, (u32, Option<i64>, String)>;

/// Every process: its parent, CPU and program name.
fn snapshot() -> Option<Table> {
    let out = Command::new("ps")
        .args([
            "-ax", "-o", "pid=", "-o", "ppid=", "-o", "time=", "-o", "comm=",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let mut map = BTreeMap::new();
    for line in text.lines() {
        let mut f = line.split_whitespace();
        let (Some(pid), Some(parent), Some(time)) = (f.next(), f.next(), f.next()) else {
            continue;
        };
        let comm: Vec<&str> = f.collect();
        let name = comm.join(" ").rsplit('/').next().unwrap_or("").to_owned();
        if let (Ok(pid), Ok(parent)) = (pid.parse(), parent.parse()) {
            map.insert(pid, (parent, centiseconds(time), name));
        }
    }
    (!map.is_empty()).then_some(map)
}

/// The tree under each root, roots first.
fn tree(map: &Table, roots: &[u32]) -> Vec<u32> {
    let mut seen: Vec<u32> = Vec::new();
    let mut queue: VecDeque<u32> = roots
        .iter()
        .copied()
        .filter(|r| map.contains_key(r))
        .collect();
    while let Some(p) = queue.pop_front() {
        if seen.contains(&p) {
            continue;
        }
        seen.push(p);
        queue.extend(
            map.iter()
                .filter(|(_, (pp, _, _))| *pp == p)
                .map(|(c, _)| *c),
        );
    }
    seen
}

/// The tree's CPU, whether every root and time read, and whether it runs a work program.
fn sample(pids: &[u32]) -> (i64, bool, bool) {
    let Some(map) = snapshot() else {
        return (0, false, false);
    };
    let mut known = pids.iter().all(|p| map.contains_key(p));
    let (mut cpu, mut busy) = (0, false);
    let members = tree(&map, pids);
    if members.is_empty() {
        return (0, false, false);
    }
    for p in members {
        let (_, time, name) = &map[&p];
        match time {
            Some(t) => cpu += t,
            None => known = false,
        }
        busy |= WORK.is_match(name);
    }
    (cpu, known, busy)
}

fn window(site: &Site) -> i64 {
    crate::shift_end::rule(site, "idleWindowMinutes", "NIGHTSHIFT_IDLE_WINDOW")
        .parse::<i64>()
        .ok()
        .filter(|w| *w > 0)
        .unwrap_or(WINDOW_DEFAULT)
}

fn transcript_bytes(transcript: &str) -> u64 {
    fs::metadata(transcript).map_or(0, |m| m.len())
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
    let now = crate::clock::epoch_now();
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
            if r.since.is_empty() {
                r.since = now.to_string();
            }
            if r.cpu.is_empty() {
                r.cpu = "0".into();
            }
            if r.bytes.is_empty() {
                r.bytes = bytes;
            }
            r.evidence = "pulse stale, transcript unchanged, no recorded process".into();
            if save(site, &r).is_err() {
                return Idle::Unavailable;
            }
            if v == Verdict::Pending {
                return Idle::Quiet;
            }
            let mins = ((now - r.since.parse::<i64>().unwrap_or(now)) / 60).max(1);
            log(
                site,
                &format!(
                    "watchman: worker quiet for {mins} min — {} — reviving",
                    r.evidence
                ),
            );
            r.episode = true;
            if let Err(e) = save(site, &r) {
                eprintln!("nightshift: the idle record was not saved: {e}");
            }
            Idle::Revive
        }
        Verdict::Unavailable => Idle::Unavailable,
    }
}

fn log(site: &Site, line: &str) {
    if let Err(e) = shift_log::append(site, line) {
        eprintln!("nightshift: the shift log was not written ({line}): {e}");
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
    let now = crate::clock::epoch_now();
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
            if r.since.is_empty() {
                r.since = now.to_string();
            }
            if r.cpu.is_empty() {
                r.cpu = cpu.to_string();
            }
            if r.bytes.is_empty() {
                r.bytes = bytes;
            }
            r.pids = pids
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(" ");
            r.evidence = format!(
                "pulse stale, transcript unchanged, cpu {}, no busy child",
                cpu_label(delta)
            );
            if save(site, &r).is_err() {
                return Idle::Unavailable;
            }
            if v == Verdict::Pending {
                return Idle::Quiet;
            }
            if purpose == Purpose::ClockOut {
                return if stop_tree(pids) {
                    Idle::Revive
                } else {
                    Idle::Unstoppable
                };
            }
            let mins = ((now - r.since.parse::<i64>().unwrap_or(now)) / 60).max(1);
            log(site, &format!("watchman: worker alive but idle for {mins} min — {} — stopping it and reviving", r.evidence));
            if stop_tree(pids) {
                r.episode = true;
                if let Err(e) = save(site, &r) {
                    eprintln!("nightshift: the idle record was not saved: {e}");
                }
                return Idle::Revive;
            }
            log(
                site,
                "watchman: idle worker could not be stopped — not reviving beside it",
            );
            Idle::Unstoppable
        }
    }
}

/// Whether `pid` is this process or one of its ancestors, which the watchman never stops.
fn protected(pid: u32) -> bool {
    if pid <= 1 {
        return true;
    }
    let mut p = std::process::id();
    for _ in 0..16 {
        if p == pid {
            return true;
        }
        if p <= 1 {
            return false;
        }
        match crate::process::ps_text(&p.to_string(), &["-o", "ppid="])
            .and_then(|t| t.trim().parse().ok())
        {
            Some(pp) => p = pp,
            None => return false,
        }
    }
    false
}

fn signal(sig: &str, pid: u32) {
    // A process already gone is the outcome wanted; any other failure shows in the check after.
    let _ = Command::new("kill")
        .args([sig, &pid.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Stop every process in the trees under `pids`, deepest first: TERM, a grace, then KILL. `false`
/// when a protected process is among them or one survives.
fn stop_tree(pids: &[u32]) -> bool {
    let Some(map) = snapshot() else { return false };
    let targets = tree(&map, pids);
    if targets.is_empty() || targets.iter().any(|p| protected(*p)) {
        return false;
    }
    let grace: u64 = std::env::var("NIGHTSHIFT_IDLE_GRACE")
        .ok()
        .and_then(|g| g.parse().ok())
        .unwrap_or(5);
    for p in targets.iter().rev() {
        signal("-TERM", *p);
    }
    std::thread::sleep(std::time::Duration::from_secs(grace));
    let alive = |p: &u32| crate::process::pid_alive(&p.to_string()) == crate::process::Alive::Yes;
    if targets.iter().any(alive) {
        for p in targets.iter().rev() {
            signal("-KILL", *p);
        }
    }
    for _ in 0..10 {
        if !targets.iter().any(alive) {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    false
}

/// Whether a `comm` process works in `project` outside the trees under `roots`: another session
/// of the host in the same project.
#[must_use]
pub fn host_outside_tree(comm: &str, project: &str, roots: &[u32]) -> bool {
    let Some(pids) = crate::process::named(comm) else {
        return false;
    };
    let members = snapshot().map(|map| tree(&map, roots)).unwrap_or_default();
    pids.iter().any(|p| {
        crate::process::cwd(p).as_deref() == Some(project)
            && p.parse::<u32>().is_ok_and(|n| !members.contains(&n))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ps_times_read_in_centiseconds() {
        assert_eq!(
            centiseconds("1-02:03:04.56"),
            Some(2 * 360_000 + 3 * 6000 + 4 * 100 + 56)
        );
        assert_eq!(centiseconds("0:01.5"), Some(150));
        assert_eq!(centiseconds("bad"), None);
    }
}
