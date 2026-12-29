//! Changes to a catalog's own folders: the team's in the project and the person's in their user
//! folder. Every change is to plain files under one of those two folders; the shipped catalog
//! and the folders the rules file names are never written.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};
use std::slice;

use nightshift_domain::catalog as cat;
use nightshift_domain::fits;

use crate::project::state_dir::{is_plain_file, is_plain_folder};
use crate::rules::catalog::{
    blocked, hidden_in, hides, keys_held, order_in, HIDDEN_FILE, ORDER_FILE,
};

/// Why a change was not made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stop {
    /// The request cannot be carried out as asked.
    Refused(String),
    /// The key is not one a catalog can hold.
    Key(String),
    /// Something is already at the place the change would write.
    Taken(String),
    /// The folder still holds something.
    Holds(String),
    /// Nothing is at the key the request names.
    Missing(String),
    /// The entry's text fails its catalog's rule: each problem with its line.
    Broken(Vec<(Option<usize>, String)>),
}

impl Stop {
    /// What is wrong, as one text.
    #[must_use]
    pub fn said(&self) -> String {
        match self {
            Self::Refused(why)
            | Self::Key(why)
            | Self::Taken(why)
            | Self::Holds(why)
            | Self::Missing(why) => why.clone(),
            Self::Broken(problems) => {
                let each: Vec<String> = problems
                    .iter()
                    .map(|(line, what)| {
                        line.map_or_else(|| what.clone(), |n| format!("line {n}: {what}"))
                    })
                    .collect();
                format!("the text fails its check: {}", each.join("; "))
            }
        }
    }
}

fn refused<T>(why: impl Into<String>) -> Result<T, Stop> {
    Err(Stop::Refused(why.into()))
}

fn io(what: &str, path: &Path, e: &std::io::Error) -> Stop {
    Stop::Refused(format!("{what} {} failed: {e}", path.display()))
}

fn checked(key: &str) -> Result<(), Stop> {
    if cat::key_valid(key) {
        Ok(())
    } else {
        Err(Stop::Key(format!(
            "{key} is not a key: lowercase words joined by hyphens, folders joined by /"
        )))
    }
}

/// That `dir` holds no entry `key` of its own, or with `folder` no folder of that key, and the ones
/// it holds.
fn missing(dir: &Path, key: &str, folder: bool) -> Stop {
    let kind = if folder {
        fits::FOLDER
    } else {
        fits::FOLDER_ENTRY
    };
    Stop::Missing(format!(
        "in {} {}",
        dir.display(),
        kind.refusal(key, keys_held(dir, folder))
    ))
}

fn inside(dir: &Path, key: &str) -> PathBuf {
    dir.join(key.split('/').collect::<PathBuf>())
}

/// The file that holds the entry `key` in `dir`: the folder's general file, else the file named
/// for it.
#[must_use]
pub fn entry_file(dir: &Path, key: &str) -> Option<PathBuf> {
    let folder = inside(dir, key);
    let general = folder.join(format!("{}.md", cat::GENERAL));
    let named = folder.with_extension("md");
    [general, named].into_iter().find(|f| is_plain_file(f))
}

/// Where a new entry `key` is written in `dir`: inside the folder of that name when there is
/// one, else as a file named for it.
fn new_file(dir: &Path, key: &str) -> PathBuf {
    let folder = inside(dir, key);
    if is_plain_folder(&folder) {
        folder.join(format!("{}.md", cat::GENERAL))
    } else {
        folder.with_extension("md")
    }
}

/// Make the folders above `to`, refusing a path that runs through something that is not a folder.
fn open_way(dir: &Path, to: &Path) -> Result<(), Stop> {
    if let Some(taken) = blocked(dir, to) {
        return refused(format!("{} is not a folder", taken.display()));
    }
    match to.parent() {
        Some(above) => fs::create_dir_all(above).map_err(|e| io("creating", above, &e)),
        None => Ok(()),
    }
}

fn free(to: &Path) -> Result<(), Stop> {
    if to.is_named() {
        Err(Stop::Taken(format!("{} is already there", to.display())))
    } else {
        Ok(())
    }
}

/// Create the folder `key`, with a `README.md` that names its group when a title is given.
///
/// # Errors
/// The key is malformed, the folder is there, or it cannot be written.
pub fn new_folder(dir: &Path, key: &str, title: &str, description: &str) -> Result<PathBuf, Stop> {
    checked(key)?;
    let folder = inside(dir, key);
    free(&folder)?;
    open_way(dir, &folder)?;
    fs::create_dir(&folder).map_err(|e| io("creating", &folder, &e))?;
    if !title.trim().is_empty() {
        let readme = folder.join(format!("{}.md", cat::GROUP));
        let heading = if description.trim().is_empty() {
            format!("# {}\n", title.trim())
        } else {
            format!("# {} — {}\n", title.trim(), description.trim())
        };
        crate::system::write::replace(&readme, &heading).map_err(|e| io("writing", &readme, &e))?;
    }
    Ok(folder)
}

