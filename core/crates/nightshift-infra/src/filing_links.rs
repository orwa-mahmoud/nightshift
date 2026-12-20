//! Paths and links while a shift's folder is filed: where a path is, as links are written, and
//! whether a link stands on the way to it.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::carry::Move;

/// A path written as links are, with `/` between its folders and none at either end.
#[must_use]
pub fn place(path: &Path) -> String {
    let text = path
        .to_string_lossy()
        .replace(std::path::MAIN_SEPARATOR, "/");
    text.trim_matches('/').to_owned()
}

/// The move of the folder `from` to `to`, for the links that follow it.
#[must_use]
pub fn moving(from: &Path, to: &Path) -> Move {
    Move {
        from: place(from),
        to: place(to),
    }
}

#[must_use]
pub fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

/// The first link among `path` and the folders above it, up to `root`; for a path outside `root`,
/// `path` itself when it is one.
#[must_use]
pub fn link_on_the_way(root: &Path, path: &Path) -> Option<PathBuf> {
    let Ok(rel) = path.strip_prefix(root) else {
        return is_link(path).then(|| path.to_path_buf());
    };
    let mut at = root.to_path_buf();
    rel.components().find_map(|part| {
        at.push(part);
        is_link(&at).then(|| at.clone())
    })
}
