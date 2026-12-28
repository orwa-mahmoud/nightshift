//! How much room things take on the disk. Every size a person sees comes from this port.

use std::io;
use std::path::{Path, PathBuf};

/// The room files and folders take on the disk, a file with several names counted once.
pub trait DiskUse: Send + Sync {
    /// Call `each` with everything in `folders`, themselves included, and the room it takes. A
    /// folder inside another is not counted again, no link is followed, and what is gone is nothing.
    ///
    /// # Errors
    /// Something there cannot be read.
    fn walk(&self, folders: &[PathBuf], each: &mut dyn FnMut(&Path, u64)) -> io::Result<()>;
    /// The room that removing the file at `path` frees: none while it has another name.
    ///
    /// # Errors
    /// It cannot be read.
    fn freed_by(&self, path: &Path) -> io::Result<u64>;

    /// The bytes `folders` take together, each found where its path leads and a folder inside another
    /// counted with it. What is removed while it is being read counts as gone.
    ///
    /// # Errors
    /// A file or a folder cannot be read; the message names it.
    fn of(&self, folders: &[PathBuf]) -> io::Result<u64> {
        let mut bytes = 0;
        self.walk(folders, &mut |_, room| bytes += room)?;
        Ok(bytes)
    }
}
