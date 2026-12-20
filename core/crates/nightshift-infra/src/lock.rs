//! A lock that is a folder holding its owner's process id, the same shape an installed earlier
//! release uses: each honours a lock the other holds, and breaks one whose holder is provably gone.

use std::cell::RefCell;
use std::fs;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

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

/// Take the lock at `dir` in one step: a folder that already names this process is moved into its
/// place, which fails while another holder's is there. False when the lock is held. Only the
/// folder is looked at, never a file in it, so a holder can always move it away to release it.
fn claim(dir: &Path) -> std::io::Result<bool> {
    if fs::symlink_metadata(dir).is_ok() {
        return Ok(false);
    }
    let staged = beside(dir);
    fs::create_dir(&staged)?;
    fs::write(staged.join("pid"), std::process::id().to_string())?;
    let taken = fs::rename(&staged, dir).is_ok();
    if !taken {
        crate::write::drop_path(&staged)?;
    }
    Ok(taken)
}

/// Whether a process with this id is running.
#[must_use]
pub fn alive(pid: u32) -> bool {
    crate::process::pid_alive(&pid.to_string()) == crate::process::Alive::Yes
}

/// How long a lock folder may stand without its holder's id: an earlier release makes the folder,
/// then writes the id.
const UNNAMED_FOR: Duration = Duration::from_secs(2);

/// Whether the lock at `dir` names a holder process that is gone, or names none long after it was
/// made: its holder stopped between the two steps. A holder written with a line end, as a shell
/// writes it, names its process the same.
fn holder_gone(dir: &Path) -> bool {
    let holder = fs::read_to_string(dir.join("pid")).unwrap_or_default();
    let holder = holder.trim();
    if holder.is_empty() {
        return fs::symlink_metadata(dir)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|made| made.elapsed().ok())
            .is_some_and(|age| age > UNNAMED_FOR);
    }
    holder.bytes().all(|b| b.is_ascii_digit()) && holder.parse::<u32>().is_ok_and(|pid| !alive(pid))
}

/// Whether a process that still runs holds the lock at `dir`.
#[must_use]
pub fn held(dir: &Path) -> bool {
    fs::symlink_metadata(dir).is_ok() && !holder_gone(dir)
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

/// Remove the lock at `dir`, whose holder is gone. Another process may have done so and claimed
/// the lock since: that live lock is put back.
fn break_stale(dir: &Path) -> std::io::Result<()> {
    let aside = match move_away(dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        moved => moved?,
    };
    if holder_gone(&aside) {
        crate::write::drop_path(&aside)
    } else {
        fs::rename(&aside, dir)
    }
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
            match claim(dir) {
                Ok(true) => return Some(Self::new(dir, false)),
                Ok(false) => {}
                Err(e) => {
                    eprintln!("ns: the lock {} was not taken: {e}", dir.display());
                    return None;
                }
            }
            if holder_gone(dir) {
                if let Err(e) = break_stale(dir) {
                    eprintln!("ns: the stale lock {} was not removed: {e}", dir.display());
                }
                continue;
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
    use super::{claim, PidLock};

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
                        if !claim(&dir).unwrap() {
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
}
