//! A shift's agents: which agents belong to it, and which are working now.

use crate::system::fs::OnDisk as _;
use std::fmt::Write as _;

use nightshift_domain::agent_identity::Seat;
use nightshift_domain::agent_line::AgentLine;
use nightshift_domain::layout::shifts;
use nightshift_domain::leaving::{Left, Why};
use nightshift_domain::plan_records;

use crate::host::hosts;
use crate::project::site::Site;
use crate::shift::lease;
use crate::system::process::Alive;

/// The agents whose record names `parent`.
#[must_use]
pub fn of(site: &Site, parent: &str) -> Vec<String> {
    shifts(site.state())
        .into_iter()
        .filter(|r| site.layout().agent_field(r, "parent").as_deref() == Some(parent))
        .collect()
}

/// Whether the shift `site` selects is an agent's: a Builder's, a Reviewer's or a Judge's.
#[must_use]
pub fn is_agent(site: &Site) -> bool {
    site.selected_shift()
        .is_some_and(|run| site.layout().agent_field(&run, "parent").is_some())
}

/// The last `field=` value of an agent's worker-result record.
#[must_use]
pub fn worker_result(site: &Site, agent: &str, field: &str) -> Option<String> {
    let file = site.for_shift(agent).path("worker-result")?;
    let text = crate::system::fs::read_to_string(file).ok()?;
    let prefix = format!("{field}=");
    text.lines()
        .filter_map(|l| l.strip_prefix(&prefix))
        .next_back()
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
}

/// Add `field=value` to an agent's worker-result record. The record keeps its date, which shows when
/// the agent last wrote.
///
/// # Errors
/// The agent has no worker result, or it could not be written.
pub fn add_to_result(site: &Site, agent: &str, field: &str, value: &str) -> std::io::Result<()> {
    use std::io::Write as _;
    let file = site
        .for_shift(agent)
        .path("worker-result")
        .ok_or_else(|| std::io::Error::other("this layout keeps no worker result"))?;
    let mut out = crate::system::fs::OpenOptions::new()
        .append(true)
        .open(&file)?;
    let written = out.metadata()?.modified()?;
    out.write_all(format!("{field}={value}\n").as_bytes())?;
    out.set_modified(written)
}

/// The agent id of the coordinator's subagent that works `agent`, as its record names it; `None`
/// for an agent with a worker of its own.
#[must_use]
pub fn subagent(site: &Site, agent: &str) -> Option<String> {
    worker_result(site, agent, "subagent")
}

/// The transcript of the subagent `agent_id`: `agent-<id>.jsonl` among the subagent transcripts
/// beside the coordinator's session transcript that `site` records; `None` until it is there.
fn transcript_of_subagent(site: &Site, agent_id: &str) -> Option<std::path::PathBuf> {
    let name = format!("agent-{agent_id}.jsonl");
    let session = crate::shift::shift_records::session_line(site, 2);
    crate::host::usage::subagents(std::path::Path::new(&session))
        .into_iter()
        .find(|p| p.file_name().is_some_and(|n| n.to_string_lossy() == name))
}

/// The transcript of the subagent that works `agent`.
#[must_use]
pub fn subagent_transcript(site: &Site, agent: &str) -> Option<std::path::PathBuf> {
    let id = subagent(site, agent)?;
    let own = crate::shift::shift_records::session_line(&site.for_shift(agent), 2);
    Some(std::path::PathBuf::from(own))
        .filter(|p| p.holds_file())
        .or_else(|| transcript_of_subagent(site, &id))
}

/// Whether the subagent that works `agent` went with its session: the shift's conversation is
/// another one now.
fn orphaned(site: &Site, agent: &str) -> bool {
    let parent = site
        .layout()
        .agent_field(agent, "parent")
        .unwrap_or_default();
    let now = crate::shift::shift_records::session_line(&site.for_shift(&parent), 1);
    subagent(site, agent).is_some()
        && !now.is_empty()
        && worker_result(site, agent, "session").is_some_and(|its| its != now)
}

