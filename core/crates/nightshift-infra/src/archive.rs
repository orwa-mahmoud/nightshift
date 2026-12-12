//! Where filed shifts live: the archive root, a folder inside `.nightshift/` that no live record
//! shares.

use std::fs;
use std::path::{Path, PathBuf};

use crate::prefs::pref;
use crate::site::Site;

/// A nested path under the state folder, refused when any part is empty, hidden or a link, an
/// existing part is not a folder, or the deepest existing part resolves outside the state folder.
#[must_use]
pub fn state_path(ns: &Path, rel: &str) -> Option<PathBuf> {
    if rel.is_empty() || rel == "." || rel.starts_with('/') || rel.starts_with('~') {
        return None;
    }
    let mut path = ns.to_path_buf();
    let mut deepest = ns.to_path_buf();
    for comp in rel.split('/') {
        if comp.is_empty() || comp.starts_with('.') {
            return None;
        }
        path.push(comp);
        let meta = fs::symlink_metadata(&path);
        if meta.as_ref().is_ok_and(|m| m.file_type().is_symlink()) {
            return None;
        }
        if path.exists() {
            if !path.is_dir() {
                return None;
            }
            deepest.clone_from(&path);
        }
    }
    let canon_ns = fs::canonicalize(ns).ok()?;
    let canon_deep = fs::canonicalize(&deepest).ok()?;
    canon_deep.starts_with(&canon_ns).then_some(path)
}

/// The archive root, or `None` when its setting names a live record's folder or a path outside
/// the state folder.
#[must_use]
pub fn root(site: &Site) -> Option<PathBuf> {
    let mut name = pref(site, "archive", "root");
    if name.is_empty() {
        name = site.layout().relative("archive", "")?;
    }
    for key in ["receipts", "inbox", "staging", "product", "run"] {
        let Some(live) = site.layout().relative(key, "") else {
            continue;
        };
        if name == live || name.starts_with(&format!("{live}/")) {
            return None;
        }
    }
    state_path(site.state().root(), &name)
}
