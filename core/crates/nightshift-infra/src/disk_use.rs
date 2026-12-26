//! How much room folders take on the disk: every file and folder under them, a link as itself and
//! never what it leads to, and a file with several names once.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{fs, io};

/// How often the disk of a shift or of a project is measured at most: walking it is slow.
pub const EVERY: Duration = Duration::from_mins(10);

/// The bytes `folders` take together, each found where its path leads and a folder inside another
/// counted with it. What is removed while it is being read counts as gone.
///
/// # Errors
/// A file or a folder cannot be read; the message names it.
pub fn of(folders: &[PathBuf]) -> io::Result<u64> {
    let mut bytes = 0;
    walk(folders, |_, room| bytes += room)?;
    Ok(bytes)
}

/// Gives `each` everything at and below `path`, in the order of the names, a link as itself.
///
/// # Errors
/// A file or a folder cannot be read; the message names it.
pub fn entries(path: &Path, mut each: impl FnMut(&Path, &fs::Metadata)) -> io::Result<()> {
    let named =
        |at: &Path, e: io::Error| io::Error::new(e.kind(), format!("{}: {e}", at.display()));
    let mut waiting = vec![path.to_path_buf()];
    while let Some(at) = waiting.pop() {
        let found = fs::symlink_metadata(&at).map_err(|e| named(&at, e))?;
        each(&at, &found);
        if found.is_dir() {
            let mut inside = fs::read_dir(&at)
                .and_then(|all| all.map(|e| Ok(e?.path())).collect::<io::Result<Vec<_>>>())
                .map_err(|e| named(&at, e))?;
            inside.sort();
            waiting.extend(inside);
        }
    }
    Ok(())
}

/// Walks `folders` as [`of`] does, and gives `each` every file and folder that counts, with the
/// room it takes. A file with several names is given once, the first time it is found.
///
/// # Errors
/// A file or a folder cannot be read; the message names it.
pub fn walk(folders: &[PathBuf], mut each: impl FnMut(&Path, u64)) -> io::Result<()> {
    let mut places = BTreeSet::new();
    for folder in folders {
        places.extend(still_there(folder, crate::paths::resolved(folder))?);
    }
    let inside_another = |folder: &PathBuf| {
        places
            .iter()
            .any(|other| other != folder && folder.starts_with(other))
    };
    let mut waiting: Vec<PathBuf> = places
        .iter()
        .filter(|folder| !inside_another(folder))
        .cloned()
        .collect();
    let mut counted = BTreeSet::new();
    while let Some(path) = waiting.pop() {
        let Some(found) = still_there(&path, fs::symlink_metadata(&path))? else {
            continue;
        };
        if found.is_dir() {
            for entry in still_there(&path, fs::read_dir(&path))?
                .into_iter()
                .flatten()
            {
                waiting.extend(still_there(&path, entry)?.map(|entry| entry.path()));
            }
        } else if found.is_file() {
            let again =
                sys::one_of_several(&path, &found).is_some_and(|file| !counted.insert(file));
            if again {
                continue;
            }
        }
        each(&path, sys::room(&found));
    }
    Ok(())
}

/// The room that removing the file or folder at `path` gives back: none while a file has another name.
#[must_use]
pub fn freed_by(path: &Path, found: &fs::Metadata) -> u64 {
    if found.is_file() && sys::one_of_several(path, found).is_some() {
        0
    } else {
        sys::room(found)
    }
}

