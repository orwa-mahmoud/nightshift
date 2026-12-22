//! The person's room for a project: a folder of their own outside the repository,
//! `<user folder>/rooms/<project id>/`, holding their personal records, the revisions they accepted
//! of pulled instructions and of the project's link, and an optional layout file that moves personal
//! keys into it.
//! It may keep its own Git history; it never has a remote Nightshift gave it.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use nightshift_domain::layout::{layout_version, LayoutTable};
use nightshift_domain::lifecycle::Lifecycle;
use nightshift_domain::sharing;

use crate::git::GIT_FOLDER;
use crate::sharing::Repo;
use crate::state_dir::StateDir;
use crate::workspace::records_folder;

/// The folder under the person's own Nightshift folder that holds every project's room.
const ROOMS_FOLDER: &str = "rooms";
/// The room's layout file: `{ "<key>": "<path>" }`, a relative path inside the room.
pub const LAYOUT_FILE: &str = "layout.json";
/// The room's record of the pulled instructions, and the link to the records, the person accepted.
pub const ACCEPTED_FILE: &str = "accepted.tsv";

/// The room of the workspace at `workspace`; `None` when the person has no Nightshift folder.
#[must_use]
pub fn folder(workspace: &Path) -> Option<PathBuf> {
    let canonical = crate::paths::resolved(workspace).unwrap_or_else(|_| workspace.to_path_buf());
    let id = nightshift_domain::project::id(&canonical.display().to_string());
    crate::paths::user_folder().map(|u| u.join(ROOMS_FOLDER).join(id))
}

/// Whether the room keeps its own Git history.
#[must_use]
pub fn has_history(room: &Path) -> bool {
    fs::symlink_metadata(room.join(GIT_FOLDER)).is_ok()
}

/// The records the person keeps in the room, each by its path inside it, in order. The room's layout
/// file and the revisions accepted are no records, and neither is anything hidden: Git's folder, or
/// what a file manager leaves behind.
///
/// # Errors
/// A folder of the room cannot be read.
pub fn records(room: &Path) -> Result<Vec<String>, String> {
    let mut found = Vec::new();
    let mut folders = vec![room.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let unread = |e: std::io::Error| format!("{} cannot be read: {e}", folder.display());
        let entries = match fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(unread(e)),
        };
        for entry in entries {
            let entry = entry.map_err(unread)?;
            let kind = entry.file_type().map_err(unread)?;
            let path = entry.path();
            let inside: Vec<_> = path
                .strip_prefix(room)
                .unwrap_or(&path)
                .components()
                .map(|part| part.as_os_str().to_string_lossy())
                .collect();
            let name = inside.join("/");
            let hidden = entry.file_name().to_string_lossy().starts_with('.');
            if hidden || [LAYOUT_FILE, ACCEPTED_FILE].contains(&name.as_str()) {
                continue;
            }
            if kind.is_dir() {
                folders.push(path);
            } else if kind.is_file() {
                found.push(name);
            }
        }
    }
    found.sort();
    Ok(found)
}

/// The revisions the person accepted, by path inside the records folder; the project's link by its
/// own name.
///
/// # Errors
/// The record exists and cannot be read.
pub fn accepted(room: &Path) -> Result<BTreeMap<String, String>, String> {
    let file = room.join(ACCEPTED_FILE);
    match fs::read_to_string(&file) {
        Ok(text) => Ok(sharing::accepted(&text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(e) => Err(format!("{} cannot be read: {e}", file.display())),
    }
}

/// Record the revisions the person accepted.
///
/// # Errors
/// The room or its record cannot be written.
pub fn record_accepted(room: &Path, all: &BTreeMap<String, String>) -> Result<(), String> {
    fs::create_dir_all(room).map_err(|e| format!("{} cannot be made: {e}", room.display()))?;
    let file = room.join(ACCEPTED_FILE);
    crate::write::replace(&file, &sharing::accepted_text(all))
        .map_err(|e| format!("{} was not written: {e}", file.display()))
}

/// One key the room's layout file moves, and why it is not moved when it is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Override {
    pub key: String,
    pub path: PathBuf,
    pub refused: Option<String>,
}

/// The keys the room's layout file names, each checked: a key moves only when the layout table
/// knows it, its lifecycle is the person's own, it belongs to no single shift, it is not part of
/// what sharing is made of, its path stays inside the room, and Git does not share it now.
///
/// # Errors
/// The layout file exists and cannot be read, or is not an object of text paths.
pub fn overrides(workspace: &Path, table: &LayoutTable) -> Result<Vec<Override>, String> {
    let Some(room) = folder(workspace) else {
        return Ok(Vec::new());
    };
    let file = room.join(LAYOUT_FILE);
    let text = match fs::read_to_string(&file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{} cannot be read: {e}", file.display())),
    };
    let named: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(&text).map_err(|e| {
            format!(
                "{} is not a JSON object of key and path: {e}",
                file.display()
            )
        })?;
    let classes = crate::lifecycle_table().map_err(|e| e.to_string())?;
    let version = layout_version(&StateDir::new(records_folder(workspace)));
    let repo = Repo::of(workspace);
    let mut out = Vec::new();
    for (key, value) in named {
        let Some(rel) = value.as_str() else {
            return Err(format!("{}: {key} names no text path", file.display()));
        };
        let path = room.join(rel);
        let default = table.path_at(version, &key);
        let refused = match (default, classes.get(&key)) {
            (None, _) | (_, None) => Some("the layout has no such key".to_owned()),
            (Some(_), Some(c)) if c.lifecycle != Lifecycle::Personal => Some(format!(
                "its records are {}, not the person's own",
                c.lifecycle.word()
            )),
            (Some(d), _) if nightshift_domain::layout::is_per_shift(d) => {
                Some("it belongs to each shift".to_owned())
            }
            _ if sharing::SHARING_INFRASTRUCTURE.contains(&key.as_str()) => {
                Some("sharing is made of it".to_owned())
            }
            _ if rel.is_empty()
                || nightshift_domain::path_text::is_absolute(rel)
                || rel.split(['/', '\\']).any(|s| s == "..") =>
            {
                Some("its path leaves the room".to_owned())
            }
            (Some(d), _) => shared_now(&repo, d)?.then(|| "the project shares it".to_owned()),
        };
        out.push(Override { key, path, refused });
    }
    Ok(out)
}

/// Whether Git shares the state path `rel` now: the workspace is in a repository that does not
/// ignore it.
fn shared_now(repo: &Repo, rel: &str) -> Result<bool, String> {
    if !repo.online {
        return Ok(false);
    }
    let named = repo.from_top(rel.trim_end_matches('/'));
    Ok(crate::sharing::ignored_now(repo, std::slice::from_ref(&named))?.is_empty())
}

/// The keys a room moves, each with where it keeps it.
type Moved = Vec<(String, PathBuf)>;

/// The keys the room moves for the site resolver, read once a workspace in each process; a
/// layout file that cannot be read moves nothing and says why.
#[must_use]
pub fn moved(workspace: &Path, table: &LayoutTable) -> Moved {
    static READ: LazyLock<Mutex<BTreeMap<PathBuf, Moved>>> =
        LazyLock::new(|| Mutex::new(BTreeMap::new()));
    let mut read = READ
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    read.entry(workspace.to_path_buf())
        .or_insert_with(|| match overrides(workspace, table) {
            Ok(all) => all
                .into_iter()
                .filter(|o| o.refused.is_none())
                .map(|o| (o.key, o.path))
                .collect(),
            Err(e) => {
                eprintln!("nightshift: the room's layout is not used: {e}");
                Vec::new()
            }
        })
        .clone()
}
