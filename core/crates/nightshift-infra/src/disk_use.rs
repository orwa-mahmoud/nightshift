//! How much room folders take on the disk: every file and folder under them, a link as itself and
//! never what it leads to, and a file with several names once.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::{fs, io};

use nightshift_domain::ports::disk::DiskUse;

/// The adapter for the room things take: the blocks the disk gives a file.
pub struct Blocks;

impl DiskUse for Blocks {
    fn walk(&self, folders: &[PathBuf], each: &mut dyn FnMut(&Path, u64)) -> io::Result<()> {
        walk(folders, each)
    }

    fn freed_by(&self, path: &Path) -> io::Result<u64> {
        let found = fs::symlink_metadata(path)?;
        let named_again = found.is_file() && sys::one_of_several(path, &found).is_some();
        Ok(if named_again { 0 } else { sys::room(&found) })
    }
}

/// Gives `each` every file and folder under `folders`, with the room it takes, each folder found where
/// its path leads and one inside another counted with it. What is removed while it is being read counts
/// as gone. A file with several names is given once, the first time it is found.
///
/// # Errors
/// A file or a folder cannot be read; the message names it.
fn walk(folders: &[PathBuf], each: &mut dyn FnMut(&Path, u64)) -> io::Result<()> {
    let mut places = BTreeSet::new();
    for folder in folders {
        places.extend(still_there(folder, crate::files::resolved(folder))?);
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
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use nightshift_domain::ports::disk::DiskUse as _;

    use super::Blocks;

    const SIZE: usize = 200_000;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ns-disk-{name}-{}", std::process::id()));
        crate::write::drop_path(&dir).expect("the folder is clear");
        fs::create_dir_all(dir.join("inside")).expect("the folder is made");
        dir
    }

    /// A file whose room is given out: a disk may put that off until the file is flushed.
    fn file(path: &Path) {
        fs::write(path, vec![7_u8; SIZE]).expect("the file is written");
        let written = fs::OpenOptions::new().append(true).open(path);
        written
            .and_then(|file| file.sync_all())
            .expect("the file is flushed");
    }

    /// `bytes` is that of `files` of the test's files and of no more: a disk hands out its room in
    /// blocks, and folders and small files take some too.
    fn is_about(bytes: u64, files: u64) -> bool {
        let whole = files * SIZE as u64;
        (whole..whole + SIZE as u64).contains(&bytes)
    }

    #[test]
    fn a_file_with_two_names_and_a_folder_named_twice_count_once() {
        let dir = folder("names");
        file(&dir.join("one"));
        fs::hard_link(dir.join("one"), dir.join("inside/same")).expect("a second name");
        let bytes = Blocks
            .of(&[dir.join("inside"), dir.clone(), dir.clone()])
            .expect("the size reads");
        assert!(is_about(bytes, 1), "{bytes}");
        let gone = Blocks
            .of(&[dir.join("never")])
            .expect("a folder that is gone takes nothing");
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
        let bytes = Blocks
            .of(std::slice::from_ref(&dir))
            .expect("the size reads");
        assert!(is_about(bytes, 1), "{bytes}");
        // A folder that is named by a link to it is the folder.
        let named = Blocks
            .of(&[dir.clone(), dir.join("inside/out")])
            .expect("the size reads");
        assert!(is_about(named, 2), "{named}");
        for made in [dir, elsewhere] {
            crate::write::drop_path(&made).expect("the folder is removed");
        }
    }
}
