//! Who may take a shift over: a paused site, a paused shift whose deadline has passed, and the
//! worker fence read from the lease, the session record and their processes. Nothing a model
//! wrote is consulted.

use crate::system::fs;
use crate::system::fs::OnDisk as _;

use crate::crew::agents;
use crate::host::hosts;
use crate::host::open_calls;
use crate::host::ownership::session_present;
use crate::host::turn;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::shift::lease::{self, Lease};
use crate::shift::shift_records::{recorded_host, session_line};
use crate::system::clock;
use crate::system::process::{recorded, Alive};

pub(crate) fn plain(site: &Site, key: &str) -> bool {
    site.path(key).is_some_and(|p| is_plain_file(&p))
}

/// A stop-work order or a written ending: the recorded pid is leftover, not a second agent.
#[must_use]
pub fn site_paused(site: &Site) -> bool {
    plain(site, "stop") || plain(site, "ended")
}

/// The deadline on file as an epoch; `None` when none is set or it cannot be read.
#[must_use]
pub fn deadline_file(site: &Site) -> Option<i64> {
    crate::shift::deadline::in_file(site)
}

/// Whether the deadline on file has passed.
#[must_use]
pub fn deadline_passed(site: &Site) -> bool {
    deadline_file(site).is_some_and(|d| clock::epoch_now() >= d)
}

/// Who works a shift now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Occupant {
    /// The headless worker the lease was issued to, by its process.
    Worker(String),
    /// The conversation of `host` a person talks to, by its process.
    Conversation { host: String, pid: String },
    /// A conversation of `host` whose process is not on record, seen at work at `at`. It counts as at
    /// work until `until` if nothing more is seen of it, when that can be said.
    Seen {
        host: String,
        at: i64,
        until: Option<i64>,
    },
}

/// The command `verb` on the site's shift, as it runs from anywhere.
#[must_use]
pub fn shift_command(site: &Site, verb: &str) -> String {
    let shift = site
        .selected_shift()
        .filter(|s| !s.is_empty())
        .map_or_default(|s| format!(" --shift {s}"));
    format!(
        "ns {verb} --project \"{}\"{shift}",
        site.workspace().display()
    )
}

impl Occupant {
    /// That this one works `shift`, as a refusal says it: who, and how they are known.
    #[must_use]
    pub fn works(&self, shift: &str) -> String {
        match self {
            Self::Worker(pid) => format!("a headless worker works {shift} (process {pid})"),
            Self::Conversation { host, pid } => {
                format!("a conversation on {host} works {shift} (process {pid})")
            }
            Self::Seen { host, at, .. } => format!(
                "a conversation on {host} works {shift} (last seen at {})",
                crate::shift::deadline::spoken(*at)
            ),
        }
    }

    /// What lets the site's shift start again while this one works it.
    #[must_use]
    pub fn gives_way(&self, site: &Site) -> String {
        match (self, site_paused(site)) {
            (Self::Worker(_), true) => format!("it leaves once its command has finished: run this again then, or cut it off with {} --now", shift_command(site, "stop-shift")),
            (Self::Worker(_), false) => format!("leave the shift to it, see how it goes with ns status, or pause the shift with {} and run this again once it has left", shift_command(site, "stop-shift")),
            (_, true) => format!("let its turn end, then run this again. When nothing runs there, {} takes the shift from it, with its deadline and its id, and this starts it", shift_command(site, "reset-shift")),
            (Self::Seen { until: Some(until), .. }, false) => format!("go on in that conversation, or, if it was closed or crashed, run this again after {}. To take the shift from it sooner, pause it with {}", crate::shift::deadline::spoken(*until), shift_command(site, "stop-shift")),
            (_, false) => format!("go on in that conversation, or pause the shift with {} and run this again once its turn has ended", shift_command(site, "stop-shift")),
        }
    }
}

/// Who works the site's shift now; `None` when nobody does. Of a shift that ended it is the worker
/// that ended it, until its process is gone.
#[must_use]
pub fn occupant(site: &Site) -> Option<Occupant> {
    if site.is_live() {
        holder(site)
    } else {
        crate::shift::shift_end::still_leaving(site).map(Occupant::Worker)
    }
}

