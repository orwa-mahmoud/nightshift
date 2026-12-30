//! Reading a project's records for the app: only plain files and real folders count, so a link
//! planted in a records folder never makes the app read outside it. A path that is not there
//! reads as absent; any other failure is an error.

use crate::system::fs;
use std::io::{self, Read as _, Seek as _};
use std::path::{Path, PathBuf};

use nightshift_domain::layout::{RECEIPTS_FOLDER, RUNTIME_FOLDER, WORKTREES_FOLDER};
use nightshift_domain::naming::is_kept_original;

fn absent(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
    )
}

fn plain_file(path: &Path) -> io::Result<Option<fs::Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_file() => Ok(Some(m)),
        Ok(_) => Ok(None),
        Err(e) if absent(&e) => Ok(None),
        Err(e) => Err(e),
    }
}

/// A plain file's text, undecodable bytes replaced; `None` when the path is absent or not a plain
/// file.
///
/// # Errors
/// The file is there but cannot be read.
pub fn text(path: &Path) -> io::Result<Option<String>> {
    if plain_file(path)?.is_none() {
        return Ok(None);
    }
    match fs::read(path) {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(e) if absent(&e) => Ok(None),
        Err(e) => Err(e),
    }
}

/// A record's text for a page or a count to show, damaged characters replaced; empty when it is
/// not there or cannot be read, which is said. Never for a change of the file to start from.
#[must_use]
pub fn shown(path: &Path) -> String {
    text(path)
        .unwrap_or_else(|e| {
            eprintln!("nightshift: {} cannot be read: {e}", path.display());
            None
        })
        .unwrap_or_default()
}

/// A plain file's bytes; `None` when the path is absent, not a plain file, or larger than `max`.
///
/// # Errors
/// The file is there but cannot be read.
pub fn bytes(path: &Path, max: u64) -> io::Result<Option<Vec<u8>>> {
    match plain_file(path)? {
        Some(m) if m.len() <= max => match fs::read(path) {
            Ok(b) => Ok(Some(b)),
            Err(e) if absent(&e) => Ok(None),
            Err(e) => Err(e),
        },
        _ => Ok(None),
    }
}

/// How many bytes a plain file holds; `None` when the path is absent or not a plain file.
///
/// # Errors
/// The path cannot be looked at.
pub fn length(path: &Path) -> io::Result<Option<u64>> {
    Ok(plain_file(path)?.map(|m| m.len()))
}

/// A plain file's bytes from `first` to `last`, both included; `None` when the path is absent or not
/// a plain file. Fewer come back when the file ends before `last`.
///
/// # Errors
/// The file is there but cannot be read.
pub fn part(path: &Path, first: u64, last: u64) -> io::Result<Option<Vec<u8>>> {
    if plain_file(path)?.is_none() {
        return Ok(None);
    }
    let mut file = match fs::File::open(path) {
        Ok(f) => f,
        Err(e) if absent(&e) => return Ok(None),
        Err(e) => return Err(e),
    };
    file.seek(io::SeekFrom::Start(first))?;
    let mut bytes = Vec::new();
    file.take((last + 1).saturating_sub(first))
        .read_to_end(&mut bytes)?;
    Ok(Some(bytes))
}

/// Whether the path is a real folder; a link to one is not.
///
/// # Errors
/// The path cannot be looked at.
pub fn is_folder(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(m) => Ok(m.file_type().is_dir()),
        Err(e) if absent(&e) => Ok(false),
        Err(e) => Err(e),
    }
}

/// The names of a folder's real subfolders and of its plain files, each sorted by byte; both empty
/// when the folder is absent.
///
/// # Errors
/// The folder is there but cannot be listed.
pub fn entries(dir: &Path) -> io::Result<(Vec<String>, Vec<String>)> {
    let listing = match fs::read_dir(dir) {
        Ok(l) => l,
        Err(e) if absent(&e) => return Ok((Vec::new(), Vec::new())),
        Err(e) => return Err(e),
    };
    let (mut folders, mut files) = (Vec::new(), Vec::new());
    for entry in listing {
        let entry = entry?;
        let kind = entry.file_type()?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if kind.is_dir() {
            folders.push(name);
        } else if kind.is_file() {
            files.push(name);
        }
    }
    folders.sort();
    files.sort();
    Ok((folders, files))
}

/// Every page a person reads under the folder `dir`, in no order: the runtime's own files, what an
/// agent took as evidence and hidden files left out.
///
/// # Errors
/// A folder cannot be listed.
pub fn pages_under(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    let mut left = vec![dir.to_path_buf()];
    while let Some(dir) = left.pop() {
        let (folders, files) = entries(&dir)?;
        let is_receipts = dir.file_name().is_some_and(|n| n == RECEIPTS_FOLDER);
        let read = |name: &String| {
            !name.starts_with('.') && ![RUNTIME_FOLDER, WORKTREES_FOLDER].contains(&name.as_str())
        };
        if !is_receipts {
            left.extend(folders.iter().filter(|n| read(n)).map(|n| dir.join(n)));
        }
        out.extend(
            files
                .iter()
                .filter(|n| {
                    !n.starts_with('.')
                        && Path::new(n).extension().is_some_and(|x| x == "md")
                        && !is_kept_original(n)
                })
                .map(|n| dir.join(n)),
        );
    }
    Ok(out)
}
