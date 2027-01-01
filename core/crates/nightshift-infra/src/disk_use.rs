//! How much room folders take on the disk: every file and folder under them, a link as itself and
//! never what it leads to, and a file with several names once.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::{fs, io};

use nightshift_domain::freed::{Held, OneOf};
use nightshift_domain::ports::disk::DiskUse;

/// The adapter for the room things take: the blocks the disk gives a file.
pub struct Blocks;

impl DiskUse for Blocks {
    fn walk(&self, folders: &[PathBuf], each: &mut dyn FnMut(&Path, u64)) -> io::Result<()> {
        walk(folders, &mut |path, room, _| {
            each(path, room);
            Ok(())
        })
    }

    fn walk_held(
        &self,
        folders: &[PathBuf],
        each: &mut dyn FnMut(&Path, u64, &Held),
    ) -> io::Result<()> {
        walk(folders, &mut |path, room, found| {
            if let Some(held) = still_there(path, held(path, found))? {
                each(path, room, &held);
            }
            Ok(())
        })
    }

    fn held(&self, path: &Path) -> io::Result<Held> {
        held(path, &fs::symlink_metadata(path)?)
    }
}

/// What holds the room of `path`, which was found to be `found`.
fn held(path: &Path, found: &fs::Metadata) -> io::Result<Held> {
    let room = sys::room(found);
    if !found.is_file() {
        return Ok(Held {
            room,
            own: Some(room),
            names: None,
            copies: None,
        });
    }
    let (own, copies) = sharing::of(path)?.map_or((None, None), |told| {
        let several = (told.copies > 1).then_some(OneOf {
            which: (told.disk, told.blocks),
            count: told.copies,
        });
        (Some(told.own.min(room)), several)
    });
    Ok(Held {
        room,
        own,
        names: sys::one_of_several(path, found),
        copies,
    })
}

/// Gives `each` every file and folder under `folders`, with the room it takes and what it was found to be, each folder found where
/// its path leads and one inside another counted with it. What is removed while it is being read counts
/// as gone. A file with several names takes its room the first time it is given, and none after that.
///
/// # Errors
/// A file or a folder cannot be read; the message names it.
fn walk(
    folders: &[PathBuf],
    each: &mut dyn FnMut(&Path, u64, &fs::Metadata) -> io::Result<()>,
) -> io::Result<()> {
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
            let again = sys::one_of_several(&path, &found)
                .is_some_and(|names| !counted.insert(names.which));
            if again {
                each(&path, 0, &found)?;
                continue;
            }
        }
        each(&path, sys::room(&found), &found)?;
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

    use nightshift_domain::freed::OneOf;

    /// The unit the system counts a file's blocks in, whatever the disk's own is.
    const BLOCK: u64 = 512;

    /// The room a file or a folder itself takes, in bytes.
    pub fn room(found: &Metadata) -> u64 {
        found.blocks() * BLOCK
    }

    /// The disk and the number of a file that has several names; `None` for one with a single name.
    pub fn one_of_several(_path: &Path, found: &Metadata) -> Option<OneOf> {
        (found.nlink() > 1).then(|| OneOf {
            which: (found.dev(), found.ino()),
            count: found.nlink(),
        })
    }
}

#[cfg(windows)]
mod sys {
    use std::fs::{Metadata, OpenOptions};
    use std::os::windows::fs::OpenOptionsExt as _;
    use std::os::windows::io::AsRawHandle as _;
    use std::path::Path;

    use nightshift_domain::freed::OneOf;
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
    pub fn one_of_several(path: &Path, _found: &Metadata) -> Option<OneOf> {
        let file = OpenOptions::new().access_mode(ASK_ONLY).open(path).ok()?;
        let mut told = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: `file` is open, and `told` outlives the call that writes it.
        let read = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &raw mut told) };
        let number = (u64::from(told.nFileIndexHigh) << 32) | u64::from(told.nFileIndexLow);
        (read != 0 && told.nNumberOfLinks > 1).then(|| OneOf {
            which: (u64::from(told.dwVolumeSerialNumber), number),
            count: u64::from(told.nNumberOfLinks),
        })
    }
}

/// What the disk tells of the blocks of a file: a copy of a file may share them until one of the two
/// is written to.
struct Told {
    /// The disk it is on.
    disk: u64,
    /// The number of what its blocks hold, the same for each copy that shares them all.
    blocks: u64,
    /// How many copies share them, itself counted.
    copies: u64,
    /// The bytes that no other copy and no snapshot holds.
    own: u64,
}

#[cfg(target_os = "macos")]
mod sharing {
    use std::ffi::{c_char, c_int, c_uint, c_void, CString};
    use std::os::unix::ffi::OsStrExt as _;
    use std::path::Path;
    use std::{io, mem};

    use super::Told;

    /// `struct attrlist` of `sys/attr.h`: which facts are asked for.
    #[repr(C)]
    #[derive(Default)]
    struct Asked {
        groups: u16,
        reserved: u16,
        common: u32,
        volume: u32,
        folder: u32,
        file: u32,
        extended: u32,
    }

