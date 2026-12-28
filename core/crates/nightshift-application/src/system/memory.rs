//! How much memory there is, and how much a process takes.

pub use nightshift_domain::ports::memory::Computer;

use super::ports;

/// The memory the process `pid` holds, in bytes, what it shares counted once over all of them;
/// `None` when the system does not tell.
#[must_use]
pub fn own(pid: u32) -> Option<u64> {
    ports().memory.own(pid)
}

/// The size of the computer the program runs on.
#[must_use]
pub fn computer() -> Computer {
    ports().memory.computer()
}
