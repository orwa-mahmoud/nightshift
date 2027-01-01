//! The adapter for the system's Trash: the Trash of macOS, the Recycle Bin of Windows, and elsewhere the
//! folders that desktops agreed on.

use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::ports::trash::Trash;

#[cfg(all(unix, any(test, not(target_os = "macos"))))]
mod freedesktop;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(all(unix, not(target_os = "macos")))]
use freedesktop as sys;
#[cfg(target_os = "macos")]
use macos as sys;
#[cfg(windows)]
use windows as sys;

/// The Trash of the person who runs the program.
pub struct SystemTrash;

impl Trash for SystemTrash {
    fn takes(&self, path: &Path) -> bool {
        sys::takes(path)
    }

    fn put(&self, sets: &[Vec<PathBuf>]) -> Vec<io::Result<()>> {
        sys::put(sets)
    }
}

/// The folder at the top of the disk that holds `path`, when the system says what is on which disk.
#[cfg(unix)]
fn top_of_disk(path: &Path) -> Option<PathBuf> {
    use std::os::unix::fs::MetadataExt as _;
    let disk = |at: &Path| std::fs::symlink_metadata(at).ok().map(|facts| facts.dev());
    let of_path = disk(path)?;
    path.ancestors()
        .take_while(|above| disk(above) == Some(of_path))
        .last()
        .map(Path::to_path_buf)
}
