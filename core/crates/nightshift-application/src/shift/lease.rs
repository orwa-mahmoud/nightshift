//! The lease that fences the process owning a shift's conversation: six lines, the original
//! session, the host, a generation, a revival nonce, the process id and its start time.

use crate::system::fs;
use crate::system::fs::OnDisk as _;

use crate::host::hosts;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;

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

/// The lease of the site's shift, when it holds exactly six lines of the expected shape.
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
        .map(nightshift_domain::line_ends::bare)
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
    /// No lease is on disk: nothing holds the shift.
    Absent,
    /// The lease exists but does not read, or does not name this worker.
    Invalid,
    /// The lock that guards the lease is busy.
    Busy,
}

/// The lease on disk; `Absent` when there is none, `Invalid` when it does not read.
fn current(site: &Site) -> Result<Lease, Refused> {
    let file = site.path("lease").ok_or(Refused::Invalid)?;
    let gone =
        || fs::symlink_metadata(&file).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound);
    if gone() {
        return Err(Refused::Absent);
    }
    // A worker that ends its shift removes the lease; one gone while it was read is gone.
    load(site).ok_or_else(|| {
        if gone() {
            Refused::Absent
        } else {
            Refused::Invalid
        }
    })
}

fn lock(site: &Site) -> Result<crate::system::lock::PidLock, Refused> {
    let path = site.path("lease-lock").ok_or(Refused::Busy)?;
    crate::system::lock::PidLock::acquire(&path, 20).ok_or(Refused::Busy)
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
    crate::system::write::replace_private(&file, &text).map_err(|_| Refused::Invalid)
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
    if file.is_named() {
        let existing = load(site).ok_or(Refused::Invalid)?;
        if !existing.session.is_empty() {
            session = existing.session;
        }
        generation = existing.generation;
    }
    let generation = generation + 1;
    let nonce = format!(
        "{host}.{generation}.{}.{}.{}",
        crate::system::env::process_id(),
        crate::record::ids::random_u64() % 32768,
        crate::record::ids::random_u64() % 32768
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
    let current = current(site)?;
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

/// Whether a process may act for the shift under the lease.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Allows {
    /// It holds the lease, or took it back from a provably dead holder.
    Yes,
    /// Another process holds it, or the evidence does not let this one take it.
    No,
    /// There is no lease that reads.
    Missing,
}

impl Allows {
    /// [`Allows::Yes`] when `ok`, else [`Allows::No`].
    fn when(ok: bool) -> Self {
        if ok {
            Self::Yes
        } else {
            Self::No
        }
    }
}

/// The process evidence a hook carries: the conversation, its host, its ancestor process and that
/// process's start time, and the revival nonce and generation a watchman handed it.
#[derive(Debug, Clone, Default)]
pub struct Claimant<'a> {
    pub session: &'a str,
    pub host: &'a str,
    pub pid: &'a str,
    pub start: &'a str,
    pub nonce: &'a str,
    pub generation: &'a str,
}

/// Whether `who` may act under the lease. A revival is allowed by its nonce and generation alone.
/// The original conversation is allowed while its process holds the lease, and takes the lease
/// back at the next generation when the recorded process is provably dead.
#[must_use]
pub fn allows(site: &Site, who: &Claimant<'_>) -> Allows {
    let Some(lease) = load(site) else {
        return Allows::Missing;
    };
    if lease.host != who.host {
        return Allows::No;
    }
    if !lease.nonce.is_empty() {
        return Allows::when(
            who.nonce == lease.nonce && who.generation == lease.generation.to_string(),
        );
    }
    if lease.session != who.session || !who.nonce.is_empty() || !who.generation.is_empty() {
        return Allows::No;
    }
    // A host that cannot vouch for an interactive process records no pid.
    if lease.pid.is_empty() {
        return Allows::Yes;
    }
    let recorded = crate::system::process::recorded(&lease.pid, &lease.start);
    if !who.pid.is_empty() && who.pid == lease.pid {
        return Allows::when(recorded == crate::system::process::Alive::Yes);
    }
    if who.pid.is_empty() || recorded != crate::system::process::Alive::No {
        return Allows::No;
    }
    Allows::when(reclaim_interactive(site, who, lease.generation).is_ok())
}

