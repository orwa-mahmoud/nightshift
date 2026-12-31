//! The tool calls a shift has under way, one small file each: of its conversation, and of that
//! conversation's subagents. However long a call runs, its time is work, whatever else ends beside
//! it, so each is told from the others by its own id.
//!
//! A hook writes a call's file as it begins and takes it away as it ends, and reads no other. Whether
//! the call of a file still runs is asked only when a long silence has to be judged: its end may
//! never have come, because the host crashed or a person cut the turn off.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::io;
use std::path::PathBuf;

use crate::crew::agents;
use crate::host::hosts;
use crate::project::site::Site;
use crate::shift::lease;
use crate::shift::shift_records;
use crate::system::clock::epoch_now;
use crate::system::process;

/// Who makes a call, as a hook's payload names it.
#[derive(Debug, Clone, Copy)]
pub struct Caller<'a> {
    pub session: &'a str,
    /// The subagent that makes it; empty for the conversation itself.
    pub agent: &'a str,
}

/// The line a call's file gets when the turn it belongs to is over. Should its end come after all,
/// it was running the whole time.
const CUT: &str = "cut";

/// How a call whose host gives it no id is named, before a number of its own.
const UNNAMED: &str = "call-";

/// One call on record.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Call {
    file: PathBuf,
    since: i64,
    session: String,
    agent: String,
    /// The generation of the lease it was made under, and the process it runs under.
    generation: String,
    pid: String,
    start: String,
    /// The command or the tool, as it is safe to show; empty in a file an earlier version wrote.
    what: String,
    cut: bool,
}

impl Call {
    fn read(file: PathBuf) -> Option<Self> {
        let text = fs::read_to_string(&file).ok()?;
        let mut lines = text.lines();
        let mut cells = lines.next()?.split('\t').map(str::to_owned);
        Some(Self {
            since: cells.next()?.parse().ok()?,
            session: cells.next()?,
            agent: cells.next()?,
            generation: cells.next()?,
            pid: cells.next()?,
            start: cells.next()?,
            what: cells.next().unwrap_or_default(),
            cut: lines.next() == Some(CUT),
            file,
        })
    }

    fn unnamed(&self) -> bool {
        self.file
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with(UNNAMED))
    }

    /// Whether it still runs, as far as anything tells: its turn goes on, its conversation has the
    /// shift under the same lease, and the process that made it lives.
    fn runs(&self, site: &Site, generation: &str) -> bool {
        !self.cut
            && self.generation == generation
            && crate::host::pulse::holds(site, &self.session)
            && (self.pid.is_empty()
                || process::recorded(&self.pid, &self.start) != process::Alive::No)
    }
}

fn folder(site: &Site) -> Option<PathBuf> {
    site.path("open-calls")
}

fn generation(lease: Option<&lease::Lease>) -> String {
    lease.map_or_default(|l| l.generation.to_string())
}

/// A host's id for a call as a file name.
fn name_of(id: &str) -> String {
    id.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        .take(120)
        .collect()
}

fn all(site: &Site) -> Vec<Call> {
    let mut calls: Vec<Call> = folder(site)
        .and_then(|dir| fs::read_dir(dir).ok())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| Call::read(entry.path()))
        .collect();
    calls.sort_by(|a, b| (a.since, &a.file).cmp(&(b.since, &b.file)));
    calls
}

/// The process a call runs under: the one that holds the lease, else the host's own, which the hook
/// that records the call descends from. Empty where neither is known.
fn maker(site: &Site, lease: Option<&lease::Lease>) -> (String, String) {
    if let Some(l) = lease.filter(|l| !l.pid.is_empty()) {
        return (l.pid.clone(), l.start.clone());
    }
    let host = lease.map_or_else(|| shift_records::session_host(site), |l| l.host.clone());
    hosts::process_above(&host).map_or_default(|pid| {
        let start = process::start_time(&pid);
        (pid, start)
    })
}

