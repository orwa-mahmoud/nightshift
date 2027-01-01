//! How busy the computer is as a whole, whoever works it.

use std::path::Path;

/// The disk a folder is on, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Room {
    pub total: u64,
    /// What the person's programs may still fill.
    pub free: u64,
}

/// The load of the computer. Each answer is `None` when the system does not tell.
pub trait Load: Send + Sync {
    /// The memory in use, in bytes, without what the system only keeps for speed and gives back.
    fn memory_in_use(&self) -> Option<u64>;
    /// The processor time all cores worked since the computer started, in hundredths of a second.
    fn processor_time(&self) -> Option<i64>;
    /// The disk that holds the folder `at`.
    fn room(&self, at: &Path) -> Option<Room>;
}
