//! Which file an open file is, whatever its path names by now.

use std::fs::File;
use std::io;

/// What tells one file from every other.
#[derive(Clone, Copy)]
pub struct Identity {
    /// The disk it is on, and its number there.
    pub which: (u64, u64),
    /// How many names it has; none once it was taken away.
    pub names: u64,
}

/// What the facts of a file say of it.
#[cfg(unix)]
pub fn told(found: &std::fs::Metadata) -> Identity {
    use std::os::unix::fs::MetadataExt as _;
    Identity {
        which: (found.dev(), found.ino()),
        names: found.nlink(),
    }
}

#[cfg(unix)]
pub fn of(file: &File) -> io::Result<Identity> {
    file.metadata().map(|found| told(&found))
}

#[cfg(windows)]
#[allow(unsafe_code)]
pub fn of(file: &File) -> io::Result<Identity> {
    use std::os::windows::io::AsRawHandle as _;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
    };
    let mut told = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: `file` is open, and `told` outlives the call that writes it.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &raw mut told) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let number = (u64::from(told.nFileIndexHigh) << 32) | u64::from(told.nFileIndexLow);
    Ok(Identity {
        which: (u64::from(told.dwVolumeSerialNumber), number),
        names: u64::from(told.nNumberOfLinks),
    })
}
