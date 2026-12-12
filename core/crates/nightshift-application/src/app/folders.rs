//! The folder picker: a browser cannot hand over a real path, so the server lists folders. It
//! lists; it never writes.

use std::path::{Path, PathBuf};

/// The most subfolders listed for one folder; past that the listing says it was cut.
pub const LIST_LIMIT: usize = 500;

/// One folder a person can pick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub path: String,
    /// The folder already holds Nightshift's records.
    pub has_nightshift: bool,
}

/// A folder's subfolders and where to go up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    pub path: String,
    pub parent: Option<String>,
    pub home: String,
    pub entries: Vec<Entry>,
    /// The folder held more subfolders than the listing shows.
    pub cut: bool,
}

/// A typed or pasted folder as an absolute path: `~` is the person's home; a relative path, an
/// empty one or one holding a null character is refused in words a person reads.
///
/// # Errors
/// The input names no absolute folder.
pub fn resolve(input: &str, home: &Path) -> Result<PathBuf, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("name a folder".into());
    }
    if trimmed.contains('\0') {
        return Err("a folder path cannot hold a null character".into());
    }
    let expanded = if trimmed == "~" {
        home.to_path_buf()
    } else if let Some(rest) = trimmed.strip_prefix("~/") {
        home.join(rest)
    } else {
        PathBuf::from(trimmed)
    };
    if !expanded.is_absolute() {
        return Err(format!("give the whole path from the top, not {trimmed}"));
    }
    Ok(expanded.components().collect())
}

/// The visible subfolders of `path` (or of the home folder), sorted by name.
///
/// # Errors
/// The input names no absolute folder, or the folder cannot be read.
pub fn list(path: Option<&str>, home: &Path) -> Result<Listing, String> {
    let folder = resolve(path.unwrap_or(&home.display().to_string()), home)?;
    let mut names: Vec<String> = std::fs::read_dir(&folder)
        .map_err(|e| format!("the folder {} cannot be read: {e}", folder.display()))?
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.'))
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    let cut = names.len() > LIST_LIMIT;
    let entries = names
        .into_iter()
        .take(LIST_LIMIT)
        .map(|name| {
            let p = folder.join(&name);
            Entry {
                has_nightshift: p.join(nightshift_domain::layout::STATE_FOLDER).is_dir(),
                path: p.display().to_string(),
                name,
            }
        })
        .collect();
    let parent = folder
        .parent()
        .filter(|p| *p != folder)
        .map(|p| p.display().to_string());
    Ok(Listing {
        path: folder.display().to_string(),
        parent,
        home: home.display().to_string(),
        entries,
        cut,
    })
}
