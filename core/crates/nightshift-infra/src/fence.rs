//! Who may take a shift over: a paused site, a paused shift whose deadline has passed, and the
//! worker fence read from the lease, the session record and their processes. Nothing a model
//! wrote is consulted.

use std::fs;

use crate::lease::{self, Lease};
use crate::process::{recorded, Alive};
use crate::shift_records::{session_line, session_present};
use crate::site::Site;
use crate::state_dir::is_plain_file;
use crate::{clock, hosts};

fn plain(site: &Site, key: &str) -> bool {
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
    crate::deadline::in_file(site)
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
    /// The agent a person talks to, by its process.
    Conversation(String),
    /// A conversation of `host` whose process is not on record, seen at work at `at`.
    Seen { host: String, at: i64 },
}

/// Who works the site's shift now; `None` when nobody is known to. The recorded processes decide.
/// Without one, a conversation counts while its last tool call is within the idle window and came
/// after any pause of the shift, since one that was told to leave ends its turn.
#[must_use]
pub fn occupant(site: &Site) -> Option<Occupant> {
    if !site.is_live() {
        return None;
    }
    let lease = lease::load(site);
    if let Some(l) = lease.as_ref().filter(|l| lease_pid_live(l)) {
        return Some(if l.nonce.is_empty() {
            Occupant::Conversation(l.pid.clone())
        } else {
            Occupant::Worker(l.pid.clone())
        });
    }
    let pid: String = session_line(site, 3)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if !pid.is_empty() {
        let alive = recorded(&pid, &session_line(site, 4)) == Alive::Yes;
        return alive.then_some(Occupant::Conversation(pid));
    }
    // A worker that is gone, or one that never got its process, is no conversation.
    let worker = |l: &Lease| !l.pid.is_empty() || !l.nonce.is_empty();
    if lease.as_ref().is_some_and(worker) || (lease.is_none() && !session_present(site)) {
        return None;
    }
    let at = crate::shift_records::pulse_epoch(site)?;
    let history = crate::shift_history::read(site);
    let host = lease.map_or_else(|| crate::shift_records::session_host(site), |l| l.host);
    (clock::epoch_now() - at < crate::idle::window(site) * 60
        && history.open().is_none_or(|pause| at > pause.from))
    .then_some(Occupant::Seen { host, at })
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
    if !ns.is_dir() || fs::symlink_metadata(ns).is_ok_and(|m| m.file_type().is_symlink()) {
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
    if fs::symlink_metadata(&record).is_err() {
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
