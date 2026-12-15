//! A lock that is a folder holding its owner's process id, the same shape an installed earlier
//! release uses: each honours a lock the other holds, and breaks one whose holder is provably gone.

use std::cell::RefCell;
use std::fs;
use std::io::Write as _;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::time::Duration;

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

fn claim(dir: &Path) -> bool {
    if fs::create_dir_all(dir).is_err() {
        return false;
    }
    let Ok(mut file) = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dir.join("pid"))
    else {
        return false;
    };
    file.write_all(std::process::id().to_string().as_bytes())
        .is_ok()
}

/// Whether a process with this id is running.
#[must_use]
pub fn alive(pid: u32) -> bool {
    crate::process::pid_alive(&pid.to_string()) == crate::process::Alive::Yes
}

/// Whether the lock at `dir` names a holder process that is gone. A holder written with a line
/// end, as a shell writes it, names its process the same.
fn holder_gone(dir: &Path) -> bool {
    let holder = fs::read_to_string(dir.join("pid")).unwrap_or_default();
    let holder = holder.trim();
    !holder.is_empty()
        && holder.bytes().all(|b| b.is_ascii_digit())
        && holder.parse::<u32>().is_ok_and(|pid| !alive(pid))
}

impl PidLock {
    /// Claim the lock at `dir`, breaking one whose holder is gone; each of `tries` waits 0.2s.
    #[must_use]
    pub fn acquire(dir: &Path, tries: u32) -> Option<Self> {
        let lock = |nested| Self {
            dir: dir.to_path_buf(),
            nested,
            on_this_thread: PhantomData,
        };
        if HELD.with_borrow(|held| held.iter().any(|h| h == dir)) {
            return Some(lock(true));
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
            if claim(dir) {
                HELD.with_borrow_mut(|held| held.push(dir.to_path_buf()));
                return Some(lock(false));
            }
            if holder_gone(dir) {
                if let Err(e) = crate::write::drop_path(dir) {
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
        if let Err(e) = crate::write::drop_path(&self.dir) {
            eprintln!("ns: the lock {} was not released: {e}", self.dir.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::PidLock;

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
}
