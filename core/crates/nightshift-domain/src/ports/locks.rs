//! One holder at a time, across every process of the computer.

use std::path::Path;

/// What a lock names its holder by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Names {
    /// Its process id, as every release reads it.
    Process,
    /// Its process id and, in a file of its own, when that process started: for a lock that can be
    /// held for minutes.
    ProcessAndStart,
}

/// A lock held until it is dropped.
pub trait Held {}

/// The locks that processes keep each other out with.
pub trait Locks: Send + Sync {
    /// Take the lock at `dir`, breaking one whose holder is gone; each of `tries` waits 0.2s. None
    /// while another holds it, or when the folder the lock goes in is not there.
    fn take(&self, dir: &Path, tries: u32, names: Names) -> Option<Box<dyn Held>>;
    /// Whether a process that still runs holds the lock at `dir`.
    fn held(&self, dir: &Path) -> bool;
}
