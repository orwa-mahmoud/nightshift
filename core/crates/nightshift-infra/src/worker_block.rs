//! The block on reviving a shift's worker: a headless worker that moved nothing since its launch
//! is told to park what blocks it, and the marker names that launch by its lease's nonce. The
//! clock-out gate writes it; the gate, the watchman and the owner's next turn take it away again.

use std::fs;

use nightshift_domain::progress::Source;

use crate::lease;
use crate::lock::PidLock;
use crate::progress;
use crate::site::Site;
use crate::state_dir::is_plain_file;

/// How long a change of the block waits for the site lock.
const LOCK_TRIES: u32 = 20;

/// The launch that is blocked; `None` when none is.
#[must_use]
pub fn launch(site: &Site) -> Option<String> {
    let file = site.path("worker-blocked").filter(|f| is_plain_file(f))?;
    let text = fs::read_to_string(file).ok()?;
    Some(text.lines().next().unwrap_or_default().to_owned())
}

/// Block the launch `nonce`.
///
/// # Errors
/// The marker could not be written.
pub fn set(site: &Site, nonce: &str) -> std::io::Result<()> {
    site.path("worker-blocked").map_or(Ok(()), |file| {
        crate::write::marker(&file, &format!("{nonce}\n"))
    })
}

/// Take the block of the launch `nonce` away. Of several callers at once, only the one that took
/// it away is answered `true`.
#[must_use]
pub fn lift(site: &Site, nonce: &str) -> bool {
    if launch(site).as_deref() != Some(nonce) {
        return false;
    }
    let Some(file) = site.path("worker-blocked") else {
        return false;
    };
    match fs::remove_file(&file) {
        Ok(()) => true,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(e) => {
            eprintln!("nightshift: {} was not removed: {e}", file.display());
            false
        }
    }
}

/// The site lock, which orders a watchman that stands down and the turn that brings one back.
#[must_use]
pub fn lock(site: &Site) -> Option<PidLock> {
    PidLock::acquire(&site.path("lock")?, LOCK_TRIES)
}

/// What moved since the launch `nonce`, in words; `None` when nothing is known to have.
#[must_use]
pub fn moved(site: &Site, nonce: &str) -> Option<String> {
    let progress = progress::since_launch(site, nonce, &progress::read(site))?;
    progress.moved().then(|| {
        progress
            .advanced
            .iter()
            .map(Source::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    })
}

/// How the block stands for a watchman.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standing {
    /// No launch is blocked, or the blocked worker still runs and may yet move.
    Clear,
    /// The marker is of an earlier launch than the one that holds the lease.
    Outdated(String),
    /// The shift moved since that launch: what did, in words.
    Moved(String, String),
    /// The blocked worker is gone and nothing moved, but agents of its shift are at work.
    AgentsAtWork(usize),
    /// The blocked worker is gone and nothing moved.
    Blocked(String),
}

/// Look at the block again, with the work as it stands now.
#[must_use]
pub fn standing(site: &Site) -> Standing {
    let Some(nonce) = launch(site) else {
        return Standing::Clear;
    };
    if let Some(l) = lease::load(site).filter(|l| !l.nonce.is_empty()) {
        if l.nonce != nonce {
            return Standing::Outdated(nonce);
        }
        if crate::fence::lease_pid_live(&l) {
            return Standing::Clear;
        }
    }
    if let Some(what) = moved(site, &nonce) {
        return Standing::Moved(nonce, what);
    }
    match crate::waiting::processes_at_work(site) {
        0 => Standing::Blocked(nonce),
        n => Standing::AgentsAtWork(n),
    }
}
