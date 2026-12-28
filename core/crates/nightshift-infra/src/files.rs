//! The adapter for the disk's files and folders.

use std::any::Any;
use std::fs::{self, File, Metadata, OpenOptions, TryLockError};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use nightshift_domain::ports::files::{
    Entries, Entry, Facts, Files, Kind, OpenFile, Opening, Permissions, Readers, Taken,
};

use crate::write;

/// The disk of the computer the program runs on.
pub struct Disk;

fn kind(of: fs::FileType) -> Kind {
    if of.is_symlink() {
        Kind::Link
    } else if of.is_dir() {
        Kind::Folder
    } else if of.is_file() {
        Kind::File
    } else {
        Kind::Other
    }
}

#[cfg(unix)]
fn permissions(of: &Metadata) -> Permissions {
    use std::os::unix::fs::PermissionsExt as _;
    let all = of.permissions();
    Permissions {
        mode: Some(all.mode()),
        readonly: all.readonly(),
    }
}

#[cfg(not(unix))]
fn permissions(of: &Metadata) -> Permissions {
    Permissions {
        mode: None,
        readonly: of.permissions().readonly(),
    }
}

fn facts(of: &Metadata) -> Facts {
    Facts {
        kind: kind(of.file_type()),
        len: of.len(),
        permissions: permissions(of),
        modified: of.modified().ok(),
        created: of.created().ok(),
    }
}

/// `path` resolved as `std::fs::canonicalize` resolves it, in the form a person and every other
/// program read: on Windows without the `\\?\` in front that canonicalizing adds, wherever the
/// plain form names the same place.
///
/// # Errors
/// The path cannot be resolved.
pub fn resolved<P: AsRef<Path>>(path: P) -> io::Result<PathBuf> {
    fs::canonicalize(path).map(|p| {
        if cfg!(windows) {
            PathBuf::from(plain_form(&p.to_string_lossy()))
        } else {
            p
        }
    })
}

/// A Windows path without its `\\?\` prefix: `\\?\C:\x` is `C:\x` and `\\?\UNC\s\x` is `\\s\x`.
fn plain_form(path: &str) -> String {
    if let Some(share) = path.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{share}");
    }
    match path.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => rest.to_owned(),
        _ => path.to_owned(),
    }
}

#[cfg(unix)]
fn is_private(path: &Path) -> bool {
    use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
    let owner = |p: &Path| fs::metadata(p).map(|m| m.uid());
    fs::symlink_metadata(path).is_ok_and(|m| {
        m.is_file()
            && m.permissions().mode().trailing_zeros() >= 6
            && path
                .parent()
                .is_some_and(|folder| owner(folder).is_ok_and(|uid| uid == m.uid()))
    })
}

/// On Windows the person's folder and the file's own access list keep others out.
#[cfg(not(unix))]
fn is_private(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_file())
}

/// A file this program has open.
pub(crate) struct Opened(pub File);

impl Read for Opened {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        self.0.read(into)
    }
}

impl Write for Opened {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

impl Seek for Opened {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.0.seek(to)
    }
}

impl OpenFile for Opened {
    fn facts(&self) -> io::Result<Facts> {
        self.0.metadata().map(|m| facts(&m))
    }

    fn again(&self) -> io::Result<Box<dyn OpenFile>> {
        Ok(Box::new(Self(self.0.try_clone()?)))
    }

    fn lock(&self, shared: bool) -> io::Result<Taken> {
        let asked = if shared {
            self.0.try_lock_shared()
        } else {
            self.0.try_lock()
        };
        match asked {
            Ok(()) => Ok(Taken::Yes),
            Err(TryLockError::WouldBlock) => Ok(Taken::Held),
            Err(TryLockError::Error(e)) => Err(e),
        }
    }

    fn set_modified(&self, at: SystemTime) -> io::Result<()> {
        self.0.set_modified(at)
    }

