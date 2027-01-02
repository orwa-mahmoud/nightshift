//! One holder at a time, across every process of the computer.

use std::path::Path;
use std::time::Duration;

use nightshift_domain::ports::locks::{Held, Names};
use nightshift_domain::ports::processes::Alive;

use super::{clock, fs, ports, process};

/// How often a busy lock is tried by what must not keep an agent waiting: about four seconds.
pub const SHORT_WAIT: u32 = 20;

/// How often a busy lock is tried by a command a person or an agent asked for: about ten seconds.
pub const LONG_WAIT: u32 = 50;

/// How often a busy lock is tried by what files a shift: about ten minutes. Another filing holds the
/// lock for as long as it moves a shift's records, and this one waits its turn. A holder that is gone
/// keeps nobody waiting.
pub const FILING_WAIT: u32 = 3_000;

/// How long a look at a busy lock waits before the next.
const LOOK_AGAIN: Duration = Duration::from_millis(200);

/// A held lock, released when dropped. Taking a lock the same thread already holds answers at once
/// and releases nothing: the outer holder still owns it.
pub struct PidLock {
    _held: Box<dyn Held>,
}

impl PidLock {
    /// Claim the lock at `dir`, breaking one whose holder is gone; each of `tries` waits 0.2s. The
    /// folder it goes in is made when it is not there.
    #[must_use]
    pub fn acquire(dir: &Path, tries: u32) -> Option<Self> {
        make_folder_of(dir)?;
        Self::take(dir, tries, Names::Process)
    }

    /// The same for a lock in a folder that can be moved away meanwhile, which is never made again:
    /// None once it is gone.
    #[must_use]
    pub fn acquire_where_kept(dir: &Path, tries: u32) -> Option<Self> {
        Self::take(dir, tries, Names::Process)
    }

    /// The same for a lock that can be held for minutes, whose holder is known by its process id
    /// and that process's start together.
    #[must_use]
    pub fn acquire_for_long(dir: &Path, tries: u32) -> Option<Self> {
        make_folder_of(dir)?;
        Self::take(dir, tries, Names::ProcessAndStart)
    }

    fn take(dir: &Path, tries: u32, names: Names) -> Option<Self> {
        let held = ports().locks.take(dir, tries, names)?;
        Some(Self { _held: held })
    }
}

/// Make the folder the lock at `dir` goes in; `None` when it cannot be made, which is told.
fn make_folder_of(dir: &Path) -> Option<()> {
    let folder = dir.parent()?;
    if let Err(e) = fs::create_dir_all(folder) {
        eprintln!(
            "ns: the lock folder {} was not created: {e}",
            folder.display()
        );
        return None;
    }
    Some(())
}

/// Whether a process that still runs holds the lock at `dir`.
#[must_use]
pub fn held(dir: &Path) -> bool {
    ports().locks.held(dir)
}

/// Whether the lock at `dir` is still held after `tries` looks, each 0.2s after the last: a command
/// that only writes a record lets go sooner.
#[must_use]
pub fn stays_held(dir: &Path, tries: u32) -> bool {
    (0..tries).all(|_| {
        let busy = held(dir);
        if busy {
            clock::sleep(LOOK_AGAIN);
        }
        busy
    })
}

/// Whether a process with this id is running.
#[must_use]
pub fn alive(pid: u32) -> bool {
    process::pid_alive(&pid.to_string()) == Alive::Yes
}
