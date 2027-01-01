//! The files and folders on the disk, named as the standard library names them.

use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

pub use std::fs::TryLockError;

pub use nightshift_domain::ports::files::{
    Entries as ReadDir, Entry as DirEntry, Facts as Metadata, Kind as FileType, Permissions,
};
use nightshift_domain::ports::files::{Files, OpenFile, Opening, Taken};

use super::{clock, ports};
use crate::told_changes;

/// How often a file another process holds is looked at again.
const LOCK_LOOK: Duration = Duration::from_millis(50);

fn files() -> &'static dyn Files {
    ports().files.as_ref()
}

/// Hands on what came of a change at `path`, and tells it to those who keep what they read.
pub(super) fn told<T>(path: &Path, done: T) -> T {
    told_changes::changed(path);
    done
}

/// The bytes of the file at `path`.
///
/// # Errors
/// It cannot be read.
pub fn read(path: impl AsRef<Path>) -> io::Result<Vec<u8>> {
    files().read(path.as_ref())
}

/// The text of the file at `path`.
///
/// # Errors
/// It cannot be read, or is not text.
pub fn read_to_string(path: impl AsRef<Path>) -> io::Result<String> {
    files().read_text(path.as_ref())
}

/// Write `bytes` into the file at `path`, in place of what it held.
///
/// # Errors
/// It cannot be written.
pub fn write(path: impl AsRef<Path>, bytes: impl AsRef<[u8]>) -> io::Result<()> {
    told(path.as_ref(), files().write(path.as_ref(), bytes.as_ref()))
}

/// Copy the file `from` to `to`; gives the bytes copied.
///
/// # Errors
/// One of the two cannot be read or written.
pub fn copy(from: impl AsRef<Path>, to: impl AsRef<Path>) -> io::Result<u64> {
    told(to.as_ref(), files().copy(from.as_ref(), to.as_ref()))
}

/// What the disk says of `path`, a link followed.
///
/// # Errors
/// Nothing is there, or it cannot be asked.
pub fn metadata(path: impl AsRef<Path>) -> io::Result<Metadata> {
    files().facts(path.as_ref())
}

/// What the disk says of `path` itself, a link as a link.
///
/// # Errors
/// Nothing is there, or it cannot be asked.
pub fn symlink_metadata(path: impl AsRef<Path>) -> io::Result<Metadata> {
    files().own_facts(path.as_ref())
}

/// When what is at `path` was last written, a link followed; `None` when it cannot be asked.
#[must_use]
pub fn modified(path: impl AsRef<Path>) -> Option<std::time::SystemTime> {
    metadata(path).and_then(|found| found.modified()).ok()
}

/// As [`modified`], as a UNIX epoch.
#[must_use]
pub fn written_at(path: impl AsRef<Path>) -> Option<i64> {
    modified(path).and_then(super::clock::epoch_of)
}

/// The paths of everything right in the folder `folder`, in path order; none when it is not there.
///
/// # Errors
/// The folder is there but cannot be listed.
pub fn paths_in(folder: impl AsRef<Path>) -> io::Result<Vec<PathBuf>> {
    let listed = match read_dir(folder) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        listed => listed?,
    };
    let mut paths: Vec<PathBuf> = listed
        .map(|entry| entry.map(|e| e.path()))
        .collect::<io::Result<_>>()?;
    paths.sort();
    Ok(paths)
}