/// Whether an agent is working: it has not ended and the worker its lease names is alive,
/// or, for a custom worker with no lease, its recorded process is.
#[must_use]
pub fn running(site: &Site, agent: &str) -> bool {
    let run = site.for_shift(agent);
    if run.path("ended").is_some_and(|e| e.holds_file()) {
        return false;
    }
    // A subagent works until its transcript ends in its final reply; one not written yet is
    // starting.
    if subagent(site, agent).is_some() {
        return !orphaned(site, agent)
            && subagent_transcript(site, agent)
                .is_none_or(|t| !crate::host::limits::claude_subagent_finished(&t));
    }
    if let Some(lease) = lease::load(&run) {
        if site.processes().recorded(&lease.pid, &lease.start) == Alive::Yes {
            return true;
        }
    }
    let pid = worker_result(site, agent, "pid").unwrap_or_default();
    let host = worker_result(site, agent, "host").unwrap_or_default();
    !pid.is_empty() && !hosts::known(&host) && site.processes().alive(&pid) == Alive::Yes
}

/// The record's lines that name the process starting an agent, so others see it coming before its
/// own worker runs.
#[must_use]
pub fn starter_lines() -> String {
    let pid = crate::system::env::process_id().to_string();
    format!(
        "starter={pid}\nstarterStart={}\n",
        crate::system::process::start_time(&pid)
    )
}

/// Whether an agent is at work, or a start of it is under way.
#[must_use]
pub fn busy(site: &Site, agent: &str) -> bool {
    // In this order: a start that completes between the two questions is at work by the second.
    starting(site, agent) || running(site, agent)
}

/// Whether another process is starting the agent now: its record is written before its worker runs.
fn starting(site: &Site, agent: &str) -> bool {
    if site
        .for_shift(agent)
        .path("ended")
        .is_some_and(|e| e.holds_file())
    {
        return false;
    }
    let field = |key| site.layout().agent_field(agent, key).unwrap_or_default();
    let (pid, start) = (field("starter"), field("starterStart"));
    !pid.is_empty()
        && pid != crate::system::env::process_id().to_string()
        && site.processes().recorded(&pid, &start) == Alive::Yes
}

/// Whether an agent is known to have ended: its run or its worker says so, or no process of it is
/// left. A process the system could not answer for counts as still there.
#[must_use]
pub fn surely_ended(site: &Site, agent: &str) -> bool {
    if running(site, agent) {
        return false;
    }
    let run = site.for_shift(agent);
    if run.path("ended").is_some_and(|e| e.holds_file())
        || worker_result(site, agent, "exit").is_some()
        || subagent(site, agent).is_some()
    {
        return true;
    }
    let lease = lease::load(&run).map_or_default(|l| l.pid);
    let worker = worker_result(site, agent, "pid").unwrap_or_default();
    ![lease, worker]
        .iter()
        .any(|pid| site.processes().alive(pid) == Alive::Unknown)
}

/// Whether an agent's worker ran and is gone without the agent having ended: it crashed, was killed
/// or failed. An agent whose worker was not started yet is not such a one.
#[must_use]
pub fn abandoned(site: &Site, agent: &str) -> bool {
    let run = site.for_shift(agent);
    let started = orphaned(site, agent)
        || worker_result(site, agent, "exit").is_some()
        || lease::load(&run).is_some_and(|lease| !lease.pid.is_empty());
    run.is_live() && started && !running(site, agent)
}

/// Why nobody is at work as `agent` although its records have it working: what the shift log says it
/// left for, else that it crashed. `None` while it works or is being started, and for one whose
/// worker was never started.
#[must_use]
pub fn gone_why(site: &Site, agent: &str) -> Option<Why> {
    let run = site.for_shift(agent);
    let started = run.path("worker-result").is_some_and(|r| r.holds_file());
    if !run.is_live() || !started || busy(site, agent) {
        return None;
    }
    let log = crate::shift::shift_log::text(&run);
    let left = last_said(&log, agent).and_then(|line| Left::of_line(&line));
    Some(left.map_or(Why::Crashed, |l| l.why))
}