    /// The answer to `COMMON` and `EXTENDED`, in the order the system packs it, on four bytes.
    #[repr(C, packed(4))]
    #[derive(Default)]
    struct Answer {
        length: u32,
        /// Which of the facts are there, by group.
        returned: [u32; 5],
        disk: i32,
        own: i64,
        blocks: u64,
        copies: u32,
    }

    /// `ATTR_BIT_MAP_COUNT`.
    const GROUPS: u16 = 5;
    /// `ATTR_CMN_RETURNED_ATTRS` and `ATTR_CMN_DEVID`.
    const COMMON: u32 = 0x8000_0000 | 0x0000_0002;
    /// `ATTR_CMNEXT_PRIVATESIZE`, `ATTR_CMNEXT_CLONEID` and `ATTR_CMNEXT_CLONE_REFCNT`.
    const EXTENDED: u32 = 0x0000_0008 | 0x0000_0100 | 0x0000_1000;
    /// `FSOPT_NOFOLLOW` and `FSOPT_ATTR_CMN_EXTENDED`.
    const OPTIONS: c_uint = 0x0000_0001 | 0x0000_0020;
    /// Where `Answer::returned` keeps the extended group.
    const EXTENDED_GROUP: usize = 4;

    extern "C" {
        fn getattrlist(
            path: *const c_char,
            asked: *const Asked,
            answer: *mut c_void,
            size: usize,
            options: c_uint,
        ) -> c_int;
    }

    /// `None` when the disk does not tell, as one that never shares blocks between copies.
    #[allow(unsafe_code)]
    pub fn of(path: &Path) -> io::Result<Option<Told>> {
        let name = CString::new(path.as_os_str().as_bytes())?;
        let asked = Asked {
            groups: GROUPS,
            common: COMMON,
            extended: EXTENDED,
            ..Asked::default()
        };
        let mut answer = Answer::default();
        // SAFETY: `name` ends in a zero, `asked` and `answer` have the layouts the call takes, the size
        // given is that of `answer`, and all three outlive the call.
        let failed = unsafe {
            getattrlist(
                name.as_ptr(),
                &raw const asked,
                (&raw mut answer).cast(),
                mem::size_of::<Answer>(),
                OPTIONS,
            )
        };
        if failed != 0 {
            let why = io::Error::last_os_error();
            return if why.kind() == io::ErrorKind::NotFound {
                Err(why)
            } else {
                Ok(None)
            };
        }
        let returned = answer.returned;
        if returned[EXTENDED_GROUP] & EXTENDED != EXTENDED {
            return Ok(None);
        }
        Ok(Some(Told {
            disk: u64::from(answer.disk.cast_unsigned()),
            blocks: answer.blocks,
            copies: u64::from(answer.copies),
            own: u64::try_from(answer.own).unwrap_or(0),
        }))
    }
}

#[cfg(not(target_os = "macos"))]
mod sharing {
    use std::io;
    use std::path::Path;

    use super::Told;

    /// Linux and Windows tell it only block by block, or not at all.
    #[allow(clippy::unnecessary_wraps)]
    pub fn of(_path: &Path) -> io::Result<Option<Told>> {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use nightshift_domain::freed::{Freed, Removal};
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

    /// What removing everything in `dir` gives back, each file of it taken on its own.
    fn freed(dir: &Path) -> Freed {
        let mut removal = Removal::default();
        let took = Blocks.walk(&[dir.to_path_buf()], &mut |path, _| {
            removal.take((), Blocks.held(path).expect("the file reads"));
        });
        took.expect("the folder reads");
        removal.total()
    }

    #[test]
    fn a_file_with_a_name_elsewhere_gives_nothing_back() {
        let dir = folder("named-elsewhere");
        file(&dir.join("one"));
        fs::hard_link(dir.join("one"), dir.join("inside/same")).expect("a second name");
        assert!(!is_about(freed(&dir.join("inside")).most, 1));
        assert!(is_about(freed(&dir).most, 1));
        crate::write::drop_path(&dir).expect("the folder is removed");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_copy_that_shares_its_blocks_gives_them_back_with_the_last_of_them() {
        let dir = folder("copies");
        file(&dir.join("one"));
        // The system's own copy shares the blocks where the disk can.
        fs::copy(dir.join("one"), dir.join("inside/copy")).expect("a copy");
        let alone = Blocks.held(&dir.join("inside/copy")).expect("it reads");
        assert_eq!(alone.alone(), Freed::exactly(0));
        assert_eq!(freed(&dir.join("inside")), Freed::exactly(0));
        assert!(is_about(freed(&dir).most, 1));
        fs::remove_file(dir.join("one")).expect("one of the two goes");
        let is_whole = || {
            let last = Blocks.held(&dir.join("inside/copy")).expect("it reads");
            last.alone().is_exact() && is_about(last.alone().least, 1)
        };
        // A busy disk says a moment later that the blocks are the last file's own.
        let limit = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !is_whole() && std::time::Instant::now() < limit {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(is_whole());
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