/// The call `id` of `what`, a command or a tool, begins now.
///
/// # Errors
/// Its file could not be written.
pub fn begin(site: &Site, id: &str, who: Caller<'_>, what: &str) -> io::Result<()> {
    let Some(dir) = folder(site) else {
        return Ok(());
    };
    let lease = lease::load(site);
    let (pid, start) = maker(site, lease.as_ref());
    let text = format!(
        "{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
        epoch_now(),
        who.session,
        who.agent,
        generation(lease.as_ref()),
        pid,
        start,
        what.replace(['\t', '\n', '\r'], " "),
    );
    fs::create_dir_all(&dir)?;
    let name = name_of(id);
    if !name.is_empty() {
        return fs::write(dir.join(name), text);
    }
    // Calls with no id are told apart by number: one more for each that begins beside another.
    for n in 1_u32.. {
        let made = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dir.join(format!("{UNNAMED}{n}")));
        match made {
            Ok(mut file) => return io::Write::write_all(&mut file, text.as_bytes()),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// The call `id` ended. When it began, where it was on record.
///
/// # Errors
/// Its file could not be removed.
pub fn end(site: &Site, id: &str, who: Caller<'_>) -> io::Result<Option<i64>> {
    let Some(dir) = folder(site) else {
        return Ok(None);
    };
    let name = name_of(id);
    let call = if name.is_empty() {
        all(site)
            .into_iter()
            .rfind(|c| c.unnamed() && c.session == who.session && c.agent == who.agent)
    } else {
        Call::read(dir.join(name))
    };
    let Some(call) = call else {
        return Ok(None);
    };
    match fs::remove_file(&call.file) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(Some(call.since)),
    }
}

/// Whose calls are over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Over<'a> {
    /// The conversation's own: its turn ended, and its subagents may work on.
    Turn,
    /// The conversation goes on with a new prompt. A turn that left a call open was cut off, and the
    /// subagents it waited for went with it.
    Prompt,
    /// One subagent's.
    Agent(&'a str),
    /// Every one: the conversation ended.
    Session,
}

/// Mark the calls of `session` that are over and whose end never came.
///
/// # Errors
/// A call's file could not be marked.
pub fn cut(site: &Site, session: &str, over: Over<'_>) -> io::Result<()> {
    let open: Vec<Call> = all(site)
        .into_iter()
        .filter(|c| !c.cut && c.session == session)
        .collect();
    let left = open.iter().find(|c| c.agent.is_empty()).map(|c| c.since);
    for call in &open {
        let ended = match over {
            Over::Turn => call.agent.is_empty(),
            Over::Prompt => {
                call.agent.is_empty() || left.is_some_and(|waited| call.since >= waited)
            }
            Over::Agent(agent) => call.agent == agent,
            Over::Session => true,
        };
        if !ended {
            continue;
        }
        let marked = fs::OpenOptions::new()
            .append(true)
            .open(&call.file)
            .and_then(|mut file| io::Write::write_all(&mut file, format!("{CUT}\n").as_bytes()));
        match marked {
            // It ended meanwhile.
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            marked => marked?,
        }
    }
    Ok(())
}

/// The calls that run in the conversation of `site`.
fn running(site: &Site) -> Vec<Call> {
    let mut calls = all(site);
    if calls.is_empty() {
        return calls;
    }
    let now = generation(lease::load(site).as_ref());
    calls.retain(|c| c.runs(site, &now));
    calls
}

/// Whether a call of the conversation of `site`, or of one of its subagents, runs now.
#[must_use]
pub fn any(site: &Site) -> bool {
    !running(site).is_empty()
}

/// What the conversation of `site`, or one of its subagents, runs the longest now, and since when.
#[must_use]
pub fn oldest(site: &Site) -> Option<(String, i64)> {
    running(site).into_iter().next().map(|c| (c.what, c.since))
}

/// When the conversation of `site` made the call its process ended in: nothing told the call's end,
/// and the conversation went with it.
#[must_use]
pub fn broken_off(site: &Site) -> Option<i64> {
    let now = generation(lease::load(site).as_ref());
    all(site)
        .into_iter()
        .rfind(|c| c.agent.is_empty())
        .filter(|c| {
            !c.cut
                && c.generation == now
                && crate::host::pulse::holds(site, &c.session)
                && !c.pid.is_empty()
                && process::recorded(&c.pid, &c.start) == process::Alive::No
        })
        .map(|c| c.since)
}

/// Whether a call runs in the conversation of `site` whose turn its transcript says is over. What
/// that turn left open was cut off with it, and so were the subagents it waited for: only one that
/// works in the background was at its call before.
#[must_use]
pub fn in_background(site: &Site) -> bool {
    let calls = running(site);
    let left = calls.iter().find(|c| c.agent.is_empty()).map(|c| c.since);
    calls
        .iter()
        .any(|c| !c.agent.is_empty() && left.is_none_or(|waited| c.since < waited))
}

/// The calls that run now, as the time of the site's shift counts them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Work {
    /// One of the shift's own: of its conversation, or of a subagent with no item of its own.
    pub own: bool,
    /// When the oldest one of its agents began.
    pub agents: Option<i64>,
}

/// The calls that run now for the site's shift. A subagent's are on the record of its conversation,
/// also when it works an item as an agent of the shift.
#[must_use]
pub fn work(site: &Site) -> Work {
    let shift = site.selected_shift().unwrap_or_default();
    if let Some(parent) = site.parent_shift() {
        let parent = site.for_shift(&parent);
        let own = match agents::subagent(&parent, &shift) {
            Some(id) => running(&parent).iter().any(|c| c.agent == id),
            None => any(site),
        };
        return Work { own, agents: None };
    }
    let (subagents, processes): (Vec<_>, Vec<_>) = agents::of(site, &shift)
        .into_iter()
        .map(|agent| (agents::subagent(site, &agent), agent))
        .partition(|(id, _)| id.is_some());
    let (theirs, own): (Vec<Call>, Vec<Call>) = running(site).into_iter().partition(|c| {
        subagents
            .iter()
            .any(|(id, _)| id.as_deref() == Some(c.agent.as_str()))
    });
    let agents = processes
        .iter()
        .flat_map(|(_, agent)| running(&site.for_shift(agent)))
        .chain(theirs)
        .map(|c| c.since)
        .min();
    Work {
        own: !own.is_empty(),
        agents,
    }
}

/// Take the records of a shift whose end they would outlive.
///
/// # Errors
/// They could not be removed.
pub fn forget(site: &Site) -> io::Result<()> {
    folder(site)
        .filter(|dir| dir.is_there())
        .map_or(Ok(()), |dir| crate::system::write::drop_path(&dir))
}
