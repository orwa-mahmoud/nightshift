//! The folder picker: a browser cannot hand over a real path, so the server lists folders. It
//! lists; it never writes.

use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use super::projects::Ids;

/// One folder a person can pick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub path: String,
    /// The folder already holds Nightshift's records.
    pub has_nightshift: bool,
    /// The id of the listed project the folder is.
    pub project: Option<String>,
}

/// One file a person can pick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub name: String,
    pub path: String,
}

/// A folder's subfolders and where to go up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    pub path: String,
    pub parent: Option<String>,
    pub home: String,
    /// The id of the listed project the folder itself is.
    pub project: Option<String>,
    pub entries: Vec<Entry>,
    /// Its files; `None` when they were not asked for.
    pub files: Option<Vec<File>>,
}

/// A typed or pasted folder with `~` as the person's home; an empty one or one holding a null
/// character is refused in words a person reads.
fn typed(input: &str, home: &Path) -> Result<PathBuf, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("name a folder".into());
    }
    if trimmed.contains('\0') {
        return Err("a folder path cannot hold a null character".into());
    }
    Ok(if trimmed == "~" {
        home.to_path_buf()
    } else if let Some(rest) = trimmed.strip_prefix("~/") {
        home.join(rest)
    } else {
        PathBuf::from(trimmed)
    })
}

/// A typed or pasted folder as an absolute path: `~` is the person's home; a relative path, an
/// empty one or one holding a null character is refused in words a person reads.
///
/// # Errors
/// The input names no absolute folder.
pub fn resolve(input: &str, home: &Path) -> Result<PathBuf, String> {
    let folder = typed(input, home)?;
    if !folder.is_absolute() {
        return Err(format!(
            "give the whole path from the top, not {}",
            input.trim()
        ));
    }
    Ok(folder.components().collect())
}

/// A typed or pasted folder for the records of `project`, as an absolute path: a name, or a path
/// without its top, is in the project; a whole path, or one from `~`, is anywhere.
///
/// # Errors
/// The input names no folder, or holds a character that no list of folders keeps.
pub fn resolve_in(project: &Path, input: &str, home: &Path) -> Result<PathBuf, String> {
    let folder = typed(input, home)?;
    if input.trim().contains(char::is_control) {
        return Err("a folder path cannot hold a line break or a tab".into());
    }
    Ok(crate::project::paths::tidy(&project.join(folder)))
}

/// The names in `folder` that `wanted` takes, sorted without regard to case.
fn names(
    folder: &Path,
    wanted: impl Fn(&crate::system::fs::DirEntry, &str) -> bool,
) -> Result<Vec<String>, String> {
    let mut names: Vec<String> = crate::system::fs::read_dir(folder)
        .map_err(|e| format!("the folder {} cannot be read: {e}", folder.display()))?
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            wanted(&e, &name).then_some(name)
        })
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    Ok(names)
}

/// The visible subfolders of `path` (or of the home folder), sorted by name. With `files`, its files
/// too, and what is hidden of both: a file to pick is often one such as `.env.test`.
///
/// # Errors
/// The input names no absolute folder, or the folder cannot be read.
pub fn list(path: Option<&str>, files: bool, home: &Path) -> Result<Listing, String> {
    let folder = resolve(path.unwrap_or(&home.display().to_string()), home)?;
    let ids = Ids::read();
    let entries = names(&folder, |e, name| {
        (files || !name.starts_with('.'))
            && e.file_type()
                .is_ok_and(nightshift_domain::ports::files::Kind::is_dir)
    })?
    .into_iter()
    .map(|name| {
        let p = folder.join(&name);
        let path = p.display().to_string();
        Entry {
            has_nightshift: crate::project::workspace::records_folder(&p).holds_folder(),
            project: ids.of_folder(&path),
            path,
            name,
        }
    })
    .collect();
    let files = files
        .then(|| names(&folder, |e, _| e.path().holds_file()))
        .transpose()?
        .map(|names| {
            names
                .into_iter()
                .map(|name| File {
                    path: folder.join(&name).display().to_string(),
                    name,
                })
                .collect()
        });
    let parent = folder
        .parent()
        .filter(|p| *p != folder)
        .map(|p| p.display().to_string());
    let path = folder.display().to_string();
    Ok(Listing {
        project: ids.of_folder(&path),
        path,
        parent,
        home: home.display().to_string(),
        entries,
        files,
    })
}

#[cfg(test)]
mod tests {
    use super::resolve_in;
    use std::path::Path;

    #[test]
    fn a_typed_records_folder_is_in_the_project_unless_it_names_its_top() {
        let (project, home) = (Path::new("/work/harbor"), Path::new("/home/ada"));
        for (typed, folder) in [
            ("night-notes", "/work/harbor/night-notes"),
            (" notes/night/ ", "/work/harbor/notes/night"),
            ("../shared/harbor", "/work/shared/harbor"),
            ("~/kept/harbor", "/home/ada/kept/harbor"),
            ("/kept/harbor", "/kept/harbor"),
        ] {
            assert_eq!(
                resolve_in(project, typed, home).as_deref(),
                Ok(Path::new(folder)),
                "{typed}"
            );
        }
        for refused in ["", "  ", "night\nnotes", "night\tnotes", "night\0notes"] {
            assert!(resolve_in(project, refused, home).is_err(), "{refused:?}");
        }
    }
}