/// Whether the Coordinator of the live shift `site` selects is gone. A worker on record answers by its
/// process, or by its recorded end when nothing was written since. A conversation has no process on
/// record: it is there while `ns status` calls its pulse fresh, while it wrote something or the shift
/// was armed within the idle window, or while a subagent of it works.
#[must_use]
pub fn coordinator_gone(site: &Site) -> bool {
    let Some(shift) = site.selected_shift() else {
        return false;
    };
    if let Some(lease) = lease::load(site).filter(|l| !l.pid.is_empty()) {
        return site.processes().recorded(&lease.pid, &lease.start) == Alive::No;
    }
    let changed =
        |file: std::path::PathBuf| crate::system::fs::metadata(file).ok()?.modified().ok();
    let session = crate::shift::shift_records::session_line(site, 2);
    let wrote = ["pulse", "armed"]
        .into_iter()
        .filter_map(|key| site.path(key))
        .chain((!session.is_empty()).then(|| session.into()))
        .filter_map(changed)
        .max();
    if worker_result(site, &shift, "exit").is_some() {
        return site.path("worker-result").and_then(changed) >= wrote;
    }
    crate::shift::status::liveness(site) != "fresh"
        && wrote.is_none_or(|at| past_window(site, at))
        && !of(site, &shift)
            .iter()
            .any(|a| subagent(site, a).is_some() && at_work(site, a))
        && crate::shift::fence::subagents_inside(site) == 0
}

/// What the shift log's `log` says of an agent, line by line.
fn said_of<'a>(log: &'a str, agent: &'a str) -> impl DoubleEndedIterator<Item = AgentLine> + 'a {
    log.lines()
        .filter_map(|l| l.split_once(" · "))
        .filter_map(|(_, message)| AgentLine::parse(message))
        .filter(move |line| line.is_about(agent))
}

/// The last thing a shift log says of an agent.
pub(crate) fn last_said(log: &str, agent: &str) -> Option<AgentLine> {
    said_of(log, agent).next_back()
}

/// The options that name a seat to `ns start-agent`.
fn flags(seat: &Seat) -> String {
    let mut out = format!("--host {}", seat.place());
    for (flag, value) in [("--model", &seat.model), ("--effort", &seat.effort)] {
        if let Some(value) = value {
            write!(out, " {flag} {value}").expect("a String takes any text");
        }
    }
    out
}

/// The host and the connection an agent was started on, with the model and the effort it was asked
/// to use.
#[must_use]
pub fn seat(site: &Site, agent: &str) -> Seat {
    let field = |key| site.layout().agent_field(agent, key);
    let host = worker_result(site, agent, "host")
        .or_else(|| field("host"))
        .unwrap_or_default();
    Seat {
        connection: field(crate::crew::cast::CONNECTION_FIELD),
        host,
        model: field("model"),
        effort: field("effort"),
    }
}

/// Whether `entry` of a fallback order is the seat `was`: what it leaves open is any.
fn names(entry: &Seat, was: &Seat) -> bool {
    let same = |said: Option<&str>, used: Option<&str>| said.is_none() || said == used;
    entry.host == was.host
        && same(entry.connection.as_deref(), was.connection.as_deref())
        && same(entry.model.as_deref(), was.model.as_deref())
        && same(entry.effort.as_deref(), was.effort.as_deref())
}

/// Who takes the item over after `was` dropped out: the entry after it in the item's order, or the
/// first when it is none of them. The contract's order stands for an item that names none.
fn next(punch: &str, item: &str, was: &Seat) -> Option<Seat> {
    let plan = plan_records::plan("", punch, None);
    let roles = &plan
        .items
        .iter()
        .find(|i| i.id.as_deref() == Some(item))?
        .roles;
    let fallback = if roles.fallback.is_empty() {
        &plan.roles.fallback
    } else {
        &roles.fallback
    };
    let from = fallback
        .iter()
        .position(|entry| names(entry, was))
        .map_or(0, |at| at + 1);
    fallback.get(from).cloned()
}

/// The command that hands `item` to who takes it over after `was` dropped out, as the punch list
/// says; `None` when it names nobody more.
#[must_use]
pub fn taken_over_by(punch: &str, item: &str, was: &Seat) -> Option<String> {
    next(punch, item, was).map(|seat| format!("ns start-agent --item {item} {}", flags(&seat)))
}

/// Whether the shift log's `log` last has an agent leave its item before it was done, with nobody
/// on it since.
#[must_use]
pub fn dropped_out(log: &str, agent: &str) -> bool {
    said_of(log, agent).fold(false, |out, line| {
        Left::of_line(&line).is_some() || (out && !line.took_up())
    })
}

/// An agent whose worker is gone before its item was done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gone {
    pub agent: String,
    pub item: String,
}

/// The agents of `run` whose worker is gone and that the shift log `log` still has at work.
fn gone(site: &Site, run: &str, log: &str) -> Vec<Gone> {
    of(site, run)
        .into_iter()
        .filter(|h| last_said(log, h).is_some_and(|line| line.took_up()))
        .filter(|h| abandoned(site, h))
        .filter_map(|agent| {
            let item = site.layout().agent_field(&agent, "item")?;
            Some(Gone { agent, item })
        })
        .collect()
}

