//! Writes that never leave a half-written file: each goes to a sibling file first and is renamed
//! into place.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// What ends the name of a file on its way to its place, after the id of the process that writes it.
const PART: &str = ".part";

/// The record and the process that the `.<record>.<pid>` of a file on its way names.
fn named(name: &str) -> Option<(&str, &str)> {
    let (record, pid) = name.strip_prefix('.')?.rsplit_once('.')?;
    let ours = !record.is_empty() && !pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit());
    ours.then_some((record, pid))
}

/// The record and the process of the file called `name` when it is one on its way to its place.
pub(crate) fn part_of(name: &str) -> Option<(&str, &str)> {
    named(name.strip_suffix(PART)?)
}

/// As [`part_of`], for the name earlier releases gave such a file.
pub(crate) fn earlier_part_of(name: &str) -> Option<(&str, &str)> {
    named(name)
}

fn sibling(path: &Path) -> io::Result<PathBuf> {
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "a file name is required"))?;
    Ok(path.with_file_name(format!(
        ".{}.{}{PART}",
        name.to_string_lossy(),
        std::process::id()
    )))
}

/// A link at `path` refused: Nightshift writes no file through a link.
fn refuse_link(path: &Path) -> io::Result<()> {
    if fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "{} is a link; Nightshift writes no file through a link",
                path.display()
            ),
        ));
    }
    Ok(())
}

/// Replace `path` with `text`, atomically. A link at `path` is refused.
///
/// # Errors
/// A link at `path`, or the write or rename failing.
pub fn replace(path: &Path, text: &str) -> io::Result<()> {
    replace_bytes(path, text.as_bytes())
}

/// Add `text` to the end of `path`, making the file when it is not there. The text goes in one
/// write, so what two processes add at once stands whole, one after the other.
///
/// # Errors
/// The file cannot be opened or written.
pub fn append(path: &Path, text: &str) -> io::Result<()> {
    use std::io::Write as _;
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?
        .write_all(text.as_bytes())
}

/// Write a marker file: a link planted where it goes is removed first, then the marker is written
/// beside its place and renamed in.
///
/// # Errors
/// The link cannot be removed, or the write or rename failing.
pub fn marker(path: &Path, text: &str) -> io::Result<()> {
    if path.is_symlink() {
        fs::remove_file(path)?;
    }
    replace(path, text)
}

/// Replace `path` with `bytes`, atomically, whatever they hold. A link at `path` is refused.
///
/// # Errors
/// A link at `path`, or the write or rename failing.
pub fn replace_bytes(path: &Path, bytes: &[u8]) -> io::Result<()> {
    refuse_link(path)?;
    place(path, bytes, false)
}

/// Copy the file `from` to `to` with its permissions, so a copy cut short never stands under that
/// name. A link at `to` is refused.
///
/// # Errors
/// A link at `to`, or the copy or rename failing.
pub fn copy(from: &Path, to: &Path) -> io::Result<()> {
    refuse_link(to)?;
    let tmp = sibling(to)?;
    let copied = fs::copy(from, &tmp).and_then(|_| fs::rename(&tmp, to));
    landed(&tmp, copied)
}

/// Replace `path` with `text`, atomically, readable by its owner alone: a record that names who
/// holds a shift.
///
/// # Errors
/// A link at `path`, or the write or rename failing.
pub fn replace_private(path: &Path, text: &str) -> io::Result<()> {
    refuse_link(path)?;
    place(path, text.as_bytes(), true)
}

/// Open the new file readable by its owner alone.
#[cfg(unix)]
fn owner_only(options: &mut fs::OpenOptions) {
    use std::os::unix::fs::OpenOptionsExt as _;
    options.mode(0o600);
}

/// Windows sets access after the file exists: see [`restrict`].
#[cfg(not(unix))]
fn owner_only(_options: &mut fs::OpenOptions) {}

/// Make `path` readable by its owner alone, whatever mode a file already there had.
#[cfg(unix)]
fn restrict(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))
}

/// On Windows, give `path` an access list of its own, inheriting nothing: its user and Local
/// System, full control, and no one else. A volume that cannot hold one fails the write.
#[cfg(windows)]
fn restrict(path: &Path) -> io::Result<()> {
    let user = std::env::var("USERNAME").map_err(|_| io::Error::other("USERNAME is not set"))?;
    let out = std::process::Command::new("icacls.exe")
        .arg(path)
        .args(["/inheritance:r", "/grant:r"])
        .arg(format!("{user}:F"))
        .arg("*S-1-5-18:F")
        .stdin(std::process::Stdio::null())
        .output()?;
    if out.status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "{} cannot be made private: {}",
            path.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        )))
    }
}

fn create(tmp: &Path, private: bool) -> io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    if private {
        owner_only(&mut options);
    }
    options.open(tmp)
}

fn place(path: &Path, bytes: &[u8], private: bool) -> io::Result<()> {
    use std::io::Write as _;
    let tmp = sibling(path)?;
    let written = create(&tmp, private)
        .and_then(|mut f| f.write_all(bytes))
        .and_then(|()| if private { restrict(&tmp) } else { Ok(()) })
        .and_then(|()| fs::rename(&tmp, path));
    landed(&tmp, written)
}

/// What became of the write that went through `tmp`, which does not stay when it failed.
fn landed(tmp: &Path, written: io::Result<()>) -> io::Result<()> {
    if let Err(error) = written {
        if let Err(cleanup) = fs::remove_file(tmp) {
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

/// Remove a file, link or folder without following a link. One already gone is fine.
///
/// # Errors
/// It could not be removed.
pub fn drop_path(path: &Path) -> std::io::Result<()> {
    let result =
        if path.is_dir() && !fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
            fs::remove_dir_all(path)
        } else {
            fs::remove_file(path)
        };
    match result {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}
