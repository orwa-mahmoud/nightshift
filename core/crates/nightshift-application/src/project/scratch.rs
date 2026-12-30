//! A scratch folder for files handed to another program, removed when it goes out of use.

use crate::system::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// A folder of its own under a base folder, removed with everything in it when dropped.
pub struct Scratch(PathBuf);

impl Scratch {
    /// A new scratch folder under `base`.
    ///
    /// # Errors
    /// The folder cannot be made.
    pub fn new(base: &Path) -> Result<Self, String> {
        let refused =
            |dir: &Path, e| format!("the scratch folder {} cannot be made: {e}", dir.display());
        fs::create_dir_all(base).map_err(|e| refused(base, e))?;
        loop {
            let dir = base.join(format!(".work-{}", crate::record::ids::random_id()));
            match fs::create_dir(&dir) {
                Ok(()) => return Ok(Self(dir)),
                // Another program works in the folder of that name.
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
                Err(e) => return Err(refused(&dir, e)),
            }
        }
    }

    /// Where it is.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Err(e) = fs::remove_dir_all(&self.0) {
            eprintln!(
                "nightshift: the scratch folder {} was not removed: {e}",
                self.0.display()
            );
        }
    }
}
