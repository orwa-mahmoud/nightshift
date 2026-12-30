//! A subagent of the coordinator's own session as an agent of the shift. Its tool calls fire the
//! session's own hooks, so its work is told apart by the subagent's id: the agent's run keeps a
//! conversation record that names the subagent's own transcript, and every reading, mark and event
//! of that work goes to the agent's run, as it does for an agent with a process of its own.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use nightshift_domain::agent_line;
use nightshift_domain::leaving::Why;
use nightshift_domain::subagent;

use crate::crew::agents;
use crate::crew::worker;
use crate::host::limits;
use crate::host::usage;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::record::growing_file;
use crate::shift::gate_usage;
use crate::shift::shift_end;
use crate::shift::shift_log;
use crate::shift::shift_records::{self, session_line};
use crate::system::clock::{epoch_now, local_now, local_time, Precision};
use crate::system::write;

/// How long the end of a subagent waits for its last words: Claude Code writes a transcript a
/// little after the turn it holds.
const LAST_WORDS: Duration = Duration::from_secs(2);
const LAST_WORDS_POLL: Duration = Duration::from_millis(50);

/// What the coordinator declared of a subagent.
#[derive(Debug, Clone, Copy)]
pub struct Declared<'a> {
    pub id: &'a str,
    pub host: &'a str,
    pub model: &'a str,
    pub effort: &'a str,
}

/// The agent of `site`'s shift that the subagent `id` works, ended or not.
#[must_use]
pub fn agent_of(site: &Site, id: &str) -> Option<String> {
    let shift = site.selected_shift().filter(|s| !s.is_empty())?;
    agents::of(site, &shift)
        .into_iter()
        .find(|a| agents::subagent(site, a).as_deref() == Some(id))
}

/// The transcripts beside `transcript` that agents of `site`'s shift answer for, each with its
/// agent: the one each works in now, and any its readings already came from.
#[must_use]
pub fn answered_for(site: &Site, transcript: &Path) -> BTreeMap<PathBuf, String> {
    let shift = site.selected_shift().unwrap_or_default();
    let mut out = BTreeMap::new();
    if shift.is_empty() {
        return out;
    }
    for agent in agents::of(site, &shift) {
        let Some(id) = agents::subagent(site, &agent) else {
            continue;
        };
        for path in usage::sources(&site.for_shift(&agent)) {
            out.insert(path, agent.clone());
        }
        out.insert(usage::subagent_file(transcript, &id), agent);
    }
    out
}

/// The transcript the agent of `run` works in, by its own conversation record.
fn transcript(run: &Site) -> Option<PathBuf> {
    Some(PathBuf::from(session_line(run, 2))).filter(|p| !p.as_os_str().is_empty())
}

/// Give the agent's run a conversation record that names the subagent and its transcript.
///
/// # Errors
/// The record could not be written.
pub fn bind(run: &Site, id: &str, host: &str, transcript: &Path) -> io::Result<()> {
    let name = subagent::session(id);
    if session_line(run, 1) == name {
        return Ok(());
    }
    let file = run
        .path("session")
        .ok_or_else(|| io::Error::other("this layout keeps no conversation record"))?;
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    write::replace(
        &file,
        &format!("{name}\n{}\n\n\n{host}\n", transcript.display()),
    )
}

/// How many bytes of `transcript` the run has read.
fn counted(run: &Site, transcript: &Path) -> u64 {
    usage::offset(run, &usage::transcript_id(transcript))
        .parse()
        .unwrap_or(0)
}

