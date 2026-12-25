//! A lock that is a folder holding its owner's process id, the same shape an installed earlier
//! release uses: each honours a lock the other holds, and breaks one whose holder is provably gone.
//! A process id alone does not name a holder for ever: the system gives it to another program once
//! the holder is gone. So a process that started after the lock was made never took it, and a lock
//! that can stand for minutes names its holder's start beside the id.

use std::cell::RefCell;
use std::fs;
use std::io::Read as _;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

/// How often a busy lock is tried by what must not keep an agent waiting: about four seconds.
pub const SHORT_WAIT: u32 = 20;

/// How often a busy lock is tried by a command a person or an agent asked for: about ten seconds.
pub const LONG_WAIT: u32 = 50;

/// How often moving a lock away is tried while Windows refuses it, 5ms apart: a folder cannot be
/// moved while a file in it is open, and a waiting process reads the holder's id now and then.
const MOVE_TRIES: u32 = 400;

thread_local! {
    /// The locks this thread holds, so work done under a lock can call what takes the same one.
    static HELD: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
}

/// A held lock, released when dropped. Taking a lock the same thread already holds answers at once
/// and releases nothing: the outer holder still owns it.
pub struct PidLock {
    dir: PathBuf,
    nested: bool,
    /// The lock belongs to the thread that took it, so it never moves to another.
    on_this_thread: PhantomData<*const ()>,
}

/// A folder name beside the lock at `dir` that no other claim or release uses.
fn beside(dir: &Path) -> PathBuf {
    static NAMED: AtomicU32 = AtomicU32::new(0);
    let mut name = dir.file_name().unwrap_or_default().to_owned();
    name.push(format!(
        ".{}-{}",
        std::process::id(),
        NAMED.fetch_add(1, Ordering::Relaxed)
    ));
    dir.with_file_name(name)
}

/// What a lock names its holder by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Names {
    /// Its process id, as every release reads it.
    Process,
    /// Its process id and, in a file of its own, when that process started.
    ProcessAndStart,
}

/// The file that holds the holder's process id.
const PID: &str = "pid";

/// The file that holds when the holder's process started.
const START: &str = "start";

/// Take the lock at `dir` in one step: a folder that already names this process is moved into its
/// place, which fails while another holder's is there. False when the lock is held. Only the
/// folder is looked at, never a file in it, so a holder can always move it away to release it.
fn claim(dir: &Path, names: Names) -> std::io::Result<bool> {
    if fs::symlink_metadata(dir).is_ok() {
        return Ok(false);
    }
    let staged = beside(dir);
    fs::create_dir(&staged)?;
    let written = name_holder(&staged, names);
    let taken = written.is_ok() && fs::rename(&staged, dir).is_ok();
    if !taken {
        crate::write::drop_path(&staged)?;
    }
    written.map(|()| taken)
}

/// Write in the lock folder `staged` that this process holds it.
fn name_holder(staged: &Path, names: Names) -> std::io::Result<()> {
    let pid = std::process::id().to_string();
    fs::write(staged.join(PID), &pid)?;
    if names == Names::ProcessAndStart {
        fs::write(staged.join(START), crate::process::start_time(&pid))?;
    }
    Ok(())
}

/// Whether a process with this id is running.
#[must_use]
pub fn alive(pid: u32) -> bool {
    crate::process::pid_alive(&pid.to_string()) == crate::process::Alive::Yes
}

/// How long a lock folder may stand without its holder's id: an earlier release makes the folder,
/// then writes the id.
const UNNAMED_FOR: Duration = Duration::from_secs(2);

/// How much later than the lock its holder's start can read: both are whole seconds, of two clocks.
const START_SLACK: i64 = 3;

