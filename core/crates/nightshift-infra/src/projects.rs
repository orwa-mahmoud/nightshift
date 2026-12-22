//! The person's Nightshift projects: `projects.md` in their own configuration folder, one absolute
//! path a line. Setup and a shift add their project; the agents' own records name the projects the
//! person already works in.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::layout::STATE_FOLDER;

use crate::lock::PidLock;
use crate::workspace::folders;

/// The projects list: `$XDG_CONFIG_HOME/nightshift/projects.md`, `~/.config/…` without it, or
/// `%APPDATA%\nightshift\projects.md` on Windows.
#[must_use]
pub fn list_file() -> Option<PathBuf> {
    let folder = crate::paths::user_folder()?;
    Some(PathBuf::from(strip(&folder.to_string_lossy())).join("projects.md"))
}

/// The path without trailing separators, keeping `/` and a drive root `C:\`.
#[must_use]
pub fn strip(path: &str) -> String {
    let mut p = path.to_owned();
    loop {
        if p == "/" || (p.len() == 3 && p.as_bytes()[1] == b':' && p.ends_with('\\')) {
            break;
        }
        if p.ends_with('/') || p.ends_with('\\') {
            p.pop();
        } else {
            break;
        }
    }
    p
}

fn canonical_dir(path: &Path) -> Option<PathBuf> {
    path.is_dir()
        .then(|| crate::paths::resolved(path).ok())
        .flatten()
}

fn has_prefix(path: &str, root: &str) -> bool {
    let root = strip(root);
    !root.is_empty() && (path == root || path.starts_with(&format!("{root}/")))
}

/// Whether a folder sits under the system's temporary folders.
#[must_use]
pub fn under_temp(path: &str) -> bool {
    if path.is_empty() {
        return false;
    }
    let canon = canonical_dir(Path::new(path))
        .map_or_else(|| path.to_owned(), |p| p.to_string_lossy().into_owned());
    let (canon, path) = (strip(&canon), strip(path));
    let mut roots: Vec<String> = Vec::new();
    if let Some(tmp) = std::env::var_os("TMPDIR").filter(|v| !v.is_empty()) {
        let tmp = PathBuf::from(tmp);
        roots.push(
            canonical_dir(&tmp)
                .unwrap_or(tmp)
                .to_string_lossy()
                .into_owned(),
        );
    }
    roots.extend(
        [
            "/tmp",
            "/private/tmp",
            "/var/folders",
            "/private/var/folders",
        ]
        .map(str::to_owned),
    );
    roots
        .iter()
        .any(|root| has_prefix(&canon, root) || has_prefix(&path, root))
}

/// Whether setup or a shift records this folder by itself: a temporary folder only when the list
/// is temporary too.
#[must_use]
pub fn records_by_itself(folder: &str, list: &Path) -> bool {
    !under_temp(folder)
        || list
            .parent()
            .is_some_and(|p| under_temp(&p.to_string_lossy()))
}

fn canon(raw: &str) -> Option<String> {
    if raw.is_empty() || raw.contains(['\n', '\r', '\t']) {
        return None;
    }
    let path = if nightshift_domain::path_text::is_absolute(raw) {
        PathBuf::from(raw)
    } else {
        std::env::current_dir().ok()?.join(raw)
    };
    match canonical_dir(&path) {
        Some(dir) => Some(dir.to_string_lossy().into_owned()),
        None => Some(strip(&path.to_string_lossy())),
    }
}

/// The form two paths compare in: separators as `/`, and case folded where the file system
/// ignores it.
fn key(path: &str) -> String {
    let p = strip(&path.replace('\\', "/"));
    if cfg!(any(target_os = "macos", windows)) {
        p.to_lowercase()
    } else {
        p
    }
}

fn match_key(path: &str) -> String {
    let resolved = canonical_dir(Path::new(path))
        .map_or_else(|| path.to_owned(), |p| p.to_string_lossy().into_owned());
    key(&resolved)
}

