//! Whether the conversation that has a shift is in a turn. Its process lives on between two turns
//! and nothing happens there until somebody types, so a live process alone works nothing.
//!
//! The stop hook says that a turn ended, and the session-end hook that the conversation did. A turn
//! a person cut off fires neither on every host, so the host's own transcript is asked next, and
//! where there is none a turn that shows no sign of life for a while is over.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::io;
use std::path::PathBuf;

use crate::host::hosts;
use crate::host::open_calls;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::record::records;
use crate::shift::shift_records::{pulse_epoch, session_line};
use crate::system::agent_records;
use crate::system::clock::{epoch_now, seconds_since};
use crate::system::process::{self, Alive};

/// How long a turn nothing tells the end of counts after its last tool call, in seconds: longer than
/// a model thinks before its next one.
const THINKS: i64 = 300;

/// The turn of `session` ended now.
///
/// # Errors
/// The record could not be written.
pub fn ended(site: &Site, session: &str) -> io::Result<()> {
    let Some(file) = site.path("turn-end") else {
        return Ok(());
    };
    crate::system::write::replace(&file, &format!("{} {session}\n", epoch_now()))
}

/// A turn began.
///
/// # Errors
/// The record of the last one's end could not be removed.
pub fn began(site: &Site) -> io::Result<()> {
    match site.path("turn-end") {
        Some(file) if file.is_named() => crate::system::write::drop_path(&file),
        _ => Ok(()),
    }
}

/// When the last turn on record ended, and whose it was.
fn last_end(site: &Site) -> Option<(i64, String)> {
    let file = site.path("turn-end").filter(|f| is_plain_file(f))?;
    let line = records::first_line(&file)?;
    let (at, session) = line.split_once(' ')?;
    Some((at.parse().ok()?, session.to_owned()))
}

/// When the conversation said it was closed for good.
fn closed(site: &Site) -> Option<i64> {
    fs::written_at(&site.path("session-end").filter(|f| is_plain_file(f))?)
}

/// The last sign of `session` at work: its last tool call, or the moment it took the shift when it
/// made none yet, and never ahead of the clock.
fn last_sign(site: &Site) -> i64 {
    let taken = || {
        ["lease", "session"]
            .into_iter()
            .filter_map(|key| fs::written_at(&site.path(key)?))
            .max()
    };
    let at = pulse_epoch(site).or_else(taken).unwrap_or(0);
    epoch_now() - seconds_since(at)
}

/// When the shift's session last showed it was at work: its last tool call, or what it wrote in its
/// transcript since. `None` when it left no sign.
#[must_use]
pub fn last_work(site: &Site) -> Option<i64> {
    let written = transcript(site, &session_line(site, 1))
        .and_then(|t| fs::written_at(agent_records::kept(&t)));
    pulse_epoch(site).max(written).map(|at| at.min(epoch_now()))
}

/// Where the transcript of `session` is: the conversation record says, or, once a stop-work order
/// dropped it, what its tool calls left on record.
#[must_use]
pub fn transcript(site: &Site, session: &str) -> Option<PathBuf> {
    Some(PathBuf::from(session_line(site, 2)))
        .filter(|t| !t.as_os_str().is_empty())
        .or_else(|| crate::host::observed::transcript_of(session))
}

/// Whether `session`, a conversation on `host` that has the shift, is between two turns or closed.
#[must_use]
pub fn over(site: &Site, host: &str, session: &str) -> bool {
    let said = hosts::adapter(host)
        .zip(transcript(site, session))
        .and_then(|(adapter, transcript)| adapter.turn_over(&transcript));
    if said == Some(true) {
        return !open_calls::in_background(site);
    }
    if open_calls::any(site) {
        return false;
    }
    let last = last_sign(site);
    if open_calls::broken_off(site).is_some_and(|at| at >= last) {
        return true;
    }
    let told = last_end(site)
        .filter(|(_, whose)| session.is_empty() || whose == session)
        .map(|(at, _)| at);
    if told.into_iter().chain(closed(site)).any(|at| at >= last) {
        return true;
    }
    epoch_now() >= last + patience(site, said)
}

/// Whether nobody is there to clock the shift out: no background worker of it still runs, and no
/// conversation has it, or the one that does is gone, closed or between two turns.
#[must_use]
pub fn unattended(site: &Site) -> bool {
    let lease = crate::shift::lease::load(site);
    // A worker leaves by itself as its turn ends, and its shift waits for that.
    if lease
        .as_ref()
        .is_some_and(|l| !l.nonce.is_empty() && crate::shift::fence::lease_pid_live(l))
    {
        return false;
    }
    let recorded = session_line(site, 1);
    let (host, session, pid, start) = if recorded.is_empty() {
        lease.map_or_default(|l| (l.host, l.session, l.pid, l.start))
    } else {
        (
            crate::shift::shift_records::session_host(site),
            recorded,
            crate::host::ownership::session_pid(site),
            session_line(site, 4),
        )
    };
    let gone = !pid.is_empty() && process::recorded(&pid, &start) == Alive::No;
    session.is_empty() || gone || over(site, &host, &session)
}

/// How long a silent turn counts as at work, in seconds, when the transcript says `said` of it. One
/// that ends inside a turn counts for as long as a silent session does.
fn patience(site: &Site, said: Option<bool>) -> i64 {
    said.map_or(THINKS, |_| crate::shift::idle::window(site) * 60)
}

/// When `session`, silent from now on, no longer counts as in a turn; `None` while a call of it runs.
#[must_use]
pub fn silent_until(site: &Site, host: &str, session: &str) -> Option<i64> {
    let said = hosts::adapter(host)
        .zip(transcript(site, session))
        .and_then(|(adapter, transcript)| adapter.turn_over(&transcript));
    (!open_calls::any(site)).then(|| last_sign(site) + patience(site, said))
}
