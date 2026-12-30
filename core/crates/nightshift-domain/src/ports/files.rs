//! The files and folders on the disk.

use std::any::Any;
use std::io::{self, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// What stands at a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    File,
    Folder,
    Link,
    /// A pipe, a socket or a device.
    Other,
}

impl Kind {
    #[must_use]
    pub fn is_file(self) -> bool {
        self == Self::File
    }

    #[must_use]
    pub fn is_dir(self) -> bool {
        self == Self::Folder
    }

    #[must_use]
    pub fn is_symlink(self) -> bool {
        self == Self::Link
    }
}

/// Who may do what with a file, as the system keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Permissions {
    /// The bits of a Unix file.
    pub mode: Option<u32>,
    pub readonly: bool,
}

impl Permissions {
    #[must_use]
    pub fn readonly(self) -> bool {
        self.readonly
    }

    /// Whether someone may run the file. A system that keeps no such bit lets everyone.
    #[must_use]
    pub fn may_run(self) -> bool {
        const RUN: u32 = 0o111;
        self.mode.is_none_or(|mode| mode & RUN != 0)
    }
}

/// What the disk says about one file or folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    pub kind: Kind,
    pub len: u64,
    pub permissions: Permissions,
    pub modified: Option<SystemTime>,
    pub created: Option<SystemTime>,
}

/// A time this disk does not keep.
fn kept(time: Option<SystemTime>) -> io::Result<SystemTime> {
    time.ok_or_else(|| io::Error::new(io::ErrorKind::Unsupported, "the disk keeps no such time"))
}

impl Facts {
    #[must_use]
    pub fn is_file(&self) -> bool {
        self.kind.is_file()
    }

    #[must_use]
    pub fn is_dir(&self) -> bool {
        self.kind.is_dir()
    }

    #[must_use]
    pub fn is_symlink(&self) -> bool {
        self.kind.is_symlink()
    }

    #[must_use]
    pub fn file_type(&self) -> Kind {
        self.kind
    }

    /// How many bytes the file holds: whether it changed, never the room it takes.
    #[allow(clippy::len_without_is_empty)] // A folder has a length too, and none of them is "empty".
    #[must_use]
    pub fn len(&self) -> u64 {
        self.len
    }

    #[must_use]
    pub fn permissions(&self) -> Permissions {
        self.permissions
    }

    /// When it last changed.
    ///
    /// # Errors
    /// The disk does not keep that.
    pub fn modified(&self) -> io::Result<SystemTime> {
        kept(self.modified)
    }

    /// When it was made.
    ///
    /// # Errors
    /// The disk does not keep that.
    pub fn created(&self) -> io::Result<SystemTime> {
        kept(self.created)
    }
}

/// One thing in a folder.
#[derive(Debug, Clone)]
pub struct Entry {
    pub path: PathBuf,
    /// What it is, or why that could not be read.
    pub kind: Result<Kind, io::ErrorKind>,
}

impl Entry {
    #[must_use]
    pub fn path(&self) -> PathBuf {
        self.path.clone()
    }

    #[must_use]
    pub fn file_name(&self) -> std::ffi::OsString {
        self.path.file_name().unwrap_or_default().to_owned()
    }

    /// What it is, a link itself and not what it leads to.
    ///
    /// # Errors
    /// The disk did not say.
    pub fn file_type(&self) -> io::Result<Kind> {
        self.kind.map_err(io::Error::from)
    }
}

/// What a folder holds, read as it is asked for.
pub type Entries = Box<dyn Iterator<Item = io::Result<Entry>>>;

/// How a file is opened.
#[allow(clippy::struct_excessive_bools)] // The system takes each of these on its own.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Opening {
    pub read: bool,
    pub write: bool,
    pub append: bool,
    pub truncate: bool,
    pub create: bool,
    pub create_new: bool,
}

/// Whether a lock on an open file was taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Taken {
    Yes,
    /// Someone else holds it.
    Held,
}

/// An open file.
pub trait OpenFile: Read + Write + Seek + Send + Sync {
    /// What the disk says about it.
    ///
    /// # Errors
    /// It cannot be read.
    fn facts(&self) -> io::Result<Facts>;
    /// The same open file once more.
    ///
    /// # Errors
    /// The system has no room for another.
    fn again(&self) -> io::Result<Box<dyn OpenFile>>;
    /// Take the system's lock on it, which ends with the program. A disk without such locks answers
    /// an error of the kind [`io::ErrorKind::Unsupported`].
    ///
    /// # Errors
    /// The lock cannot be asked for.
    fn lock(&self, shared: bool) -> io::Result<Taken>;
    /// Say when it last changed.
    ///
    /// # Errors
    /// The disk refuses.
    fn set_modified(&self, at: SystemTime) -> io::Result<()>;
    /// Wait until what was written is on the disk.
    ///
    /// # Errors
    /// It did not get there.
    fn sync(&self) -> io::Result<()>;
    /// The adapter's own file, to hand to a program it starts.
    fn as_any(&self) -> &dyn Any;
}

