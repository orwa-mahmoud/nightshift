//! Writes that never leave a half-written file: each goes to a sibling file first and is renamed
//! into place.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

fn sibling(path: &Path) -> io::Result<PathBuf> {
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "a file name is required"))?;
    Ok(path.with_file_name(format!(
        ".{}.{}",
        name.to_string_lossy(),
        std::process::id()
    )))
}

/// Replace `path` with `text`, atomically. A link at `path` is refused.
///
/// # Errors
/// A link at `path`, or the write or rename failing.
pub fn replace(path: &Path, text: &str) -> io::Result<()> {
    if fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "{} is a link; Nightshift writes no file through a link",
                path.display()
            ),
        ));
    }
    let tmp = sibling(path)?;
    if let Err(error) = fs::write(&tmp, text).and_then(|()| fs::rename(&tmp, path)) {
        let _ = fs::remove_file(&tmp);
        return Err(error);
    }
    Ok(())
}