/// Whether `holder`, the id read from the lock at `dir`, is of a process that is gone, or is empty
/// long after the lock was made: its holder stopped between the two steps. A holder written with a
/// line end, as a shell writes it, names its process the same. With [`Names::ProcessAndStart`], one
/// that names no start was not made by a holder of this lock.
fn gone(dir: &Path, holder: &str, names: Names) -> bool {
    use crate::process::Alive;
    let holder = holder.trim();
    let made = fs::symlink_metadata(dir).and_then(|m| m.modified()).ok();
    if holder.is_empty() {
        return made
            .and_then(|made| made.elapsed().ok())
            .is_some_and(|age| age > UNNAMED_FOR);
    }
    match crate::process::pid_alive(holder) {
        Alive::No => return true,
        Alive::Yes => {}
        Alive::Invalid | Alive::Unknown => return false,
    }
    if names == Names::ProcessAndStart {
        return fs::read_to_string(dir.join(START)).map_or(true, |start| {
            crate::process::recorded(holder, start.trim()) == Alive::No
        });
    }
    let made = made
        .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
        .and_then(|at| i64::try_from(at.as_secs()).ok());
    made.zip(crate::process::started(holder))
        .is_some_and(|(made, started)| started > made + START_SLACK)
}

/// As [`gone`], for the holder the lock at `dir` names now.
fn holder_gone(dir: &Path, names: Names) -> bool {
    gone(
        dir,
        &fs::read_to_string(dir.join(PID)).unwrap_or_default(),
        names,
    )
}

/// Whether a process that still runs holds the lock at `dir`.
#[must_use]
pub fn held(dir: &Path) -> bool {
    fs::symlink_metadata(dir).is_ok() && !holder_gone(dir, Names::Process)
}