/// Who holds the site's shift and is at work on it, whatever its markers say. The recorded
/// processes decide who: a headless worker works as long as it lives, and a conversation while its
/// turn goes on or an agent of it works. Without a process on record the conversation is known by
/// its last tool call, which came after any pause of the shift, since one that was told to leave
/// ends its turn.
#[must_use]
pub fn holder(site: &Site) -> Option<Occupant> {
    let lease = lease::load(site);
    let lives = |pid: &str, start: &str| site.processes().recorded(pid, start) == Alive::Yes;
    if let Some(l) = lease.as_ref().filter(|l| lives(&l.pid, &l.start)) {
        if !l.nonce.is_empty() {
            return Some(Occupant::Worker(l.pid.clone()));
        }
        return (!rests(site, &l.host, &l.session, &l.pid)).then(|| Occupant::Conversation {
            host: l.host.clone(),
            pid: l.pid.clone(),
        });
    }
    let pid: String = session_line(site, 3)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let session_host = || crate::shift::shift_records::session_host(site);
    if !pid.is_empty() {
        let host = session_host();
        let works = lives(&pid, &session_line(site, 4))
            && !rests(site, &host, &session_line(site, 1), &pid);
        return works.then_some(Occupant::Conversation { host, pid });
    }
    // A worker that is gone, or one that never got its process, is no conversation.
    let worker = |l: &Lease| !l.pid.is_empty() || !l.nonce.is_empty();
    if lease.as_ref().is_some_and(worker) || (lease.is_none() && !session_present(site)) {
        return None;
    }
    let at = crate::shift::shift_records::pulse_epoch(site)?;
    let told_to_leave = crate::shift::shift_history::read(site)
        .open()
        .is_some_and(|pause| at <= pause.from);
    if told_to_leave && !open_calls::any(site) {
        return None;
    }
    let (host, session) = lease.map_or_else(
        || (session_host(), session_line(site, 1)),
        |l| (l.host, l.session),
    );
    if rests(site, &host, &session, "") {
        return None;
    }
    let until = (!agents_at_work(site, &host, &session))
        .then(|| turn::silent_until(site, &host, &session))
        .flatten();
    Some(Occupant::Seen { host, at, until })
}

/// Whether nothing works in the conversation `session` on `host`, whose process is `pid` when it
/// is on record: its turn is over and no agent it waits for is at work. A shift told to stop does
/// not wait for the turn that starts it again either.
fn rests(site: &Site, host: &str, session: &str, pid: &str) -> bool {
    if site_paused(site) && asks(host, session, pid) {
        return true;
    }
    turn::over(site, host, session) && !agents_at_work(site, host, session)
}

/// Whether this process was started by that conversation: its host names the conversation to what
/// it runs, or is an ancestor of it.
fn asks(host: &str, session: &str, pid: &str) -> bool {
    let named = ["SESSION_ENV", "DETECT_ENV"]
        .into_iter()
        .filter_map(|field| hosts::field(host, field))
        .any(|names| {
            names
                .split_whitespace()
                .any(|name| crate::system::env::var(name).is_ok_and(|id| id == session))
        });
    (named && !session.is_empty())
        || (!pid.is_empty()
            && crate::system::process::ancestor(host, crate::system::env::process_id()).as_deref()
                == Some(pid))
}

/// Whether an agent of the shift, or any subagent of its conversation, is at work.
fn agents_at_work(site: &Site, host: &str, session: &str) -> bool {
    let shift = site.selected_shift().unwrap_or_default();
    if !shift.is_empty()
        && agents::of(site, &shift)
            .iter()
            .any(|agent| agents::at_work(site, agent))
    {
        return true;
    }
    live_subagents(site, host, session) > 0
}