/// The shift log's lines for the agents of `run` whose worker is gone and that `log` still has at
/// work, each with the agent and at the time its worker last wrote: whoever looks at the shift sees
/// it at once, and it is the same moment once the log has the line.
#[must_use]
pub fn gone_unsaid(site: &Site, run: &str, log: &str) -> Vec<(Gone, String)> {
    gone(site, run, log)
        .into_iter()
        .filter_map(|gone| {
            // One that never wrote is gone as of now.
            let wrote = site
                .for_shift(&gone.agent)
                .path("worker-output")
                .and_then(crate::system::fs::written_at);
            // It was there at least a moment: a launch and an end of one second read as one.
            let begun = worker_result(site, &gone.agent, "started")
                .and_then(|t| nightshift_domain::scheduled::parse_stamp(&t))
                .map_or(i64::MIN, |t| t + 1);
            let at = crate::system::clock::local_time(
                wrote
                    .unwrap_or_else(crate::system::clock::epoch_now)
                    .max(begun),
                crate::system::clock::Precision::Second,
            )?;
            let line = Left {
                why: Why::Crashed,
                said: None,
            }
            .line(&gone.agent);
            Some((gone, format!("{at} · {line}")))
        })
        .collect()
}

/// How often a worker that ended looks for the line of its start.
const START_LOOK: std::time::Duration = std::time::Duration::from_millis(50);

/// Waits until the shift log says the agent of `site` took its item up, while the process that
/// starts it lives to write that line. A worker can end before its start is on record, and its end
/// written first would read as an earlier one. A stop order ends the wait: no start is written then.
pub fn wait_for_start(site: &Site) {
    let Some(agent) = site.selected_shift() else {
        return;
    };
    let told = || {
        last_said(&crate::shift::shift_log::text(site), &agent).is_some_and(|line| line.took_up())
    };
    let stopped = || site.path("stop").is_some_and(|s| s.is_there());
    // Asked in this order: the line is written before its writer ends.
    while starting(site, &agent) && !told() && !stopped() {
        crate::system::clock::sleep(START_LOOK);
    }
}

/// Says in the shift log why the agent of `site` left its item before it was done, once for each
/// time it took it up. A shift that is no agent, or one that has clocked out, says nothing.
pub fn left(site: &Site, why: Why, said: Option<String>) {
    let Some(run) = site.selected_shift() else {
        return;
    };
    if site.layout().agent_field(&run, "item").is_none() {
        return;
    }
    if site.path("ended").is_some_and(|e| e.holds_file()) {
        return;
    }
    let told = crate::shift::shift_log::text(site);
    if last_said(&told, &run).is_some_and(|line| Left::of_line(&line).is_some()) {
        return;
    }
    crate::crew::review_steps::over(site, true);
    crate::shift::shift_log::note(site, &Left { why, said }.line(&run));
}

/// Why a worker that exited with `rc` left its item, and the line it said why on, from its last
/// words: a process that was killed crashed, whatever it was writing about.
#[must_use]
pub fn leaving(rc: i32, words: &str) -> (Why, Option<String>) {
    use nightshift_domain::trial::{self, Answer};
    let why = Why::of_exit(rc, words);
    let said = match why {
        Why::OutOfUsage => trial::said(words, Answer::OutOfUsage),
        Why::SignedOut => trial::said(words, Answer::SignedOut),
        _ if rc > 128 => None,
        _ => trial::said(words, Answer::Failed),
    };
    (why, said)
}

/// The end of what a worker's CLI printed: the error its last JSON result tells, else its last
/// lines in plain words. Its words begin `from` bytes into `log`, as
/// [`output_from`](crate::crew::worker::output_from) gives it.
#[must_use]
pub fn last_words_from(log: &std::path::Path, from: u64) -> String {
    const TAIL: u64 = 16 * 1024;
    const LINES: usize = 4;
    let text = crate::host::limits::tail_of_lines_from(log, from, TAIL).unwrap_or_default();
    crate::crew::worker::error_result(&text).unwrap_or_else(|| {
        let mut lines: Vec<&str> = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('{'))
            .rev()
            .take(LINES)
            .collect();
        lines.reverse();
        lines.join("\n")
    })
}

