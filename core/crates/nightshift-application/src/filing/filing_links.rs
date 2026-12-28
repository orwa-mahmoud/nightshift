//! Paths and links while a shift's folder is filed: where a path is, as links are written, and
//! whether a link stands on the way to it.

use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use nightshift_domain::carry::Move;

/// A path written as links are, with `/` between its folders and none at either end.
#[must_use]
pub fn place(path: &Path) -> String {
    let text = crate::project::paths::shown(path);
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

/// The first link among `path` and the folders above it, up to `root`; for a path outside `root`,
/// `path` itself when it is one.
#[must_use]
pub fn link_on_the_way(root: &Path, path: &Path) -> Option<PathBuf> {
    let Ok(rel) = path.strip_prefix(root) else {
        return path.is_link().then(|| path.to_path_buf());
    };
    let mut at = root.to_path_buf();
    rel.components().find_map(|part| {
        at.push(part);
        at.is_link().then(|| at.clone())
    })
}