fn line_path(line: &str) -> Option<String> {
    let line = line.trim().trim_end_matches('\r');
    if line.is_empty()
        || line.starts_with('#')
        || line.contains(['\n', '\r', '\t'])
        || !nightshift_domain::path_text::is_absolute(line)
    {
        return None;
    }
    Some(strip(line))
}

fn read_lines(file: &Path) -> Vec<String> {
    fs::read_to_string(file).map_or_default(|text| {
        text.lines()
            .map(|l| l.trim_end_matches('\r').to_owned())
            .collect()
    })
}

/// Every folder on the list, once each, in its order.
///
/// # Errors
/// No per-user folder for the list.
pub fn paths() -> Result<Vec<String>, String> {
    let file = list_file().ok_or("no per-user folder for the project list")?;
    if !crate::state_dir::is_plain_file(&file) {
        return Ok(Vec::new());
    }
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for line in read_lines(&file) {
        let Some(path) = line_path(&line) else {
            continue;
        };
        let k = match_key(&path);
        if seen.contains(&k) {
            continue;
        }
        seen.push(k);
        out.push(path);
    }
    Ok(out)
}

/// What `list` prints: one path a line, a folder that is gone followed by a tab and `missing`.
///
/// # Errors
/// No per-user folder for the list.
pub fn list() -> Result<Vec<String>, String> {
    Ok(paths()?
        .into_iter()
        .map(|path| {
            if Path::new(&path).is_dir() {
                path
            } else {
                format!("{path}\tmissing")
            }
        })
        .collect())
}

/// Whether a change adds or removes a folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Add,
    Remove,
}

fn write(file: &Path, lines: &[String]) -> io::Result<()> {
    if lines.is_empty() {
        return match fs::remove_file(file) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    let text = lines.iter().fold(String::new(), |out, l| out + l + "\n");
    crate::write::replace(file, &text)
}

/// Add or remove one folder; the line `add`, `already` or `removed`, a tab and the path.
///
/// # Errors
/// The message the shell prints for a folder that is not one, a list that is a link, a folder
/// that is not listed, or a write that failed.
pub fn change(op: Change, raw: &str) -> Result<String, String> {
    let stored = canon(raw).ok_or_else(|| format!("projects: not a folder: {raw}"))?;
    if op == Change::Add && !Path::new(&stored).is_dir() {
        return Err(format!("projects: not a folder: {raw}"));
    }
    let file = list_file().ok_or("projects: no per-user folder for the project list")?;
    if fs::symlink_metadata(&file).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(format!("projects: {} is a symlink", file.display()));
    }
    if file.exists() && !file.is_file() {
        return Err(format!("projects: {} is not a file", file.display()));
    }
    let dir = file.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dir).map_err(|_| format!("projects: cannot create {}", dir.display()))?;
    let _lock = PidLock::acquire(&dir.join(".projects.md.lock.d"), 10);
    let (mut keep, found, listed) = deduplicated(read_lines(&file), &match_key(&stored), op);
    let result = match (op, found) {
        (Change::Add, false) => {
            keep.push(stored.clone());
            stored
        }
        (Change::Remove, false) => return Err(format!("projects: not listed: {raw}")),
        _ => listed.unwrap_or(stored),
    };
    write(&file, &keep).map_err(|_| format!("projects: cannot write {}", file.display()))?;
    Ok(match (op, found) {
        (Change::Add, true) => format!("already\t{result}"),
        (Change::Add, false) => format!("added\t{result}"),
        (Change::Remove, _) => format!("removed\t{result}"),
    })
}

/// The list's lines with each folder listed once, and the folder `target` names dropped for a
/// removal; whether `target` was listed, and the path its kept line gives.
fn deduplicated(
    lines: Vec<String>,
    target: &str,
    op: Change,
) -> (Vec<String>, bool, Option<String>) {
    let (mut keep, mut seen) = (Vec::new(), Vec::<String>::new());
    let (mut found, mut listed) = (false, None);
    for line in lines {
        let Some(path) = line_path(&line) else {
            keep.push(line);
            continue;
        };
        let k = match_key(&path);
        let dup = seen.contains(&k);
        if k == target {
            found = true;
            if op == Change::Remove || dup {
                continue;
            }
            listed = Some(path);
        } else if dup {
            continue;
        }
        seen.push(k);
        keep.push(line);
    }
    (keep, found, listed)
}

