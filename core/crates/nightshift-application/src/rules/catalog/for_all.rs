//! What the person set for a catalog in every project on their computer: more folders of entries,
//! and the template a new entry starts from. One file beside their own entries.

use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use nightshift_domain::fits;
use nightshift_domain::json::pretty;
use nightshift_domain::path_text::is_absolute;

use super::{names, resolve, row};
use crate::project::paths::user_folder;
use crate::project::person::object;
use crate::system::fs::{self, OnDisk as _};
use crate::system::lock::{PidLock, LONG_WAIT};

/// The file, in the folder that holds the person's own catalogs.
const FILE: &str = "settings.json";
const LOCK: &str = ".settings.lock.d";
pub(super) const PATHS: &str = "paths";
pub(super) const TEMPLATE: &str = "template";

/// One catalog's settings, each path as the person wrote it: in full, or from `~`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ForAll {
    /// The first wins where two hold an entry at the same key.
    pub paths: Vec<String>,
    /// `None` for the built-in one.
    pub template: Option<String>,
}

fn folder() -> Result<PathBuf, String> {
    user_folder()
        .map(|own| own.join("catalogs"))
        .ok_or_else(|| "no per-user folder for the catalogs' settings: set HOME".to_owned())
}

/// The file that holds the settings.
///
/// # Errors
/// The person has no Nightshift folder.
pub fn file() -> Result<PathBuf, String> {
    folder().map(|dir| dir.join(FILE))
}

fn document() -> Result<Map<String, Value>, String> {
    let file = file()?;
    match object(&file)? {
        None => Ok(Map::new()),
        Some(Value::Object(doc)) => Ok(doc),
        Some(_) => Err(format!("{} holds no settings", file.display())),
    }
}

fn of(doc: &Map<String, Value>, name: &str) -> Result<ForAll, String> {
    let wrong = |field: &str| format!("{name}.{field} in the catalogs' settings cannot be read");
    let Some(set) = doc.get(name) else {
        return Ok(ForAll::default());
    };
    let paths = match set.get(PATHS) {
        None => Vec::new(),
        Some(list) => super::strings(&list.to_string()).ok_or_else(|| wrong(PATHS))?,
    };
    let template = match set.get(TEMPLATE) {
        None => None,
        Some(Value::String(file)) => Some(file.clone()).filter(|f| !f.trim().is_empty()),
        Some(_) => return Err(wrong(TEMPLATE)),
    };
    Ok(ForAll { paths, template })
}

/// What is set for the catalog `name`.
///
/// # Errors
/// The file is there and cannot be read.
pub fn read(name: &str) -> Result<ForAll, String> {
    if user_folder().is_none() {
        return Ok(ForAll::default());
    }
    of(&document()?, name)
}

/// What is set for the catalog `name`, or nothing when the file cannot be read, which is said under
/// `prefix`.
pub(super) fn read_or_say(prefix: &str, name: &str) -> ForAll {
    read(name).unwrap_or_else(|why| {
        eprintln!("{prefix}: {why}");
        ForAll::default()
    })
}

/// Why `path` cannot be read from every project; `None` when it can.
pub(super) fn unusable(path: &str) -> Option<String> {
    (!(path == "~" || path.starts_with("~/") || is_absolute(path)))
        .then(|| format!("{path} is read from every project, so write it in full, or from ~"))
}

/// Changes what is set for the catalog `name`, and answers it as it is then.
///
/// # Errors
/// No such catalog, a path no other project could follow, one that is not there or is named twice,
/// or a file that cannot be read or written.
pub fn change(name: &str, change: impl FnOnce(&mut ForAll)) -> Result<ForAll, String> {
    row(name).ok_or_else(|| fits::CATALOG.refusal(name, names()))?;
    let dir = folder()?;
    fs::create_dir_all(&dir).map_err(|e| format!("{} was not made: {e}", dir.display()))?;
    let _held = PidLock::acquire(&dir.join(LOCK), LONG_WAIT)
        .ok_or("another Nightshift command changes the catalogs' settings; run this again")?;
    let mut doc = document()?;
    let was = of(&doc, name)?;
    let mut set = was.clone();
    change(&mut set);
    for (at, path) in set.paths.iter().enumerate() {
        if set.paths[..at].contains(path) {
            return Err(format!("{path} is named twice"));
        }
        if !was.paths.contains(path) {
            checked(path, "folder", Path::holds_folder)?;
        }
    }
    if let Some(path) = set
        .template
        .as_ref()
        .filter(|p| was.template.as_ref() != Some(*p))
    {
        checked(path, "file", Path::holds_file)?;
    }
    let mut kept = Map::new();
    if !set.paths.is_empty() {
        kept.insert(PATHS.to_owned(), json!(set.paths));
    }
    if let Some(file) = &set.template {
        kept.insert(TEMPLATE.to_owned(), json!(file));
    }
    if kept.is_empty() {
        doc.remove(name);
    } else {
        doc.insert(name.to_owned(), Value::Object(kept));
    }
    let file = dir.join(FILE);
    crate::system::write::replace_private(&file, &format!("{}\n", pretty(&Value::Object(doc))))
        .map_err(|e| format!("{} was not written: {e}", file.display()))?;
    Ok(set)
}

fn checked(path: &str, kind: &str, is: impl Fn(&Path) -> bool) -> Result<(), String> {
    match unusable(path) {
        Some(why) => Err(why),
        None if is(&resolve(None, path)) => Ok(()),
        None => Err(format!("{path} is not a {kind} that is there")),
    }
}