/// How many subagents of the conversation `session` on `host` are at work: each wrote something
/// within the idle window and has not ended. 0 on a host that keeps no record of them.
#[must_use]
pub fn live_subagents(site: &Site, host: &str, session: &str) -> usize {
    let window = u64::try_from(crate::shift::idle::window(site)).unwrap_or(0) * 60;
    let since = crate::system::clock::now()
        .checked_sub(std::time::Duration::from_secs(window))
        .unwrap_or(std::time::UNIX_EPOCH);
    hosts::adapter(host)
        .zip(turn::transcript(site, session))
        .map_or(0, |(adapter, transcript)| {
            adapter.live_subagents(&transcript, since)
        })
}

/// How many subagents work inside the session that the records of the site's shift, or of its agent,
/// name. None is left in a session whose process is gone.
#[must_use]
pub fn subagents_inside(site: &Site) -> usize {
    let Some(host) = recorded_host(site) else {
        return 0;
    };
    let lease = lease::load(site);
    if session_gone(site, lease.as_ref()) {
        return 0;
    }
    let session = lease
        .map(|lease| lease.session)
        .filter(|session| !session.is_empty())
        .unwrap_or_else(|| session_line(site, 1));
    live_subagents(site, &host, &session)
}

/// Whether a process of the session is on record, in its lease or its own record, and none of them
/// still runs.
fn session_gone(site: &Site, lease: Option<&Lease>) -> bool {
    let (pid, start) = (session_line(site, 3), session_line(site, 4));
    let mut answers = lease
        .map(|lease| (lease.pid.as_str(), lease.start.as_str()))
        .into_iter()
        .chain([(pid.trim(), start.as_str())])
        .filter(|(pid, _)| !pid.is_empty())
        .map(|(pid, start)| site.processes().recorded(pid, start))
        .peekable();
    answers.peek().is_some() && answers.all(|alive| alive == Alive::No)
}

/// The first word of the watchman's last reason.
#[must_use]
pub fn reason_code(site: &Site) -> String {
    site.path("watch-reason")
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|t| {
            t.lines()
                .next()
                .map(|l| l.chars().filter(|c| !c.is_whitespace()).collect())
        })
        .unwrap_or_default()
}

/// Whether the lease's own process is alive.
#[must_use]
pub fn lease_pid_live(lease: &Lease) -> bool {
    !lease.pid.is_empty() && recorded(&lease.pid, &lease.start) == Alive::Yes
}

/// The fence's answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fence {
    /// The prior worker is fenced and no duplicate is live.
    Proceed,
    /// The fence does not permit takeover.
    Refuse,
    /// The fence is missing or unreadable.
    Unavailable,
}

/// What the fence read: its verdict and the facts behind it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reading {
    pub verdict: Fence,
    /// A second live worker beside the one the lease names.
    pub duplicate: bool,
    /// The prior owner can no longer act.
    pub fenced: bool,
    /// A prior worker is still alive.
    pub active: bool,
}

impl Reading {
    /// The reading of a fence that cannot be read.
    #[must_use]
    pub fn unavailable() -> Self {
        Self {
            verdict: Fence::Unavailable,
            duplicate: false,
            fenced: false,
            active: false,
        }
    }

    /// The reading as the handoff-fence JSON document.
    #[must_use]
    pub fn json(&self) -> String {
        let proceed = self.verdict == Fence::Proceed;
        format!(
            "{{\n  \"action\": \"{}\",\n  \"duplicateWorkerRejected\": {},\n  \"kind\": \"handoff-fence\",\n  \"priorOwnerFenced\": {},\n  \"priorWorkerActive\": {},\n  \"schemaVersion\": 1,\n  \"takeoverAllowed\": {proceed},\n  \"twoActiveWorkersAllowed\": false\n}}\n",
            if proceed { "proceed" } else { "refuse" },
            self.duplicate,
            self.fenced,
            self.active
        )
    }
}

/// The worker fence from the lease, the session record and their processes.
#[must_use]
pub fn check(site: &Site) -> Fence {
    read(site).verdict
}