/// Take the lease back for the original conversation's new process when the recorded one is
/// provably dead and no revival holds it.
///
/// # Errors
/// The lease changed meanwhile, its holder is not provably dead, or its lock is busy.
pub fn reclaim_interactive(
    site: &Site,
    who: &Claimant<'_>,
    old_generation: u64,
) -> Result<(), Refused> {
    if who.pid.is_empty() {
        return Err(Refused::Invalid);
    }
    let _held = lock(site)?;
    let current = load(site).ok_or(Refused::Invalid)?;
    if current.session != who.session
        || current.host != who.host
        || current.generation != old_generation
        || !current.nonce.is_empty()
        || crate::system::process::recorded(&current.pid, &current.start)
            != crate::system::process::Alive::No
    {
        return Err(Refused::Invalid);
    }
    write(
        site,
        &Lease {
            session: who.session.to_owned(),
            host: who.host.to_owned(),
            generation: current.generation + 1,
            nonce: String::new(),
            pid: who.pid.to_owned(),
            start: who.start.to_owned(),
        },
    )
}

/// Take back a lease whose recovery holder is gone, for the conversation the record names: the
/// revival's process is provably dead, or the lease names the caller's own process. Logs the
/// generation it moved from and to.
///
/// # Errors
/// No session, a lease that is not a live revival's for this host, a holder not provably dead,
/// or a busy lock.
pub fn reclaim_recorded(site: &Site, who: &Claimant<'_>) -> Result<(), Refused> {
    if who.session.is_empty() {
        return Err(Refused::Invalid);
    }
    let held = lock(site)?;
    let current = load(site).ok_or(Refused::Invalid)?;
    if current.host != who.host || current.nonce.is_empty() || current.pid.is_empty() {
        return Err(Refused::Invalid);
    }
    let is_own = current.start == who.start
        || crate::system::process::recorded(&current.pid, &current.start)
            == crate::system::process::Alive::Yes;
    let why = if !who.pid.is_empty() && current.pid == who.pid && is_own {
        "from a recovery lease that named its own process"
    } else if crate::system::process::recorded(&current.pid, &current.start)
        == crate::system::process::Alive::No
    {
        "after a dead recovery attempt"
    } else {
        return Err(Refused::Invalid);
    };
    let reclaimed = current.generation + 1;
    write(
        site,
        &Lease {
            session: who.session.to_owned(),
            host: who.host.to_owned(),
            generation: reclaimed,
            nonce: String::new(),
            pid: who.pid.to_owned(),
            start: who.start.to_owned(),
        },
    )?;
    drop(held);
    crate::shift::shift_log::append(
        site,
        &format!(
            "lease reclaimed by the recorded conversation {why} (generation {} → {reclaimed})",
            current.generation
        ),
    )
    .map_err(|_| Refused::Invalid)
}

/// Claim generation 1 for the first conversation of a shift. A lease already there is left as
/// it is and answers whether it reads.
///
/// # Errors
/// No session, a lease there that does not read, a write that failed, or a busy lock.
pub fn claim_initial(site: &Site, who: &Claimant<'_>) -> Result<(), Refused> {
    if who.session.is_empty() {
        return Err(Refused::Invalid);
    }
    let _held = lock(site)?;
    let file = site.path("lease").ok_or(Refused::Invalid)?;
    if file.is_named() {
        return load(site).map(|_| ()).ok_or(Refused::Invalid);
    }
    write(site, &first(who))
}

/// Fill an empty session scope on a revival's lease, for the conversation the revival started.
///
/// # Errors
/// The lease no longer names this revival, a write that failed, or a busy lock.
pub fn rebind_session(site: &Site, who: &Claimant<'_>) -> Result<(), Refused> {
    if who.session.is_empty() {
        return Err(Refused::Invalid);
    }
    let _held = lock(site)?;
    let current = load(site).ok_or(Refused::Invalid)?;
    if who.nonce.is_empty()
        || current.host != who.host
        || current.generation.to_string() != who.generation
        || current.nonce != who.nonce
    {
        return Err(Refused::Invalid);
    }
    let session = if current.session.is_empty() {
        who.session.to_owned()
    } else {
        current.session.clone()
    };
    write(site, &Lease { session, ..current })
}

/// The first lease of a shift, held by `who`.
fn first(who: &Claimant<'_>) -> Lease {
    Lease {
        session: who.session.to_owned(),
        host: who.host.to_owned(),
        generation: 1,
        nonce: String::new(),
        pid: who.pid.to_owned(),
        start: who.start.to_owned(),
    }
}

