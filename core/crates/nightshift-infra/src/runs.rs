//! Claiming a run's folder under `runs/`, named by `runs.layout` from the date, the shift and its
//! name, and tagged on a site that shares its receipts so teammates' runs never meet.

use std::fs;
use std::io;
use std::path::PathBuf;

use crate::decisions::ParkNotice;
use crate::rules_loader::{load, Strictness};
use crate::site::Site;

/// The names of the runs still live, in name order; none in a workspace that keeps one shift.
#[must_use]
pub fn names(site: &Site) -> Vec<String> {
    let dir = site.state().root().join("runs");
    let mut names: Vec<String> = fs::read_dir(dir).map_or_default(|e| {
        e.filter_map(Result::ok)
            .filter(|e| e.path().is_dir())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| !n.starts_with('.'))
            .collect()
    });
    names.sort();
    names
}

/// How run folders are named: `date`, `shift`, `name` or `date-name`; `name` unless the rules say.
#[must_use]
pub fn layout(site: &Site) -> String {
    let v = site
        .path("rules")
        .filter(|r| r.is_file())
        .and_then(|_| load(site, Strictness::Lenient, &ParkNotice).ok())
        .and_then(|r| r.get_in("runs", "layout"))
        .unwrap_or_default();
    if matches!(v.as_str(), "date" | "shift" | "name" | "date-name") {
        v
    } else {
        "name".to_owned()
    }
}

/// Claim a run folder for the shift `id` named `name` on `date`, and return it.
///
/// # Errors
/// `runs/` is a link, or the folder could not be made.
pub fn claim(site: &Site, date: &str, id: &str, name: &str) -> io::Result<PathBuf> {
    let root = site.state().root().join("runs");
    if fs::symlink_metadata(&root).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(io::Error::other(format!("{} is a symlink", root.display())));
    }
    fs::create_dir_all(&root)?;
    let tag = if crate::archive::site_shares(site, "receipts") {
        crate::archive::share_tag()
    } else {
        String::new()
    };
    let id = if id.is_empty() { "unknown" } else { id };
    let dir = crate::archive::named_dir(&root, &layout(site), date, id, name, &tag)?;
    if fs::symlink_metadata(&dir).is_err() {
        fs::create_dir_all(&dir)?;
        fs::write(dir.join(".shift-id"), format!("{id}\n"))?;
    }
    Ok(dir)
}