/// What reading `path` found; `None` when it is gone.
fn still_there<T>(path: &Path, read: io::Result<T>) -> io::Result<Option<T>> {
    match read {
        Ok(found) => Ok(Some(found)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(io::Error::new(e.kind(), format!("{}: {e}", path.display()))),
    }
}

#[cfg(unix)]
mod sys {
    use std::fs::Metadata;
    use std::os::unix::fs::MetadataExt as _;
    use std::path::Path;

    /// The unit the system counts a file's blocks in, whatever the disk's own is.
    const BLOCK: u64 = 512;

    /// The room a file or a folder itself takes, in bytes.
    pub fn room(found: &Metadata) -> u64 {
        found.blocks() * BLOCK
    }

    /// The disk and the number of a file that has several names; `None` for one with a single name.
    pub fn one_of_several(_path: &Path, found: &Metadata) -> Option<(u64, u64)> {
        (found.nlink() > 1).then(|| (found.dev(), found.ino()))
    }
}

#[cfg(windows)]
mod sys {
    use std::fs::{Metadata, OpenOptions};
    use std::os::windows::fs::OpenOptionsExt as _;
    use std::os::windows::io::AsRawHandle as _;
    use std::path::Path;

    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
    };

    /// The right to ask what a file is, without reading it.
    const ASK_ONLY: u32 = 0;

    /// The size of a file, in bytes; a folder itself has none.
    pub fn room(found: &Metadata) -> u64 {
        found.len()
    }

    /// The disk and the number of a file that has several names; `None` for one with a single name,
    /// and for one that cannot be asked.
    #[allow(unsafe_code)]
    pub fn one_of_several(path: &Path, _found: &Metadata) -> Option<(u64, u64)> {
        let file = OpenOptions::new().access_mode(ASK_ONLY).open(path).ok()?;
        let mut told = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: `file` is open, and `told` outlives the call that writes it.
        let read = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &raw mut told) };
        let number = (u64::from(told.nFileIndexHigh) << 32) | u64::from(told.nFileIndexLow);
        (read != 0 && told.nNumberOfLinks > 1)
            .then(|| (u64::from(told.dwVolumeSerialNumber), number))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use super::of;

    const SIZE: usize = 200_000;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ns-disk-{name}-{}", std::process::id()));
        crate::write::drop_path(&dir).expect("the folder is clear");
        fs::create_dir_all(dir.join("inside")).expect("the folder is made");
        dir
    }

    /// A file whose room is given out: a disk may put that off until the file is flushed.
    pub(crate) fn file(path: &Path) {
        fs::write(path, vec![7_u8; SIZE]).expect("the file is written");
        let written = fs::OpenOptions::new().append(true).open(path);
        written
            .and_then(|file| file.sync_all())
            .expect("the file is flushed");
    }

    /// `bytes` is that of `files` of the test's files and of no more: a disk hands out its room in
    /// blocks, and folders and small files take some too.
    pub(crate) fn is_about(bytes: u64, files: u64) -> bool {
        let whole = files * SIZE as u64;
        (whole..whole + SIZE as u64).contains(&bytes)
    }

    #[test]
    fn a_file_with_two_names_and_a_folder_named_twice_count_once() {
        let dir = folder("names");
        file(&dir.join("one"));
        fs::hard_link(dir.join("one"), dir.join("inside/same")).expect("a second name");
        let bytes = of(&[dir.join("inside"), dir.clone(), dir.clone()]).expect("the size reads");
        assert!(is_about(bytes, 1), "{bytes}");
        let gone = of(&[dir.join("never")]).expect("a folder that is gone takes nothing");
        assert_eq!(gone, 0);
        crate::write::drop_path(&dir).expect("the folder is removed");
    }

    #[cfg(unix)]
    #[test]
    fn what_a_link_leads_to_is_not_counted() {
        let (dir, elsewhere) = (folder("links"), folder("elsewhere"));
        file(&dir.join("own"));
        file(&elsewhere.join("other"));
        std::os::unix::fs::symlink(&elsewhere, dir.join("inside/out")).expect("a link");
        let bytes = of(std::slice::from_ref(&dir)).expect("the size reads");
        assert!(is_about(bytes, 1), "{bytes}");
        // A folder that is named by a link to it is the folder.
        let named = of(&[dir.clone(), dir.join("inside/out")]).expect("the size reads");
        assert!(is_about(named, 2), "{named}");
        for made in [dir, elsewhere] {
            crate::write::drop_path(&made).expect("the folder is removed");
        }
    }
}