/// The items agents of `run` are working now.
#[must_use]
pub fn held_items(site: &Site, run: &str) -> Vec<String> {
    if run.is_empty() {
        return Vec::new();
    }
    of(site, run)
        .iter()
        .filter(|h| running(site, h))
        .filter_map(|h| site.layout().agent_field(h, "item"))
        .collect()
}

/// When an agent last wrote something: a tool call, its output, its transcript or the records of
/// its launch.
#[must_use]
pub fn last_wrote(site: &Site, agent: &str) -> Option<std::time::SystemTime> {
    let run = site.for_shift(agent);
    let session = crate::shift::shift_records::session_line(&run, 2);
    ["pulse", "worker-output", "worker-result", "lease"]
        .into_iter()
        .filter_map(|key| run.path(key))
        .chain(subagent_transcript(site, agent))
        .chain((!session.is_empty()).then(|| session.into()))
        .filter_map(|file| crate::system::fs::metadata(file).ok()?.modified().ok())
        .max()
}

/// The field of a worker result that says when the computer last woke while the agent was at work.
const WOKE: &str = "woke";

/// The computer slept until `at`, and the agents of the shift `site` selects with it: the silence of
/// each one at work is counted from there.
pub fn woke(site: &Site, at: i64) {
    let shift = site.selected_shift().unwrap_or_default();
    for agent in of(site, &shift).iter().filter(|a| running(site, a)) {
        if let Err(e) = add_to_result(site, agent, WOKE, &at.to_string()) {
            eprintln!("nightshift: the time the computer slept counts as silence of {agent}: {e}");
        }
    }
}

/// Since when an agent is silent: when it last wrote something, or when the computer woke since.
fn silent_since(site: &Site, agent: &str) -> Option<std::time::SystemTime> {
    let woke = worker_result(site, agent, WOKE)
        .and_then(|at| at.parse().ok())
        .map(|at| std::time::UNIX_EPOCH + std::time::Duration::from_secs(at));
    last_wrote(site, agent).max(woke)
}

/// Whether an agent is running and wrote something within the idle window. One that went quiet for
/// longer no longer counts as at work, as the watchman judges a session.
#[must_use]
pub fn at_work(site: &Site, agent: &str) -> bool {
    // When it wrote is asked first: whether it runs may take reading the end of its transcript.
    silent_since(site, agent).is_some_and(|at| !past_window(site, at)) && running(site, agent)
}

/// Since when an agent is silent, once that is longer ago than the idle window.
#[must_use]
pub fn quiet_since(site: &Site, agent: &str) -> Option<std::time::SystemTime> {
    silent_since(site, agent).filter(|at| past_window(site, *at))
}

/// Whether `at` is longer ago than the idle window.
fn past_window(site: &Site, at: std::time::SystemTime) -> bool {
    let window = u64::try_from(crate::shift::idle::window(site)).unwrap_or(0) * 60;
    // A file dated after this moment was written before the clock was set back.
    let quiet = crate::system::clock::age(at).unwrap_or_else(|ahead| ahead.duration());
    quiet.as_secs() >= window
}

/// Whether an agent may still write to its shift's records: its process lives, it is a subagent at
/// work, or a start of it is under way. A subagent has no process to ask, so one whose session died
/// is told by its silence.
#[must_use]
pub fn may_write(site: &Site, agent: &str) -> bool {
    starting(site, agent)
        || if subagent(site, agent).is_some() {
            at_work(site, agent)
        } else {
            running(site, agent)
        }
}

/// The branch an agent works on, from its worktree records: the same in every repository, or each
/// one's when they differ.
#[must_use]
pub fn branch(site: &Site, agent: &str) -> Option<String> {
    let own = crate::checkout::checkouts::recorded(&site.for_shift(agent)).unwrap_or_default();
    let mut names: Vec<String> = own.into_iter().map(|c| c.worktree.branch).collect();
    names.dedup();
    (!names.is_empty()).then(|| names.join(", "))
}