fn home() -> String {
    crate::paths::home().map_or_default(|h| h.display().to_string())
}

fn unjson(text: &str) -> String {
    text.replace("\\/", "/")
        .replace("\\\"", "\"")
        .replace("\\\\", "\\")
}

fn cwd_in(text: &str) -> Option<String> {
    let at = text.find("\"cwd\":\"")? + "\"cwd\":\"".len();
    let end = text[at..].find('"')?;
    Some(unjson(&text[at..at + end]))
}

/// Each Claude Code project's working folder, from the newest of its three latest sessions that
/// names one.
pub(crate) fn claude_folders() -> Vec<String> {
    let root = std::env::var_os("CLAUDE_CONFIG_DIR")
        .map_or_else(|| PathBuf::from(home()).join(".claude"), PathBuf::from)
        .join("projects");
    let Ok(dirs) = fs::read_dir(&root) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for dir in dirs.filter_map(Result::ok).filter(|d| d.path().is_dir()) {
        let Ok(files) = fs::read_dir(dir.path()) else {
            continue;
        };
        let mut sessions: Vec<(std::time::SystemTime, PathBuf)> = files
            .filter_map(Result::ok)
            .map(|f| f.path())
            .filter(|p| p.extension().is_some_and(|e| e == "jsonl"))
            .filter_map(|p| Some((fs::metadata(&p).ok()?.modified().ok()?, p)))
            .collect();
        sessions.sort_by_key(|s| std::cmp::Reverse(s.0));
        for (_, file) in sessions.into_iter().take(3) {
            if let Some(cwd) = fs::read_to_string(&file).ok().as_deref().and_then(cwd_in) {
                out.push(cwd);
                break;
            }
        }
    }
    out
}

/// The folder each Codex session ran in, from its first line.
pub(crate) fn codex_folders() -> Vec<String> {
    let root = std::env::var_os("CODEX_HOME")
        .map_or_else(|| PathBuf::from(home()).join(".codex"), PathBuf::from);
    let mut out = Vec::new();
    for dir in [root.join("sessions"), root.join("archived_sessions")] {
        let mut stack = vec![dir];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.filter_map(Result::ok) {
                let path = entry.path();
                if entry.file_type().is_ok_and(|t| t.is_dir()) {
                    stack.push(path);
                } else if let Some(cwd) = rollout_cwd(&path) {
                    out.push(cwd);
                }
            }
        }
    }
    out
}