/// The bytes of `transcript` the run has not read yet, as text.
fn unread(run: &Site, transcript: &Path) -> String {
    let read = counted(run, transcript);
    let bytes = growing_file::added(transcript, read).unwrap_or_default();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Whether the transcript holds work the run has not counted.
fn grew(run: &Site, transcript: &Path) -> bool {
    let read = counted(run, transcript);
    fs::metadata(transcript).is_ok_and(|m| m.len() > read)
}

/// Open the agent's span of work at `at`: its first one, or a new one after an end. The time
/// between two spans is nobody's work.
fn open_span(run: &Site, label: &str, at: i64) -> io::Result<()> {
    if !shift_records::receipts_enabled(run) {
        return Ok(());
    }
    if usage::mark_count(run) == 0 {
        gate_usage::mark_arm_at(run, &[], at)?;
    } else {
        usage::mark(run, "", "resume", Some(at), None, None)?;
    }
    usage::set_active(run, Some(label))
}

/// When the work the run has not counted yet began: never before its last mark.
fn began(run: &Site, transcript: &Path) -> i64 {
    let at = subagent::began(&unread(run, transcript)).unwrap_or_else(epoch_now);
    usage::last_mark_at(run).map_or(at, |last| at.max(last))
}

/// Record the subagent the coordinator declared as the worker of the agent `run`, whose item is
/// `label`, from the moment its transcript says it began. The worker record names the session it
/// belongs to: the subagent draws on that session's allowance.
///
/// # Errors
/// What could not be written.
pub fn declare(run: &Site, parent: &Site, label: &str, d: &Declared<'_>) -> Result<(), String> {
    let transcript = usage::subagent_file(Path::new(&session_line(parent, 2)), d.id);
    let at = if is_plain_file(&transcript) {
        began(run, &transcript)
    } else {
        epoch_now()
    };
    let result = run
        .path("worker-result")
        .ok_or("this layout keeps no worker result")?;
    let record = subagent::worker_record(&subagent::Launch {
        id: d.id,
        host: d.host,
        session: &session_line(parent, 1),
        model: d.model,
        effort: d.effort,
        started: &local_time(at, Precision::Second).unwrap_or_else(|| local_now(Precision::Second)),
    });
    fs::write(&result, record).map_err(|e| format!("{}: {e}", result.display()))?;
    bind(run, d.id, d.host, &transcript).map_err(|e| format!("its conversation record: {e}"))?;
    open_span(run, label, at).map_err(|e| format!("its usage: {e}"))
}

/// The label of the item the agent of `run` was given.
fn label(run: &Site) -> Option<String> {
    let agent = run.selected_shift()?;
    let item = run.layout().agent_field(&agent, "item")?;
    nightshift_domain::punch::items(&crate::shift::punch_file::text(run))
        .into_iter()
        .find(|i| i.id == item)
        .map(|i| i.label)
}

/// Put an ended agent back to work when its subagent went on after its end, as one does when the
/// coordinator sends it a message. `true` while the agent is at work; `false` when it was stopped
/// or its shift is over.
#[must_use]
pub fn take_up_again(parent: &Site, agent: &str, transcript: &Path) -> bool {
    let run = parent.for_shift(agent);
    let (Some(ended), Some(armed)) = (run.path("ended"), run.path("armed")) else {
        return false;
    };
    if !ended.holds_file() {
        return true;
    }
    if run.path("stop").is_some_and(|s| s.is_there()) || !parent.is_live() {
        return false;
    }
    let Some(label) = label(&run) else {
        return false;
    };
    let at = began(&run, transcript);
    // Of the calls of one turn that run at once, the one that takes the ending away goes on.
    if fs::remove_file(&ended).is_err() {
        return !ended.holds_file();
    }
    let opened = fs::write(&armed, "")
        .and_then(|()| again(&run, at))
        .and_then(|()| open_span(&run, &label, at));
    if let Err(e) = opened {
        eprintln!(
            "nightshift: {} went on, and its records were not all opened: {e}",
            agent_line::words(agent)
        );
    }
    let log = shift_log::text(parent);
    if let Some(line) = subagent::resumed(&log, agent) {
        shift_log::note(parent, &line);
    }
    true
}

/// The worker record of work taken up again at `at`.
fn again(run: &Site, at: i64) -> io::Result<()> {
    let file = run
        .path("worker-result")
        .ok_or_else(|| io::Error::other("this layout keeps no worker result"))?;
    let started = local_time(at, Precision::Second).unwrap_or_else(|| local_now(Precision::Second));
    write::replace(
        &file,
        &subagent::started_again(&fs::read_to_string(&file)?, &started),
    )
}

/// Close the agent's span where its transcript ends, with what it spent read from there. Nothing
/// for an agent no subagent works, or whose span is closed.
///
/// # Errors
/// A reading or a mark could not be written.
pub fn close(run: &Site) -> io::Result<()> {
    let agent = run.selected_shift().unwrap_or_default();
    if agents::subagent(run, &agent).is_none() || usage::active(run).is_none() {
        return Ok(());
    }
    let Some(file) = transcript(run).filter(|t| is_plain_file(t)) else {
        return gate_usage::handback(run);
    };
    name_effort(run, &agent, &file)?;
    if shift_records::receipts_enabled(run) && shift_records::receipts(run, "usage") != "off" {
        crate::host::host_adapter::read_transcript(run, &file)?;
    }
    let last = usage::last_mark_at(run);
    let at = usage::last_epoch(&file).max(last);
    gate_usage::handback_at(run, at)
}

/// Keep the effort the transcript names, when the coordinator declared none.
fn name_effort(run: &Site, agent: &str, transcript: &Path) -> io::Result<()> {
    if agents::worker_result(run, agent, "effort").is_some() {
        return Ok(());
    }
    let text = limits::tail(transcript, EFFORT_TAIL).unwrap_or_default();
    let (Some(effort), Some(file)) = (subagent::effort(&text), run.path("worker-result")) else {
        return Ok(());
    };
    let mut record = fs::OpenOptions::new().append(true).open(file)?;
    io::Write::write_all(&mut record, format!("effort={effort}\n").as_bytes())
}

/// The end of a transcript its effort is looked for in.
const EFFORT_TAIL: u64 = 1_048_576;

/// Count what a subagent whose agent has ended wrote since: its last words when they reached the
/// transcript late, or work done after the agent was stopped.
///
/// # Errors
/// A reading or a mark could not be written.
pub fn catch_up(parent: &Site, agent: &str) -> io::Result<()> {
    let run = parent.for_shift(agent);
    let ended = run.path("ended").is_some_and(|e| e.holds_file());
    let Some(file) = transcript(&run).filter(|t| ended && grew(&run, t)) else {
        return Ok(());
    };
    if !limits::claude_turn_over(&file) {
        return Ok(());
    }
    let Some(label) = label(&run) else {
        return Ok(());
    };
    open_span(&run, &label, began(&run, &file))?;
    close(&run)
}

/// Wait a moment for the transcript to hold the end of the turn.
fn wait_for_last_words(transcript: &Path) {
    let until = crate::system::clock::instant() + LAST_WORDS;
    while !limits::claude_turn_over(transcript) && crate::system::clock::instant() < until {
        crate::system::clock::sleep(LAST_WORDS_POLL);
    }
}

/// The subagent of `agent` stopped: the agent ends, out of its item when the API refused the turn
/// it ended on. One already ended is taken up again first when its transcript went on.
pub fn stopped(parent: &Site, agent: &str, named: Option<&Path>) {
    let run = parent.for_shift(agent);
    let file = named.map(Path::to_path_buf).or_else(|| transcript(&run));
    if let Some(file) = &file {
        wait_for_last_words(file);
    }
    if run.path("ended").is_some_and(|e| e.holds_file()) {
        let went_on = file.as_deref().is_some_and(|f| grew(&run, f));
        if !went_on {
            return;
        }
        if !take_up_again(parent, agent, file.as_deref().unwrap_or(Path::new(""))) {
            if let Err(e) = catch_up(parent, agent) {
                eprintln!(
                    "nightshift: what {} did after its end was not counted: {e}",
                    agent_line::words(agent)
                );
            }
            return;
        }
    }
    // Only an error the turn ended on counts: an earlier one was retried, and a reply may well
    // talk about limits of the code it worked on.
    let words = file
        .as_deref()
        .filter(|f| limits::claude_errored_tail(f))
        .and_then(limits::claude_last_api_error);
    match words {
        Some(words) => {
            let (why, said) = agents::leaving(1, &words);
            end(&run, agent, Some((why, said)), "its subagent stopped");
        }
        None => end(&run, agent, None, "its subagent finished"),
    }
}

fn end(run: &Site, agent: &str, left: Option<(Why, Option<String>)>, summary: &str) {
    let failed = left.is_some();
    if let Some((why, said)) = left {
        agents::left(run, why, said);
    }
    if let Some(result) = run.path("worker-result") {
        if let Err(e) = worker::record_end(&result, i32::from(failed)) {
            eprintln!(
                "nightshift: the end of {} was not recorded in {}: {e}",
                agent_line::words(agent),
                result.display()
            );
        }
    }
    if !shift_end::end(run, summary) {
        eprintln!(
            "nightshift: {} was not clocked out after its subagent",
            agent_line::words(agent)
        );
    }
}

/// The session `session` of `parent`'s shift is over, and its subagents with it: each agent one of
/// them still worked ends where its transcript does. A subagent that goes on after all takes its
/// agent up again at its next tool call.
pub fn session_over(parent: &Site, session: &str) {
    let shift = parent.selected_shift().unwrap_or_default();
    if shift.is_empty() || session.is_empty() {
        return;
    }
    for agent in agents::of(parent, &shift) {
        let run = parent.for_shift(&agent);
        let its = agents::subagent(parent, &agent).is_some()
            && agents::worker_result(parent, &agent, "session").as_deref() == Some(session);
        if !its || run.path("ended").is_some_and(|e| e.holds_file()) {
            continue;
        }
        let done = transcript(&run).is_some_and(|t| limits::claude_subagent_finished(&t));
        if done {
            end(&run, &agent, None, "its subagent finished");
        } else {
            end(
                &run,
                &agent,
                Some((Why::Crashed, None)),
                "its session ended",
            );
        }
    }
}