/// The commits an agent made since it left its parent's branch, in all of its repositories, and
/// whether a worktree of it holds changes not committed. One that is gone is read from its branch;
/// `None` when that cannot be read either.
#[must_use]
pub fn commits(site: &Site, agent: &str) -> Option<(String, bool)> {
    let own = crate::checkout::checkouts::recorded(&site.for_shift(agent)).ok()?;
    let (mut count, mut dirty) = (0_u64, false);
    for c in &own {
        let w = &c.worktree;
        if w.base.is_empty() {
            return None;
        }
        let there = w.path.holds_folder();
        let (dir, range) = if there {
            (&w.path, format!("{}..HEAD", w.base))
        } else {
            (&w.checkout, format!("{}..refs/heads/{}", w.base, w.branch))
        };
        let args = ["rev-list", "--count", &range];
        let (_, said) = crate::checkout::git::exchange(dir, &args, b"", |code| code == 0).ok()?;
        count += String::from_utf8_lossy(&said).trim().parse::<u64>().ok()?;
        dirty |= there && crate::checkout::revision::dirty(&w.path).ok()?;
    }
    (!own.is_empty()).then(|| (count.to_string(), dirty))
}

/// How far a running agent has got: commits on its branch, whether its worktree is clean, and
/// how long ago it last called a tool.
#[must_use]
pub fn progress(site: &Site, agent: &str) -> String {
    let run = site.for_shift(agent);
    let mut out = String::new();
    if let Some((n, dirty)) = commits(site, agent) {
        put!(out, ", {n} commit(s)");
        out.push_str(if dirty {
            ", uncommitted changes"
        } else {
            ", clean worktree"
        });
    }
    let at = run
        .path("pulse")
        .filter(|p| crate::project::state_dir::is_plain_file(p))
        .and_then(crate::system::fs::written_at);
    if let Some(at) = at {
        put!(
            out,
            ", last tool call {}m ago",
            (crate::system::clock::epoch_now() - at) / 60
        );
    }
    out
}

/// One agent as status reports it: its item, whether it runs, how its worker ended, and its
/// branch.
#[must_use]
pub fn status_line(site: &Site, agent: &str) -> String {
    let run = site.for_shift(agent);
    let item = site.layout().agent_field(agent, "item").unwrap_or_default();
    let ended = run
        .path("ended")
        .is_some_and(|e| crate::project::state_dir::is_plain_file(&e));
    let mut state = if ended {
        "ended".to_owned()
    } else if running(site, agent) {
        let worker = subagent(site, agent).map_or_else(
            || {
                // An agent of the owner's own command holds no lease: its worker's record names it.
                let held = lease::load(&run).map(|l| l.pid).filter(|p| !p.is_empty());
                let pid = held.or_else(|| worker_result(site, agent, "pid"));
                format!("pid {}", pid.unwrap_or_default())
            },
            |id| format!("subagent {id}"),
        );
        format!("running ({worker}){}", progress(site, agent))
    } else {
        "not running".to_owned()
    };
    if !state.starts_with("running") {
        if let Some(code) = worker_result(site, agent, "exit") {
            put!(state, ", its process exited {code}");
            if let Some(sig) = worker_result(site, agent, "signal") {
                put!(state, " (signal {sig})");
            }
        }
        let has_log = run
            .path("worker-output")
            .and_then(|o| crate::system::fs::metadata(o).ok())
            .is_some_and(|m| m.len() > 0);
        if has_log {
            put!(state, ", log {}", run.name("worker-output"));
        }
        let text = run
            .path("punch-list")
            .and_then(|p| crate::shift::punch_file::read(&p).ok())
            .unwrap_or_default();
        let open = nightshift_domain::punch::items(&text)
            .iter()
            .enumerate()
            .any(|(nth, i)| {
                i.id == item && nightshift_domain::punch::item_is_open_work(&text, nth, i)
            });
        if open {
            state.push_str(", item still open");
        }
    }
    let branch = branch(site, agent).map_or_default(|b| format!(", branch {b}"));
    format!(
        "{}, {state}{branch} ({agent})",
        nightshift_domain::agent_line::title(agent)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_item_goes_to_the_next_model_of_the_same_host_and_then_on() {
        let punch = "## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n  - Builder: claude model opus\n  - Fallback: claude model sonnet; claude model haiku; codex\n";
        let after = |model: &str| {
            let was = Seat {
                model: Some(model.to_owned()),
                ..Seat::legacy("claude", None, None)
            };
            next(punch, "aa11", &was).map(|seat| flags(&seat))
        };
        assert_eq!(
            after("opus").as_deref(),
            Some("--host claude --model sonnet")
        );
        assert_eq!(
            after("sonnet").as_deref(),
            Some("--host claude --model haiku")
        );
        assert_eq!(after("haiku").as_deref(), Some("--host codex"));
    }
}
