//! Writes that never leave a half-written file, and what the operations write most.

use std::io::{self, Write as _};
use std::path::Path;

use nightshift_domain::ports::files::Readers;
pub use nightshift_domain::unfinished_write::{earlier_part_of, part_of};

use super::fs::{self, told, OnDisk as _};
use super::ports;

/// The text of the file at `path`, to change and write back; empty when there is none yet.
///
/// # Errors
/// It is there and cannot be read.
pub fn text_to_change(path: &Path) -> io::Result<String> {
    match fs::read_to_string(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        read => read,
    }
}

/// Replace the file at `path` with `text` in one step.
///
/// # Errors
/// It is a link, or cannot be written; what it held stays.
pub fn replace(path: &Path, text: &str) -> io::Result<()> {
    replace_bytes(path, text.as_bytes())
}

/// As [`replace`], for bytes.
///
/// # Errors
/// As [`replace`].
pub fn replace_bytes(path: &Path, bytes: &[u8]) -> io::Result<()> {
    told(path, ports().files.replace(path, bytes, Readers::Anyone))
}

/// As [`replace`], for a file only the person who runs the program may read.
///
/// # Errors
/// As [`replace`], or the file cannot be kept from others.
pub fn replace_private(path: &Path, text: &str) -> io::Result<()> {
    told(
        path,
        ports().files.replace(path, text.as_bytes(), Readers::Owner),
    )
}

/// Add `text` at the end of the file at `path`, making it when it is not there.
///
/// # Errors
/// It cannot be written.
pub fn append(path: &Path, text: &str) -> io::Result<()> {
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    told(path, file.write_all(text.as_bytes()))
}

/// Write a marker of Nightshift's own at `path`; a link in its place is removed first.
///
/// # Errors
/// It cannot be written.
pub fn marker(path: &Path, text: &str) -> io::Result<()> {
    if path.is_link() {
        fs::remove_file(path)?;
    }
    replace(path, text)
}

/// Copy the file `from` to `to` in one step.
///
/// # Errors
/// `to` is a link, or one of the two cannot be read or written.
pub fn copy(from: &Path, to: &Path) -> io::Result<()> {
    told(to, ports().files.copy_whole(from, to))
}

/// Remove the file, the link or the folder with all it holds at `path`; one that is not there is
/// already gone.
///
/// # Errors
/// It is there and cannot be removed.
pub fn drop_path(path: &Path) -> io::Result<()> {
    told(path, ports().files.drop_path(path))
}