/// The folder a Codex rollout file ran in, from its first line; `None` for any other file.
fn rollout_cwd(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_string_lossy();
    if !(name.starts_with("rollout-") && name.ends_with(".jsonl")) {
        return None;
    }
    let text = fs::read_to_string(path).ok()?;
    cwd_in(text.lines().next()?)
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(value) = u8::from_str_radix(&text[i + 1..i + 3], 16) {
                out.push(value);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Every local folder Cursor opened.
pub(crate) fn cursor_folders() -> Vec<String> {
    let root = if cfg!(target_os = "macos") {
        PathBuf::from(home()).join("Library/Application Support/Cursor/User/workspaceStorage")
    } else if cfg!(windows) {
        let Some(appdata) = std::env::var_os("APPDATA") else {
            return Vec::new();
        };
        PathBuf::from(appdata).join("Cursor/User/workspaceStorage")
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map_or_else(|| PathBuf::from(home()).join(".config"), PathBuf::from)
            .join("Cursor/User/workspaceStorage")
    };
    let Ok(dirs) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for dir in dirs.filter_map(Result::ok) {
        let Ok(text) = fs::read_to_string(dir.path().join("workspace.json")) else {
            continue;
        };
        let Some(at) = text.find("\"folder\"") else {
            continue;
        };
        let rest = text[at + "\"folder\"".len()..].trim_start();
        let Some(rest) = rest.strip_prefix(':').map(str::trim_start) else {
            continue;
        };
        let Some(url) = rest.strip_prefix("\"file://") else {
            continue;
        };
        let Some(end) = url.find('"') else { continue };
        let mut path = percent_decode(&url[..end]);
        let b = path.as_bytes();
        if b.len() >= 4
            && b[0] == b'/'
            && b[1].is_ascii_alphabetic()
            && b[2] == b':'
            && b[3] == b'/'
        {
            path.remove(0);
        }
        out.push(path);
    }
    out
}

/// The Nightshift workspace a folder belongs to: it, or a folder above it short of the home
/// folder, holding a records folder or a link to one. A folder inside the records names none.
fn workspace_of(folder: &str) -> Option<String> {
    let mut d = folder.replace('\\', "/");
    if d.split('/').skip(1).any(|part| part == STATE_FOLDER) {
        return None;
    }
    let real = crate::paths::resolved(folder).ok();
    d = strip(&d);
    let home = home();
    while !d.is_empty() && d != home {
        let link = Path::new(&d).join(crate::workspace::LINK_FILE);
        if crate::state_dir::is_plain_file(&link) {
            let at = folders(Path::new(&d)).ok()?;
            let in_records = real
                .as_ref()
                .is_some_and(|real| *real != at.workspace && real.starts_with(&at.records));
            return (!in_records).then(|| at.workspace.to_string_lossy().into_owned());
        }
        if crate::state_dir::is_plain_folder(&Path::new(&d).join(STATE_FOLDER)) {
            return Some(d);
        }
        let parent = d.rfind('/').map_or_default(|at| d[..at].to_owned());
        if parent.is_empty() || (parent.len() == 2 && parent.as_bytes()[1] == b':') || parent == d {
            return None;
        }
        d = parent;
    }
    None
}

/// The Nightshift projects the agents worked in that the list does not hold yet.
///
/// # Errors
/// No per-user folder for the list.
pub fn found() -> Result<Vec<String>, String> {
    let file = list_file().ok_or("no per-user folder for the project list")?;
    let mut seen: Vec<String> = list()?
        .iter()
        .map(|l| match_key(l.strip_suffix("\tmissing").unwrap_or(l)))
        .collect();
    let mut folders: Vec<String> = crate::hosts::names()
        .into_iter()
        .filter_map(crate::hosts::adapter)
        .flat_map(crate::host_adapter::HostAdapter::project_folders)
        .collect();
    folders.sort();
    folders.dedup();
    let mut out = Vec::new();
    for folder in folders.iter().filter(|f| !f.is_empty()) {
        let Some(ws) = workspace_of(folder) else {
            continue;
        };
        let Some(canonical) = canon(&ws) else {
            continue;
        };
        if !Path::new(&canonical).is_dir() || !records_by_itself(&canonical, &file) {
            continue;
        }
        let k = match_key(&canonical);
        if seen.contains(&k) {
            continue;
        }
        seen.push(k);
        out.push(canonical);
    }
    Ok(out)
}

/// Record a workspace once on the person's project list, unless it sits under a temporary folder
/// the list itself does not.
///
/// # Errors
/// The workspace could not be recorded; the message names it.
pub fn remember(workspace: &Path) -> Result<(), String> {
    let folder = workspace.display().to_string();
    if !workspace.is_dir() {
        return Ok(());
    }
    let Some(file) = list_file() else {
        return Ok(());
    };
    let list_dir = file.parent().map_or_default(|p| p.display().to_string());
    if under_temp(&folder) && !under_temp(&list_dir) {
        return Ok(());
    }
    change(Change::Add, &folder)
        .map(|_| ())
        .map_err(|e| format!("projects: could not record {folder} ({e})"))
}
