//! The records that agents write of their conversations, open to be read.

use std::io::{self, Read, Seek};
use std::path::Path;

/// The lines of a record as its agent wrote them, read from any place in them.
pub trait OpenRecord: Read + Seek {}

impl<T: Read + Seek> OpenRecord for T {}

/// The records on the disk, plain or packed.
pub trait AgentRecords: Send + Sync {
    /// Open the record at `path`. A packed one reads as it was before it was packed, and no more than
    /// a part of it is in memory at a time.
    ///
    /// # Errors
    /// It is not there or cannot be read. A packed one that is damaged or cut short fails where that
    /// shows, here or as it is read.
    fn open(&self, path: &Path) -> io::Result<Box<dyn OpenRecord>>;
}
