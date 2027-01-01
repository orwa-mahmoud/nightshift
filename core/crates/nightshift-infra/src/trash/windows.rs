//! The Recycle Bin of Windows. Each `unsafe` block is one call into the Windows API, with arguments
//! that live for the length of the call.

use std::io;
use std::os::windows::ffi::OsStrExt as _;
use std::path::{Component, Path, PathBuf, Prefix};

use crate::open_files::held_in;
use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
use windows_sys::Win32::UI::Shell::{
    SHFileOperationW, SHQueryRecycleBinW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI,
    FOF_SILENT, FOF_WANTNUKEWARNING, FO_DELETE, SHFILEOPSTRUCTW, SHQUERYRBINFO,
};

/// What `GetDriveTypeW` answers for a disk built into the computer. Others may have no bin, and what
/// is thrown away there is gone.
const FIXED: u32 = 3;
const DONE: i32 = 0;

/// The root of the disk that `path` is on, such as `C:\`.
fn disk_of(path: &Path) -> Option<String> {
    match path.components().next()? {
        Component::Prefix(first) => match first.kind() {
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
                Some(format!("{}:\\", char::from(letter)))
            }
            _ => None,
        },
        _ => None,
    }
}

#[allow(unsafe_code)]
pub fn takes(path: &Path) -> bool {
    let Some(disk) = disk_of(path) else {
        return false;
    };
    let root: Vec<u16> = disk.encode_utf16().chain([0]).collect();
    // SAFETY: `root` ends in a zero and outlives the call.
    if unsafe { GetDriveTypeW(root.as_ptr()) } != FIXED {
        return false;
    }
    // SAFETY: an all-zero SHQUERYRBINFO is a valid value of this plain C struct.
    let mut found: SHQUERYRBINFO = unsafe { std::mem::zeroed() };
    found.cbSize = u32::try_from(size_of::<SHQUERYRBINFO>()).unwrap_or_default();
    // SAFETY: `root` ends in a zero, and `found` with its size set outlives the call.
    unsafe { SHQueryRecycleBinW(root.as_ptr(), &raw mut found) == DONE }
}

pub fn put(sets: &[Vec<PathBuf>]) -> Vec<io::Result<()>> {
    sets.iter().map(|set| put_whole(set)).collect()
}

/// Moves `set` at once. What is open elsewhere is looked for first, since the bin does not say under
/// which name it keeps a thing, so that nothing could be put back.
fn put_whole(set: &[PathBuf]) -> io::Result<()> {
    for path in set {
        if path.is_dir() {
            if let Some(held) = held_in(path) {
                let by = held.by.as_deref().unwrap_or("another program");
                return Err(io::Error::other(format!(
                    "{} is open in {by}",
                    held.file.display()
                )));
            }
        } else {
            // Given the name it has, a file stays as it is, and one that may not be moved refuses.
            std::fs::rename(path, path)
                .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))?;
        }
    }
    recycle(set)
}

#[allow(unsafe_code)]
fn recycle(set: &[PathBuf]) -> io::Result<()> {
    // Each path ends in a zero, and the list in another.
    let names: Vec<u16> = set
        .iter()
        .flat_map(|path| path.as_os_str().encode_wide().chain([0]))
        .chain([0])
        .collect();
    // SAFETY: an all-zero SHFILEOPSTRUCTW is a valid value of this plain C struct.
    let mut asked: SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
    asked.wFunc = FO_DELETE;
    asked.pFrom = names.as_ptr();
    // Where the bin would not take it, the system asks the person before it is gone for good.
    let how = FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT | FOF_WANTNUKEWARNING;
    asked.fFlags = u16::try_from(how).unwrap_or_default();
    // SAFETY: `names` is a list that ends in two zeros, and both it and `asked` outlive the call.
    let answer = unsafe { SHFileOperationW(&raw mut asked) };
    if answer != DONE {
        return Err(io::Error::other(format!(
            "the Recycle Bin did not take it (code {answer})"
        )));
    }
    if asked.fAnyOperationsAborted != 0 {
        return Err(io::Error::other("the move to the Recycle Bin was stopped"));
    }
    Ok(())
}