/// Take over a lease another host's hooks wrote for this same conversation (Cursor IDE also runs
/// the Claude marketplace hooks), at generation 1 under this host's name.
///
/// # Errors
/// The lease could not be written, or its lock is busy.
pub fn adopt(site: &Site, who: &Claimant<'_>) -> Result<(), Refused> {
    let _held = lock(site)?;
    write(site, &first(who))
}

/// Remove the lease, under its lock: the shift has ended and nothing owns it.
///
/// # Errors
/// The lease could not be removed, or its lock is busy.
pub fn release(site: &Site) -> Result<(), Refused> {
    let _held = lock(site)?;
    match site.path("lease") {
        Some(file) if file.is_named() => fs::remove_file(&file).map_err(|_| Refused::Invalid),
        _ => Ok(()),
    }
}

/// Rewrite the lease under its lock with what `next` makes of the current one; `next` answering
/// `None` leaves it as it is and refuses.
///
/// # Errors
/// No lease is on disk, it does not read, `next` refused, the write failed, or the lock is busy.
pub fn rewrite(site: &Site, next: impl FnOnce(&Lease) -> Option<Lease>) -> Result<(), Refused> {
    let _held = lock(site)?;
    let current = current(site)?;
    let lease = next(&current).ok_or(Refused::Invalid)?;
    if lease == current {
        return Ok(());
    }
    write(site, &lease)
}

/// Name the conversation `session` in the lease, for it to go on where it is open: at the next
/// generation, with no nonce and no process. One that names it already stays as it is.
///
/// # Errors
/// No lease is on disk, it does not read, a revival at work holds it, or it was not written.
pub fn give_to(site: &Site, session: &str) -> Result<(), Refused> {
    rewrite(site, |now| {
        let is_free = now.pid.is_empty()
            || crate::system::process::recorded(&now.pid, &now.start)
                == crate::system::process::Alive::No;
        if !is_free {
            return None;
        }
        if now.nonce.is_empty() && now.session == session {
            return Some(now.clone());
        }
        Some(Lease {
            session: session.to_owned(),
            host: now.host.clone(),
            generation: now.generation + 1,
            ..Lease::default()
        })
    })
}

/// Turn a dead revival's lease back to the recorded conversation at the next generation. A holder
/// that is not provably dead keeps it; a lease with no conversation to name is removed.
///
/// # Errors
/// No lease is on disk, it does not read, its holder is not provably dead, a write failed, or the
/// lock is busy.
pub fn restore_interactive(site: &Site) -> Result<(), Refused> {
    restore_to(site, "", None, |current| {
        current.pid.is_empty()
            || crate::system::process::recorded(&current.pid, &current.start)
                == crate::system::process::Alive::No
    })
}

/// Give a revival's lease back to `session` (the lease's own when empty) at the next generation,
/// naming `process` (pid, start) when the conversation's process is alive. A lease with no
/// conversation to name fences nobody and is removed, and an interactive lease is left as it is.
/// `holder` decides whether this lease is the one to give back.
///
/// # Errors
/// No lease is on disk, it does not read, `holder` refused it, a write failed, or the lock is busy.
pub fn restore_to(
    site: &Site,
    session: &str,
    process: Option<(&str, &str)>,
    holder: impl FnOnce(&Lease) -> bool,
) -> Result<(), Refused> {
    let _held = lock(site)?;
    let current = current(site)?;
    // An interactive lease was never taken: there is nothing to give back.
    if current.nonce.is_empty() {
        return Ok(());
    }
    if !holder(&current) {
        return Err(Refused::Invalid);
    }
    let session = if session.is_empty() {
        current.session.clone()
    } else {
        session.to_owned()
    };
    if session.is_empty() {
        let file = site.path("lease").ok_or(Refused::Invalid)?;
        return fs::remove_file(file).map_err(|_| Refused::Invalid);
    }
    let (pid, start) = process.unwrap_or(("", ""));
    let next = Lease {
        session,
        generation: current.generation + 1,
        nonce: String::new(),
        pid: pid.to_owned(),
        start: start.to_owned(),
        ..current.clone()
    };
    if next == current {
        return Ok(());
    }
    write(site, &next)
}

/// Say on stderr that `what` did not happen to the lease, unless there was no lease to change.
pub fn report(what: &str, result: Result<(), Refused>) {
    match result {
        Ok(()) | Err(Refused::Absent) => {}
        Err(e) => eprintln!("nightshift: the lease was not {what}: {e:?}"),
    }
}
