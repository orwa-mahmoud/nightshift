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
    place(path, text, false)
}

/// Replace `path` with `text`, atomically, readable by its owner alone: a record that names who
/// holds a shift.
///
/// # Errors
/// A link at `path`, or the write or rename failing.
pub fn replace_private(path: &Path, text: &str) -> io::Result<()> {
    if fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "{} is a link; Nightshift writes no file through a link",
                path.display()
            ),
        ));
    }
    place(path, text, true)
}

/// Open the new file readable by its owner alone.
#[cfg(unix)]
fn owner_only(options: &mut fs::OpenOptions) {
    use std::os::unix::fs::OpenOptionsExt as _;
    options.mode(0o600);
}

/// Other platforms open the file with their default access.
#[cfg(not(unix))]
fn owner_only(_options: &mut fs::OpenOptions) {}

fn create(tmp: &Path, private: bool) -> io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    if private {
        owner_only(&mut options);
    }
    options.open(tmp)
}

fn place(path: &Path, text: &str, private: bool) -> io::Result<()> {
    use std::io::Write as _;
    let tmp = sibling(path)?;
    let written = create(&tmp, private)
        .and_then(|mut f| f.write_all(text.as_bytes()))
        .and_then(|()| fs::rename(&tmp, path));
    if let Err(error) = written {
        if let Err(cleanup) = fs::remove_file(&tmp) {
            if cleanup.kind() != io::ErrorKind::NotFound {
                eprintln!(
                    "ns: the partial file {} was not removed: {cleanup}",
                    tmp.display()
                );
            }
        }
        return Err(error);
    }
    Ok(())
}
