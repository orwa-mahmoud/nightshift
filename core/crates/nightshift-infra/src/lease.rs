//! The lease that fences the process owning a shift's conversation: six lines, the original
//! session, the host, a generation, a revival nonce, the process id and its start time.

use std::fs;

use crate::hosts;
use crate::site::Site;
use crate::state_dir::is_plain_file;

/// A lease that read and checked out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Lease {
    pub session: String,
    pub host: String,
    pub generation: u64,
    pub nonce: String,
    pub pid: String,
    pub start: String,
}

/// The lease of the site's run, when it holds exactly six lines of the expected shape.
#[must_use]
pub fn load(site: &Site) -> Option<Lease> {
    let file = site.path("lease")?;
    if !is_plain_file(&file) {
        return None;
    }
    let text = fs::read_to_string(&file).ok()?;
    let body = text.strip_suffix('\n').unwrap_or(&text);
    let lines: Vec<&str> = body
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();
    let [session, host, generation, nonce, pid, start] = lines.as_slice() else {
        return None;
    };
    if lines.iter().any(|l| l.contains('\r')) || !hosts::known(host) {
        return None;
    }
    let generation: u64 = generation
        .parse()
        .ok()
        .filter(|g| *g > 0 && generation.bytes().all(|b| b.is_ascii_digit()))?;
    let nonce_ok = nonce
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
    let pid_ok = pid.bytes().all(|b| b.is_ascii_digit());
    if !nonce_ok
        || !pid_ok
        || (pid.is_empty() && !start.is_empty())
        || (session.is_empty() && nonce.is_empty())
    {
        return None;
    }
    Some(Lease {
        session: (*session).to_owned(),
        host: (*host).to_owned(),
        generation,
        nonce: (*nonce).to_owned(),
        pid: (*pid).to_owned(),
        start: (*start).to_owned(),
    })
}

/// Why the lease was not changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// The lease exists but does not read, or does not name this worker.
    Invalid,
    /// The lock that guards the lease is busy.
    Busy,
}

fn lock(site: &Site) -> Result<crate::lock::PidLock, Refused> {
    let path = site.path("lease-lock").ok_or(Refused::Busy)?;
    crate::lock::PidLock::acquire(&path, 20).ok_or(Refused::Busy)
}

/// Write the lease while its lock is held, after checking every line is one the reader accepts.
fn write(site: &Site, lease: &Lease) -> Result<(), Refused> {
    let file = site.path("lease").ok_or(Refused::Invalid)?;
    let line_ok = |s: &str| !s.contains(['\n', '\r']);
    let nonce_ok = lease
        .nonce
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
    let valid = line_ok(&lease.session)
        && line_ok(&lease.start)
        && hosts::known(&lease.host)
        && lease.generation > 0
        && nonce_ok
        && lease.pid.bytes().all(|b| b.is_ascii_digit())
        && (!lease.session.is_empty() || !lease.nonce.is_empty())
        && (!lease.pid.is_empty() || lease.start.is_empty());
    if !valid {
        return Err(Refused::Invalid);
    }
    let text = format!(
        "{}\n{}\n{}\n{}\n{}\n{}\n",
        lease.session, lease.host, lease.generation, lease.nonce, lease.pid, lease.start
    );
    crate::write::replace_private(&file, &text).map_err(|_| Refused::Invalid)
}

/// Take the lease for a new worker of `host`: the next generation and a fresh nonce, no process
/// yet. A lease already there keeps its session.
///
/// # Errors
/// The lease does not read, or its lock is busy.
pub fn takeover(site: &Site, session: &str, host: &str) -> Result<(u64, String), Refused> {
    let _held = lock(site)?;
    let file = site.path("lease").ok_or(Refused::Invalid)?;
    let (mut session, mut generation) = (session.to_owned(), 0);
    if fs::symlink_metadata(&file).is_ok() {
        let existing = load(site).ok_or(Refused::Invalid)?;
        if !existing.session.is_empty() {
            session = existing.session;
        }
        generation = existing.generation;
    }
    let generation = generation + 1;
    let nonce = format!(
        "{host}.{generation}.{}.{}.{}",
        std::process::id(),
        crate::ids::random_u64() % 32768,
        crate::ids::random_u64() % 32768
    );
    write(
        site,
        &Lease {
            session,
            host: host.to_owned(),
            generation,
            nonce: nonce.clone(),
            pid: String::new(),
            start: String::new(),
        },
    )?;
    Ok((generation, nonce))
}

/// Attach the worker's process to the lease this worker took.
///
/// # Errors
/// The lease no longer names this worker, or its lock is busy.
pub fn attach_process(
    site: &Site,
    host: &str,
    nonce: &str,
    generation: u64,
    pid: &str,
    start: &str,
) -> Result<(), Refused> {
    let _held = lock(site)?;
    let current = load(site).ok_or(Refused::Invalid)?;
    if nonce.is_empty()
        || current.host != host
        || current.generation != generation
        || current.nonce != nonce
    {
        return Err(Refused::Invalid);
    }
    write(
        site,
        &Lease {
            pid: pid.to_owned(),
            start: start.to_owned(),
            ..current
        },
    )
}
