//! A lock that is a folder holding its owner's process id, the same shape an installed earlier
//! release uses: each honours a lock the other holds, and breaks one whose holder is provably gone.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// A held lock, released when dropped.
pub struct PidLock {
    dir: PathBuf,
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
    Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

impl PidLock {
    /// Claim the lock at `dir`, breaking one whose holder is gone; each of `tries` waits 0.2s.
    #[must_use]
    pub fn acquire(dir: &Path, tries: u32) -> Option<Self> {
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
                return Some(Self {
                    dir: dir.to_path_buf(),
                });
            }
            let holder = fs::read_to_string(dir.join("pid")).unwrap_or_default();
            if let Ok(pid) = holder.trim().parse::<u32>() {
                if !holder.trim().is_empty()
                    && holder.bytes().all(|b| b.is_ascii_digit())
                    && !alive(pid)
                {
                    if let Err(e) = crate::write::drop_path(dir) {
                        eprintln!("ns: the stale lock {} was not removed: {e}", dir.display());
                    }
                    continue;
                }
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        None
    }
}

impl Drop for PidLock {
    fn drop(&mut self) {
        if let Err(e) = crate::write::drop_path(&self.dir) {
            eprintln!("ns: the lock {} was not released: {e}", self.dir.display());
        }
    }
}