/// Move the entry `from` of `dir` to the key `to`, or with `folder` the whole folder `from`.
/// A rename is a move to another name beside it.
///
/// # Errors
/// A key is malformed, nothing of `dir` is at `from`, something is at `to`, or the move fails.
pub fn move_key(
    dir: &Path,
    from: &str,
    to: &str,
    folder: bool,
) -> Result<(PathBuf, PathBuf), Stop> {
    checked(from)?;
    checked(to)?;
    if folder {
        if to == from || to.strip_prefix(from).is_some_and(|r| r.starts_with('/')) {
            return refused(format!("the folder {from} cannot move into itself"));
        }
        let (was, now) = (inside(dir, from), inside(dir, to));
        if !is_plain_folder(&was) {
            return Err(missing(dir, from, true));
        }
        free(&now)?;
        open_way(dir, &now)?;
        fs::rename(&was, &now).map_err(|e| io("moving", &was, &e))?;
        return Ok((was, now));
    }
    let was = entry_file(dir, from).ok_or_else(|| missing(dir, from, false))?;
    if to == from {
        return Err(Stop::Taken(format!("{from} is already there")));
    }
    if let Some(there) = entry_file(dir, to) {
        return Err(Stop::Taken(format!("{} is already there", there.display())));
    }
    let now = new_file(dir, to);
    free(&now)?;
    open_way(dir, &now)?;
    fs::rename(&was, &now).map_err(|e| io("moving", &was, &e))?;
    Ok((was, now))
}

/// Write `text` as the new entry `key` of `dir`.
///
/// # Errors
/// The key is malformed, `dir` already holds the entry, or it cannot be written.
pub fn create(dir: &Path, key: &str, text: &str) -> Result<PathBuf, Stop> {
    checked(key)?;
    if let Some(there) = entry_file(dir, key) {
        return Err(Stop::Taken(format!("{} is already there", there.display())));
    }
    let file = new_file(dir, key);
    free(&file)?;
    open_way(dir, &file)?;
    crate::system::write::replace(&file, text).map_err(|e| io("writing", &file, &e))?;
    Ok(file)
}

/// Check `text` against `rule` and write it as the entry `key` of `dir`, replacing the one there.
///
/// # Errors
/// The key is malformed, the text fails the rule (nothing is written), or it cannot be written.
pub fn save(dir: &Path, key: &str, text: &str, rule: &str) -> Result<PathBuf, Stop> {
    checked(key)?;
    let problems = cat::problems_at(text, rule);
    if !problems.is_empty() {
        return Err(Stop::Broken(problems));
    }
    let file = entry_file(dir, key).unwrap_or_else(|| new_file(dir, key));
    open_way(dir, &file)?;
    crate::system::write::replace(&file, text).map_err(|e| io("writing", &file, &e))?;
    Ok(file)
}

/// Remove the entry `key` of `dir`, or with `folder` the folder `key` once it holds no entry.
///
/// # Errors
/// The key is malformed, nothing of `dir` is there, the folder still holds something, or the
/// removal fails.
pub fn delete(dir: &Path, key: &str, folder: bool) -> Result<PathBuf, Stop> {
    checked(key)?;
    if !folder {
        let file = entry_file(dir, key).ok_or_else(|| missing(dir, key, false))?;
        fs::remove_file(&file).map_err(|e| io("removing", &file, &e))?;
        return Ok(file);
    }
    let at = inside(dir, key);
    if !is_plain_folder(&at) {
        return Err(missing(dir, key, true));
    }
    let readme = format!("{}.md", cat::GROUP);
    let held: Vec<PathBuf> = fs::read_dir(&at)
        .map_err(|e| io("reading", &at, &e))?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .collect();
    if let Some(other) = held.iter().find(|p| {
        p.file_name()
            .is_none_or(|n| !n.eq_ignore_ascii_case(&readme))
    }) {
        return Err(Stop::Holds(format!(
            "the folder {key} still holds {}; move or delete what is in it first",
            other.display()
        )));
    }
    for file in &held {
        fs::remove_file(file).map_err(|e| io("removing", file, &e))?;
    }
    fs::remove_dir(&at).map_err(|e| io("removing", &at, &e))?;
    Ok(at)
}

/// Hide `key` in `dir`'s list, or show it again. Answers whether the list changed.
///
/// # Errors
/// The key is malformed, a folder above the key to show is hidden, or the list cannot be written.
pub fn set_hidden(dir: &Path, key: &str, hide: bool) -> Result<bool, Stop> {
    checked(key)?;
    let mut list = hidden_in(dir);
    if !hide {
        if let Some(folder) = list
            .iter()
            .find(|h| *h != key && hides(slice::from_ref(h), key))
        {
            return refused(format!("the folder {folder} hides {key}; show {folder}"));
        }
    }
    let listed = list.iter().any(|k| k == key);
    if listed == hide {
        return Ok(false);
    }
    if hide {
        list.push(key.to_owned());
        list.sort_by(|a, b| cat::key_order(a, b));
    } else {
        list.retain(|k| k != key);
    }
    write_keys(dir, HIDDEN_FILE, &list)?;
    Ok(true)
}

/// Keep `keys` as the list `name` in `dir`, one a line; an empty list removes the file.
fn write_keys(dir: &Path, name: &str, keys: &[String]) -> Result<PathBuf, Stop> {
    let file = dir.join(name);
    if keys.is_empty() {
        fs::remove_file(&file).map_err(|e| io("removing", &file, &e))?;
        return Ok(file);
    }
    fs::create_dir_all(dir).map_err(|e| io("creating", dir, &e))?;
    let mut text = keys.join("\n");
    text.push('\n');
    crate::system::write::replace(&file, &text).map_err(|e| io("writing", &file, &e))?;
    Ok(file)
}

/// Keep `keys` as the order `dir` gives its catalog's entries; with none, `dir` gives no order
/// and the one beneath it is in force again.
///
/// # Errors
/// A key is malformed or named twice, or the list cannot be written.
pub fn set_order(dir: &Path, keys: &[String]) -> Result<PathBuf, Stop> {
    for (at, key) in keys.iter().enumerate() {
        checked(key)?;
        if keys[..at].contains(key) {
            return refused(format!("{key} is named twice"));
        }
    }
    if keys.is_empty() && order_in(dir).is_none() {
        return Ok(dir.join(ORDER_FILE));
    }
    write_keys(dir, ORDER_FILE, keys)
}