/// Move the lock at `dir` away in one step, so no other process can claim it half removed. Gives
/// the folder it is now in.
fn move_away(dir: &Path) -> std::io::Result<PathBuf> {
    let aside = beside(dir);
    let mut tries = 0;
    loop {
        tries += 1;
        match fs::rename(dir, &aside) {
            Ok(()) => return Ok(aside),
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied && tries < MOVE_TRIES => {
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(e) => return Err(e),
        }
    }
}

/// `done`, with what is not there taken as removed.
fn removed(done: std::io::Result<()>) -> std::io::Result<()> {
    match done {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Remove the folder of a lock that holds nothing. False when it holds a new holder's id.
fn drop_empty(dir: &Path) -> std::io::Result<bool> {
    match fs::remove_dir(dir) {
        Err(e) if e.kind() == std::io::ErrorKind::DirectoryNotEmpty => Ok(false),
        done => removed(done).map(|()| true),
    }
}

/// Remove the lock at `dir` if its holder is gone; false when it is not, or when another process
/// is removing it. The holder a process saw may have released the lock since, and another may have
/// taken it, so the holder is read again under the system's own lock on the file that names it,
/// which one process holds at a time and which ends with that process. A holder that is gone
/// releases nothing, so the lock stays the one that was read until it is removed.
fn break_stale(dir: &Path, names: Names) -> std::io::Result<bool> {
    let pid = dir.join(PID);
    let mut record = match fs::OpenOptions::new().read(true).write(true).open(&pid) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return drop_empty(dir),
        opened => opened?,
    };
    match record.try_lock() {
        Err(fs::TryLockError::WouldBlock) => return Ok(false),
        // A file system that keeps no such locks: the second look alone decides.
        Err(fs::TryLockError::Error(e)) if e.kind() == std::io::ErrorKind::Unsupported => {}
        locked => locked?,
    }
    let mut holder = String::new();
    record.read_to_string(&mut holder)?;
    if !gone(dir, &holder, names) {
        return Ok(false);
    }
    let read = record.metadata()?.modified()?;
    match fs::metadata(&pid).and_then(|m| m.modified()) {
        Ok(stands) if stands == read => {}
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
        _ => return Ok(false),
    }
    removed(fs::remove_file(dir.join(START)))?;
    removed(fs::remove_file(&pid))?;
    drop(record);
    drop_empty(dir)
}

impl PidLock {
    fn new(dir: &Path, nested: bool) -> Self {
        if !nested {
            HELD.with_borrow_mut(|held| held.push(dir.to_path_buf()));
        }
        Self {
            dir: dir.to_path_buf(),
            nested,
            on_this_thread: PhantomData,
        }
    }

    /// Claim the lock at `dir`, breaking one whose holder is gone; each of `tries` waits 0.2s.
    #[must_use]
    pub fn acquire(dir: &Path, tries: u32) -> Option<Self> {
        Self::take(dir, tries, Names::Process)
    }

    /// The same for a lock that can be held for minutes, whose holder is known by its process id
    /// and that process's start together.
    #[must_use]
    pub fn acquire_for_long(dir: &Path, tries: u32) -> Option<Self> {
        Self::take(dir, tries, Names::ProcessAndStart)
    }

    fn take(dir: &Path, tries: u32, names: Names) -> Option<Self> {
        if HELD.with_borrow(|held| held.iter().any(|h| h == dir)) {
            return Some(Self::new(dir, true));
        }
        if let Some(parent) = dir.parent() {
            if let Err(e) = fs::create_dir_all(parent) {
                eprintln!(
                    "ns: the lock folder {} was not created: {e}",
                    parent.display()
                );
                return None;
            }
        }
        let mut n = 0;
        while n < tries {
            n += 1;
            match claim(dir, names) {
                Ok(true) => return Some(Self::new(dir, false)),
                Ok(false) => {}
                Err(e) => {
                    eprintln!(
                        "ns: the lock {} could not be written, though no process holds it: {e}",
                        dir.display()
                    );
                    return None;
                }
            }
            if holder_gone(dir, names) {
                match break_stale(dir, names) {
                    Ok(true) => continue,
                    Ok(false) => {}
                    Err(e) => {
                        eprintln!("ns: the stale lock {} was not removed: {e}", dir.display());
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        None
    }
}

impl Drop for PidLock {
    fn drop(&mut self) {
        if self.nested {
            return;
        }
        HELD.with_borrow_mut(|held| held.retain(|h| *h != self.dir));
        // A lock left behind names a holder that may live on, and nobody could take it again: one
        // that cannot be moved away is removed where it is. Once it is moved, its old path may
        // already be a new holder's, so only the moved copy is removed.
        let released = match move_away(&self.dir) {
            Ok(aside) => crate::write::drop_path(&aside),
            Err(moving) => crate::write::drop_path(&self.dir).map_err(|_| moving),
        };
        if let Err(e) = released {
            eprintln!("ns: the lock {} was not released: {e}", self.dir.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{break_stale, claim, Names, PidLock};

    #[test]
    fn a_lock_whose_holder_is_gone_is_broken_whatever_line_end_its_holder_wrote() {
        let dir = std::env::temp_dir().join(format!("ns-lock-stale-{}", std::process::id()));
        for written in ["999999", "999999\n", "999999\r\n"] {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("pid"), written).unwrap();
            let held = PidLock::acquire(&dir, 2);
            assert!(
                held.is_some(),
                "a stale lock written as {written:?} was not broken"
            );
            drop(held);
            assert!(!dir.exists());
        }
    }

    /// A program that runs for a while, ended when dropped.
    struct Other(std::process::Child);

    impl Other {
        fn new() -> Self {
            let mut command = if cfg!(windows) {
                let mut waits = std::process::Command::new("ping");
                waits.args(["-n", "60", "127.0.0.1"]);
                waits
            } else {
                let mut waits = std::process::Command::new("sleep");
                waits.arg("60");
                waits
            };
            Self(command.stdout(std::process::Stdio::null()).spawn().unwrap())
        }
    }

    impl Drop for Other {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    #[test]
    fn a_lock_whose_holders_id_went_to_another_program_is_broken() {
        let dir = std::env::temp_dir().join(format!("ns-lock-reused-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::thread::sleep(std::time::Duration::from_secs(5));
        let other = Other::new();
        let made = std::fs::symlink_metadata(&dir).unwrap().modified().unwrap();
        std::fs::write(dir.join("pid"), other.0.id().to_string()).unwrap();
        // The lock stands as it did before the id was given again.
        let mut folder = std::fs::OpenOptions::new();
        folder.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt as _;
            // The right to set its times, and the flag that opens a folder at all.
            folder.access_mode(0x100).custom_flags(0x0200_0000);
        }
        folder.open(&dir).unwrap().set_modified(made).unwrap();
        assert!(PidLock::acquire(&dir, 2).is_some());

        // The holder of a lock held for long names its start, so one that names none is nobody's.
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("pid"), other.0.id().to_string()).unwrap();
        assert!(
            PidLock::acquire(&dir, 1).is_none(),
            "it may hold a short one"
        );
        let held = PidLock::acquire_for_long(&dir, 2);
        assert!(held.is_some());
        let waits = std::thread::scope(|s| {
            s.spawn(|| PidLock::acquire_for_long(&dir, 1).is_some())
                .join()
                .unwrap()
        });
        assert!(!waits, "this process holds it");
        drop(held);
        assert!(!dir.exists());
    }

    #[test]
    fn a_lock_folder_left_without_its_holder_is_taken_once_it_has_stood_a_moment() {
        let dir = std::env::temp_dir().join(format!("ns-lock-unnamed-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(
            PidLock::acquire(&dir, 1).is_none(),
            "its holder may be writing its id"
        );
        std::thread::sleep(super::UNNAMED_FOR + std::time::Duration::from_millis(300));
        let held = PidLock::acquire(&dir, 2);
        assert!(
            held.is_some(),
            "a folder that never got its holder's id was not broken"
        );
        drop(held);
        assert!(!dir.exists());
    }

    #[test]
    fn the_thread_that_holds_a_lock_takes_it_again_and_every_other_waits_for_it() {
        let dir = std::env::temp_dir().join(format!("ns-lock-nested-{}", std::process::id()));
        let elsewhere = || {
            let dir = dir.clone();
            std::thread::spawn(move || PidLock::acquire(&dir, 1).is_some())
                .join()
                .unwrap()
        };
        let outer = PidLock::acquire(&dir, 1);
        assert!(outer.is_some());
        let inner = PidLock::acquire(&dir, 1);
        assert!(inner.is_some());
        assert!(!elsewhere());
        drop(inner);
        assert!(
            !elsewhere(),
            "the inner holder released the outer one's lock"
        );
        drop(outer);
        assert!(elsewhere());
    }

    #[test]
    fn a_lock_passed_on_quickly_is_held_by_one_at_a_time() {
        use std::sync::atomic::{AtomicU32, Ordering};
        let dir = std::env::temp_dir().join(format!("ns-lock-busy-{}", std::process::id()));
        let holders = AtomicU32::new(0);
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    let mut turns = 0;
                    while turns < 40 {
                        // Asked for again at once, without the wait between an ordinary caller's tries.
                        if !claim(&dir, Names::Process).unwrap() {
                            continue;
                        }
                        let held = PidLock::new(&dir, false);
                        assert_eq!(holders.fetch_add(1, Ordering::SeqCst), 0);
                        std::thread::yield_now();
                        holders.fetch_sub(1, Ordering::SeqCst);
                        drop(held);
                        turns += 1;
                    }
                });
            }
        });
        assert!(!dir.exists());
    }

    /// A holder can release its lock and end between the moment another process reads its id and
    /// the moment it judges that id gone. By then the lock may be a new holder's.
    #[test]
    fn a_lock_taken_since_its_last_holder_was_judged_gone_stays_with_its_new_holder() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let dir = std::env::temp_dir().join(format!("ns-lock-passed-{}", std::process::id()));
        let held = PidLock::acquire(&dir, 1);
        assert!(held.is_some());
        let over = AtomicBool::new(false);
        let taken = std::thread::scope(|scope| {
            let another = scope.spawn(|| {
                while !over.load(Ordering::SeqCst) {
                    if claim(&dir, Names::Process).unwrap() {
                        return true;
                    }
                }
                false
            });
            for _ in 0..25 {
                break_stale(&dir, Names::Process).unwrap();
            }
            over.store(true, Ordering::SeqCst);
            another.join().unwrap()
        });
        assert!(!taken, "two processes held the lock at once");
        drop(held);
        assert!(!dir.exists());
    }
}