/// The fence, read with the facts behind its verdict.
#[must_use]
pub fn read(site: &Site) -> Reading {
    let ns = site.state().root();
    if !ns.holds_folder() || ns.is_link() {
        return Reading::unavailable();
    }
    let Some(lease) = lease::load(site) else {
        return Reading::unavailable();
    };
    let session = match recorded_session(site) {
        SessionRecord::Unusable => return Reading::unavailable(),
        SessionRecord::Absent => None,
        SessionRecord::Process(pid, start) => Some((pid, start)),
    };
    let (mut fenced, mut active, mut duplicate) = (lease.pid.is_empty(), false, false);
    if !fenced {
        match recorded(&lease.pid, &lease.start) {
            Alive::Yes => active = true,
            Alive::No => fenced = true,
            _ => return Reading::unavailable(),
        }
    }
    if let Some((pid, start)) = session.filter(|(pid, _)| !pid.is_empty()) {
        match recorded(&pid, &start) {
            Alive::Yes => {
                duplicate = !lease.pid.is_empty() && pid != lease.pid;
                active = true;
                fenced = false;
            }
            Alive::No => {}
            _ => return Reading::unavailable(),
        }
    }
    // A conversation whose host tells no process is known by what it did last.
    if !active && matches!(holder(site), Some(Occupant::Seen { .. })) {
        active = true;
        fenced = false;
    }
    let verdict = if !active && !duplicate && fenced {
        Fence::Proceed
    } else {
        Fence::Refuse
    };
    Reading {
        verdict,
        duplicate,
        fenced,
        active,
    }
}

/// What the conversation record tells the fence.
enum SessionRecord {
    /// There is no record.
    Absent,
    /// The record cannot be read, or names an unknown host or no session.
    Unusable,
    /// The recorded process: its pid, empty when none is recorded, and its start.
    Process(String, String),
}

/// The conversation record, read for the fence.
fn recorded_session(site: &Site) -> SessionRecord {
    let record = site.path("session").unwrap_or_default();
    if !record.is_named() {
        return SessionRecord::Absent;
    }
    if !session_present(site) {
        return SessionRecord::Unusable;
    }
    let sid = session_line(site, 1);
    let pid: String = session_line(site, 3)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let start = session_line(site, 4);
    let mut host: String = session_line(site, 5)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if host.is_empty() {
        hosts::legacy_default().clone_into(&mut host);
    }
    if !hosts::known(&host) || sid.is_empty() {
        return SessionRecord::Unusable;
    }
    SessionRecord::Process(pid, start)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A single-shift site with `deadline` written as its deadline file.
    fn with_deadline(name: &str, deadline: &str) -> (std::path::PathBuf, Site) {
        let dir = std::env::temp_dir().join(format!("ns-fence-{name}-{}", std::process::id()));
        if dir.exists() {
            fs::remove_dir_all(&dir).expect("the old fixture is removed");
        }
        fs::create_dir_all(dir.join(nightshift_domain::layout::STATE_FOLDER))
            .expect("the fixture is made");
        let site = Site::open(&dir, None).expect("the site opens");
        let file = site.path("deadline").expect("the layout keeps a deadline");
        fs::create_dir_all(file.parent().expect("the deadline has a folder"))
            .expect("the run folder is made");
        fs::write(&file, deadline).expect("the deadline is written");
        (dir, site)
    }

    #[test]
    fn a_hand_written_local_deadline_ends_the_shift_like_an_epoch_one() {
        for (name, written) in [("epoch", "946684800\n"), ("local", "2000-01-01T00:00:00\n")] {
            let (dir, site) = with_deadline(name, written);
            assert!(deadline_file(&site).is_some(), "{name}: the deadline reads");
            assert!(
                deadline_passed(&site),
                "{name}: a deadline in 2000 has passed"
            );
            fs::remove_dir_all(&dir).expect("the fixture is removed");
        }
        let (dir, site) = with_deadline("unreadable", "next tuesday\n");
        assert_eq!(deadline_file(&site), None);
        assert!(!deadline_passed(&site));
        fs::remove_dir_all(&dir).expect("the fixture is removed");
    }
}