/// Take the file at `path` away; one that is gone already is as good.
///
/// # Errors
/// It is there and cannot be removed.
pub fn drop_file(path: impl AsRef<Path>) -> io::Result<()> {
    match remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// How long the file at `path` is, in bytes; none when it is not there or cannot be asked. This is
/// how far a file has grown, not the room it takes: that is `disk_use`'s to say.
#[must_use]
pub fn length(path: impl AsRef<Path>) -> u64 {
    metadata(path).map_or(0, |found| found.len())
}

/// What the folder `path` holds.
///
/// # Errors
/// It cannot be read.
pub fn read_dir(path: impl AsRef<Path>) -> io::Result<ReadDir> {
    files().entries(path.as_ref())
}

/// Gives `each` everything at and below `path`, in the order of the names, a link as itself.
///
/// # Errors
/// A file or a folder cannot be read; the message names it.
pub fn walk(path: &Path, mut each: impl FnMut(&Path, &Metadata)) -> io::Result<()> {
    let named =
        |at: &Path, e: io::Error| io::Error::new(e.kind(), format!("{}: {e}", at.display()));
    let mut waiting = vec![path.to_path_buf()];
    while let Some(at) = waiting.pop() {
        let found = symlink_metadata(&at).map_err(|e| named(&at, e))?;
        each(&at, &found);
        if found.is_dir() {
            let mut inside = read_dir(&at)
                .and_then(|all| all.map(|e| Ok(e?.path())).collect::<io::Result<Vec<_>>>())
                .map_err(|e| named(&at, e))?;
            inside.sort();
            waiting.extend(inside);
        }
    }
    Ok(())
}

/// Make the folder `path`.
///
/// # Errors
/// It is there already, or cannot be made.
pub fn create_dir(path: impl AsRef<Path>) -> io::Result<()> {
    told(path.as_ref(), files().make_folder(path.as_ref()))
}

/// Make the folder `path` with every folder above it.
///
/// # Errors
/// One cannot be made.
pub fn create_dir_all(path: impl AsRef<Path>) -> io::Result<()> {
    told(path.as_ref(), files().make_folders(path.as_ref()))
}

/// Remove the file or the link `path`.
///
/// # Errors
/// It is not there, or cannot be removed.
pub fn remove_file(path: impl AsRef<Path>) -> io::Result<()> {
    told(path.as_ref(), files().remove_file(path.as_ref()))
}

/// Remove the empty folder `path`.
///
/// # Errors
/// It holds something, or cannot be removed.
pub fn remove_dir(path: impl AsRef<Path>) -> io::Result<()> {
    told(path.as_ref(), files().remove_folder(path.as_ref()))
}

/// Remove the folder `path` with all it holds.
///
/// # Errors
/// Something in it cannot be removed.
pub fn remove_dir_all(path: impl AsRef<Path>) -> io::Result<()> {
    told(path.as_ref(), files().remove_folder_all(path.as_ref()))
}

/// Move `from` to `to`, on the same disk.
///
/// # Errors
/// It cannot be moved.
pub fn rename(from: impl AsRef<Path>, to: impl AsRef<Path>) -> io::Result<()> {
    let done = files().rename(from.as_ref(), to.as_ref());
    told(from.as_ref(), told(to.as_ref(), done))
}

/// `path` with every link followed, in the form a person and every other program read.
///
/// # Errors
/// The path cannot be resolved.
pub fn resolved(path: impl AsRef<Path>) -> io::Result<PathBuf> {
    files().resolve(path.as_ref())
}

/// `path` as [`resolved`] gives it, or as it is written when it cannot be resolved.
#[must_use]
pub fn resolved_or_same(path: &Path) -> PathBuf {
    resolved(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Where the link `path` leads.
///
/// # Errors
/// It is no link, or cannot be read.
pub fn read_link(path: impl AsRef<Path>) -> io::Result<PathBuf> {
    files().read_link(path.as_ref())
}

/// Make the link `link`, which leads to `to`.
///
/// # Errors
/// It cannot be made.
pub fn symlink(to: impl AsRef<Path>, link: impl AsRef<Path>) -> io::Result<()> {
    told(link.as_ref(), files().link(to.as_ref(), link.as_ref()))
}

/// Make at `to` the link that is at `from`, leading where it says.
///
/// # Errors
/// `from` is no link, or the system makes none.
pub fn copy_link(from: impl AsRef<Path>, to: impl AsRef<Path>) -> io::Result<()> {
    told(to.as_ref(), files().copy_link(from.as_ref(), to.as_ref()))
}

/// Give the file `file` the second name `name`.
///
/// # Errors
/// The name is taken, or the disk gives none.
pub fn hard_link(file: impl AsRef<Path>, name: impl AsRef<Path>) -> io::Result<()> {
    told(
        name.as_ref(),
        files().second_name(file.as_ref(), name.as_ref()),
    )
}

/// Set who may do what with `path`.
///
/// # Errors
/// It cannot be changed.
pub fn set_permissions(path: impl AsRef<Path>, to: Permissions) -> io::Result<()> {
    told(path.as_ref(), files().set_permissions(path.as_ref(), to))
}

/// Whether only the person who runs the program can have written the file at `path` and can read it,
/// as far as the system tells.
#[must_use]
pub fn is_private(path: impl AsRef<Path>) -> bool {
    files().is_private(path.as_ref())
}

/// What a path names on the disk.
pub trait OnDisk {
    /// Something is there, a link followed.
    fn is_there(&self) -> bool;
    /// Something has this name, be it a link that leads nowhere.
    fn is_named(&self) -> bool;
    /// A file is there, a link followed.
    fn holds_file(&self) -> bool;
    /// A folder is there, a link followed.
    fn holds_folder(&self) -> bool;
    /// It is a link itself.
    fn is_link(&self) -> bool;
}

impl OnDisk for Path {
    fn is_there(&self) -> bool {
        metadata(self).is_ok()
    }

    fn is_named(&self) -> bool {
        symlink_metadata(self).is_ok()
    }

    fn holds_file(&self) -> bool {
        metadata(self).is_ok_and(|found| found.is_file())
    }

    fn holds_folder(&self) -> bool {
        metadata(self).is_ok_and(|found| found.is_dir())
    }

    fn is_link(&self) -> bool {
        symlink_metadata(self).is_ok_and(|found| found.file_type().is_symlink())
    }
}

/// How a file is opened.
#[derive(Debug, Clone, Default)]
pub struct OpenOptions(Opening);

impl OpenOptions {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn read(&mut self, yes: bool) -> &mut Self {
        self.0.read = yes;
        self
    }

    pub fn write(&mut self, yes: bool) -> &mut Self {
        self.0.write = yes;
        self
    }

    pub fn append(&mut self, yes: bool) -> &mut Self {
        self.0.append = yes;
        self
    }

    pub fn truncate(&mut self, yes: bool) -> &mut Self {
        self.0.truncate = yes;
        self
    }

    pub fn create(&mut self, yes: bool) -> &mut Self {
        self.0.create = yes;
        self
    }

    pub fn create_new(&mut self, yes: bool) -> &mut Self {
        self.0.create_new = yes;
        self
    }

    /// Open the file at `path` this way.
    ///
    /// # Errors
    /// It cannot be opened.
    pub fn open(&self, path: impl AsRef<Path>) -> io::Result<File> {
        let opened = files().open(path.as_ref(), self.0).map(File);
        if self.0.write || self.0.append {
            return told(path.as_ref(), opened);
        }
        opened
    }
}

/// A file the program has open.
pub struct File(pub(super) Box<dyn OpenFile>);

impl File {
    #[must_use]
    pub fn options() -> OpenOptions {
        OpenOptions::new()
    }

    /// Open the file at `path` to read it.
    ///
    /// # Errors
    /// It cannot be opened.
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        Self::options().read(true).open(path)
    }

    /// Open the file at `path` to write it, empty.
    ///
    /// # Errors
    /// It cannot be made.
    pub fn create(path: impl AsRef<Path>) -> io::Result<Self> {
        Self::options()
            .write(true)
            .create(true)
            .truncate(true)
            .open(path)
    }

    /// # Errors
    /// The disk does not answer.
    pub fn metadata(&self) -> io::Result<Metadata> {
        self.0.facts()
    }

    /// The same open file once more.
    ///
    /// # Errors
    /// The system opens no more files.
    pub fn try_clone(&self) -> io::Result<Self> {
        self.0.again().map(Self)
    }

    /// Hold the file for this process alone, unless another holds it.
    ///
    /// # Errors
    /// Another holds it, or the disk keeps no such locks.
    pub fn try_lock(&self) -> Result<(), TryLockError> {
        self.taken(false)
    }

    /// As [`File::try_lock`], beside others that hold it the same way.
    ///
    /// # Errors
    /// Another holds it alone, or the disk keeps no such locks.
    pub fn try_lock_shared(&self) -> Result<(), TryLockError> {
        self.taken(true)
    }

    /// Wait until no other holds the file, and hold it for this process alone.
    ///
    /// # Errors
    /// The disk keeps no such locks.
    pub fn lock(&self) -> io::Result<()> {
        loop {
            match self.try_lock() {
                Ok(()) => return Ok(()),
                Err(TryLockError::WouldBlock) => clock::sleep(LOCK_LOOK),
                Err(TryLockError::Error(e)) => return Err(e),
            }
        }
    }

    fn taken(&self, shared: bool) -> Result<(), TryLockError> {
        match self.0.lock(shared) {
            Ok(Taken::Yes) => Ok(()),
            Ok(Taken::Held) => Err(TryLockError::WouldBlock),
            Err(e) => Err(TryLockError::Error(e)),
        }
    }

    /// # Errors
    /// The disk keeps no such time, or refuses it.
    pub fn set_modified(&self, at: SystemTime) -> io::Result<()> {
        self.0.set_modified(at)
    }

    /// Wait until what was written is on the disk.
    ///
    /// # Errors
    /// The disk refuses it.
    pub fn sync_all(&self) -> io::Result<()> {
        self.0.sync()
    }
}

impl Read for File {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        self.0.read(into)
    }
}

impl Write for File {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

impl Seek for File {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.0.seek(to)
    }
}
