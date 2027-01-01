//! How busy the computer is as a whole.

use std::path::Path;

pub use nightshift_domain::ports::load::Room;

use super::ports;

/// The memory in use, in bytes; `None` when the system does not tell.
#[must_use]
pub fn memory_in_use() -> Option<u64> {
    ports().load.memory_in_use()
}

/// The processor time all cores worked since the computer started, in hundredths of a second.
#[must_use]
pub fn processor_time() -> Option<i64> {
    ports().load.processor_time()
}

/// The disk that holds the folder `at`.
#[must_use]
pub fn room(at: &Path) -> Option<Room> {
    ports().load.room(at)
}