/// How a whole file is put in its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Readers {
    /// Whoever the system lets read a new file.
    Anyone,
    /// Its owner alone.
    Owner,
}

/// The files and folders of the disk.
pub trait Files: Send + Sync {
    /// The whole of a file.
    ///
    /// # Errors
    /// It cannot be read.
    fn read(&self, path: &Path) -> io::Result<Vec<u8>>;
    /// The whole of a text file.
    ///
    /// # Errors
    /// It cannot be read, or is not text.
    fn read_text(&self, path: &Path) -> io::Result<String>;
    /// Write a file where it stands, making it when it is not there.
    ///
    /// # Errors
    /// It cannot be written.
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()>;
    /// Put a whole file in its place in one step, so no reader sees half of it. A link there is
    /// refused.
    ///
    /// # Errors
    /// A link stands there, or the file cannot be written or moved in.
    fn replace(&self, path: &Path, bytes: &[u8], readers: Readers) -> io::Result<()>;
    /// Copy a file with its permissions into its place in one step. A link there is refused.
    ///
    /// # Errors
    /// A link stands there, or the file cannot be copied or moved in.
    fn copy_whole(&self, from: &Path, to: &Path) -> io::Result<()>;
    /// Copy a file with its permissions; the bytes copied.
    ///
    /// # Errors
    /// It cannot be read or written.
    fn copy(&self, from: &Path, to: &Path) -> io::Result<u64>;
    /// What stands at `path`, or where a link there leads.
    ///
    /// # Errors
    /// Nothing is there, or it cannot be read.
    fn facts(&self, path: &Path) -> io::Result<Facts>;
    /// What stands at `path`, a link itself and not what it leads to.
    ///
    /// # Errors
    /// Nothing is there, or it cannot be read.
    fn own_facts(&self, path: &Path) -> io::Result<Facts>;
    /// What a folder holds, in no order.
    ///
    /// # Errors
    /// It is no folder, or cannot be read.
    fn entries(&self, folder: &Path) -> io::Result<Entries>;
    /// Make a folder in one that is there.
    ///
    /// # Errors
    /// Something is there already, or it cannot be made.
    fn make_folder(&self, path: &Path) -> io::Result<()>;
    /// Make a folder and those above it that are missing.
    ///
    /// # Errors
    /// One cannot be made.
    fn make_folders(&self, path: &Path) -> io::Result<()>;
    /// Remove a file or a link.
    ///
    /// # Errors
    /// It is not there or cannot be removed.
    fn remove_file(&self, path: &Path) -> io::Result<()>;
    /// Remove a folder that holds nothing.
    ///
    /// # Errors
    /// It holds something, is not there or cannot be removed.
    fn remove_folder(&self, path: &Path) -> io::Result<()>;
    /// Remove a folder with everything in it.
    ///
    /// # Errors
    /// It is not there, or something in it cannot be removed.
    fn remove_folder_all(&self, path: &Path) -> io::Result<()>;
    /// Remove whatever stands at `path`, a link itself and not what it leads to. Nothing there is
    /// fine.
    ///
    /// # Errors
    /// It cannot be removed.
    fn drop_path(&self, path: &Path) -> io::Result<()>;
    /// Move a file or folder on the same disk.
    ///
    /// # Errors
    /// It cannot be moved.
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
    /// The path with every link in it followed.
    ///
    /// # Errors
    /// A part of it is not there.
    fn resolve(&self, path: &Path) -> io::Result<PathBuf>;
    /// Where a link leads, as it was written.
    ///
    /// # Errors
    /// It is no link, or cannot be read.
    fn read_link(&self, path: &Path) -> io::Result<PathBuf>;
    /// Make a link at `link` that leads to `to`.
    ///
    /// # Errors
    /// It cannot be made.
    fn link(&self, to: &Path, link: &Path) -> io::Result<()>;
    /// Make at `to` the link that is at `from`, leading where it says, of the same kind.
    ///
    /// # Errors
    /// `from` is no link, or the system makes none.
    fn copy_link(&self, from: &Path, to: &Path) -> io::Result<()>;
    /// Give a file a second name.
    ///
    /// # Errors
    /// The name is taken, or the disk has no second names.
    fn second_name(&self, file: &Path, name: &Path) -> io::Result<()>;
    /// Say who may do what with a file.
    ///
    /// # Errors
    /// The disk refuses.
    fn set_permissions(&self, path: &Path, to: Permissions) -> io::Result<()>;
    /// Whether only the person who runs the program can have written the file at `path` and can read
    /// it, as far as the system tells: false for a link, and for a file of another owner than its folder.
    fn is_private(&self, path: &Path) -> bool;
    /// Open a file.
    ///
    /// # Errors
    /// It cannot be opened that way.
    fn open(&self, path: &Path, how: Opening) -> io::Result<Box<dyn OpenFile>>;
}
