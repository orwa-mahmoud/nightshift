//! How much room things take on the disk, and what removing them gives back. Every size a person sees
//! comes from this port.

use std::io;
use std::path::{Path, PathBuf};

use crate::freed::Held;

/// The room files and folders take on the disk, a file with several names counted once.
pub trait DiskUse: Send + Sync {
    /// Call `each` with everything in `folders`, themselves included, and the room it takes. A file
    /// that was given under another name already takes none. A folder inside another is not counted
    /// again, no link is followed, and what is gone is nothing.
    ///
    /// # Errors
    /// Something there cannot be read.
    fn walk(&self, folders: &[PathBuf], each: &mut dyn FnMut(&Path, u64)) -> io::Result<()>;
    /// [`Self::walk`], with whether anything else holds each of them too.
    ///
    /// # Errors
    /// Something there cannot be read.
    fn walk_held(
        &self,
        folders: &[PathBuf],
        each: &mut dyn FnMut(&Path, u64, &Held),
    ) -> io::Result<()>;
    /// The room of the file, folder or link at `path` itself, and whether anything else holds it too.
    ///
    /// # Errors
    /// It cannot be read.
    fn held(&self, path: &Path) -> io::Result<Held>;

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