    fn sync(&self) -> io::Result<()> {
        self.0.sync_all()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[cfg(unix)]
fn allow(path: &Path, to: Permissions) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    let all = match to.mode {
        Some(mode) => fs::Permissions::from_mode(mode),
        None => writable(path, to)?,
    };
    fs::set_permissions(path, all)
}

#[cfg(not(unix))]
fn allow(path: &Path, to: Permissions) -> io::Result<()> {
    fs::set_permissions(path, writable(path, to)?)
}

/// The permissions the file at `path` has, writable or not as `to` says.
fn writable(path: &Path, to: Permissions) -> io::Result<fs::Permissions> {
    let mut all = fs::metadata(path)?.permissions();
    all.set_readonly(to.readonly);
    Ok(all)
}

#[cfg(unix)]
fn link(to: &Path, link: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(to, link)
}

/// Windows keeps apart a link to a folder and one to a file. A link that leads nowhere is a file's.
#[cfg(windows)]
fn link(to: &Path, link: &Path) -> io::Result<()> {
    if link.parent().unwrap_or(link).join(to).is_dir() {
        std::os::windows::fs::symlink_dir(to, link)
    } else {
        std::os::windows::fs::symlink_file(to, link)
    }
}

#[cfg(unix)]
fn copy_link(from: &Path, to: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(fs::read_link(from)?, to)
}

#[cfg(windows)]
fn copy_link(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::fs::{symlink_dir, symlink_file, FileTypeExt as _};
    let target = fs::read_link(from)?;
    if fs::symlink_metadata(from)?.file_type().is_symlink_dir() {
        symlink_dir(target, to)
    } else {
        symlink_file(target, to)
    }
}

impl Files for Disk {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        fs::read(path)
    }

    fn read_text(&self, path: &Path) -> io::Result<String> {
        fs::read_to_string(path)
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        fs::write(path, bytes)
    }

    fn replace(&self, path: &Path, bytes: &[u8], readers: Readers) -> io::Result<()> {
        match readers {
            Readers::Anyone => write::replace_bytes(path, bytes),
            Readers::Owner => write::replace_private_bytes(path, bytes),
        }
    }

    fn copy_whole(&self, from: &Path, to: &Path) -> io::Result<()> {
        write::copy(from, to)
    }

    fn copy(&self, from: &Path, to: &Path) -> io::Result<u64> {
        fs::copy(from, to)
    }

    fn facts(&self, path: &Path) -> io::Result<Facts> {
        fs::metadata(path).map(|m| facts(&m))
    }

    fn own_facts(&self, path: &Path) -> io::Result<Facts> {
        fs::symlink_metadata(path).map(|m| facts(&m))
    }

    fn entries(&self, folder: &Path) -> io::Result<Entries> {
        let all = fs::read_dir(folder)?;
        Ok(Box::new(all.map(|entry| {
            entry.map(|e| Entry {
                path: e.path(),
                kind: e.file_type().map(kind).map_err(|e| e.kind()),
            })
        })))
    }

    fn make_folder(&self, path: &Path) -> io::Result<()> {
        fs::create_dir(path)
    }

    fn make_folders(&self, path: &Path) -> io::Result<()> {
        fs::create_dir_all(path)
    }

    fn remove_file(&self, path: &Path) -> io::Result<()> {
        fs::remove_file(path)
    }

    fn remove_folder(&self, path: &Path) -> io::Result<()> {
        fs::remove_dir(path)
    }

    fn remove_folder_all(&self, path: &Path) -> io::Result<()> {
        fs::remove_dir_all(path)
    }

    fn drop_path(&self, path: &Path) -> io::Result<()> {
        write::drop_path(path)
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        fs::rename(from, to)
    }

    fn resolve(&self, path: &Path) -> io::Result<PathBuf> {
        resolved(path)
    }

    fn read_link(&self, path: &Path) -> io::Result<PathBuf> {
        fs::read_link(path)
    }

    fn link(&self, to: &Path, at: &Path) -> io::Result<()> {
        link(to, at)
    }

    fn copy_link(&self, from: &Path, to: &Path) -> io::Result<()> {
        copy_link(from, to)
    }

    fn second_name(&self, file: &Path, name: &Path) -> io::Result<()> {
        fs::hard_link(file, name)
    }

    fn is_private(&self, path: &Path) -> bool {
        is_private(path)
    }

    fn set_permissions(&self, path: &Path, to: Permissions) -> io::Result<()> {
        allow(path, to)
    }

    fn open(&self, path: &Path, how: Opening) -> io::Result<Box<dyn OpenFile>> {
        let file = OpenOptions::new()
            .read(how.read)
            .write(how.write)
            .append(how.append)
            .truncate(how.truncate)
            .create(how.create)
            .create_new(how.create_new)
            .open(path)?;
        Ok(Box::new(Opened(file)))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_resolved_windows_path_reads_in_its_plain_form() {
        assert_eq!(super::plain_form(r"\\?\C:\Temp\harbor"), r"C:\Temp\harbor");
        assert_eq!(
            super::plain_form(r"\\?\UNC\server\share\x"),
            r"\\server\share\x"
        );
        assert_eq!(super::plain_form(r"\\?\Volume{1}\x"), r"\\?\Volume{1}\x");
    }
}
