//! Reading a project's run records for the app: where the layout keeps each file of a run, and
//! reads that treat a missing file as absent and any other failure as an error that names it.

use std::path::{Path, PathBuf};

use nightshift_domain::layout::{LayoutTable, HELPERS_FOLDER, LAYOUT_VERSION, STATE_FOLDER};
use nightshift_domain::run_records::{self as records, RunId};
use nightshift_infra::record_files;

/// The most of one record the app reads.
pub const RECORD_MAX_BYTES: u64 = 2_000_000;

/// Why an operation on a run did not answer with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunError {
    /// No such project, run or file.
    NotFound,
    /// The records are there but cannot be read; the message names the file.
    Unreadable(String),
}

impl From<std::io::Error> for RunError {
    fn from(e: std::io::Error) -> Self {
        Self::Unreadable(e.to_string())
    }
}

#[must_use]
pub fn unreadable(path: &Path, e: &std::io::Error) -> RunError {
    RunError::Unreadable(format!("{}: {e}", path.display()))
}

/// Where the layout keeps `key` inside a run's folder.
///
/// # Errors
/// The layout keeps no such per-run file.
pub fn in_run(table: &LayoutTable, key: &str) -> Result<String, RunError> {
    table
        .path_at(LAYOUT_VERSION, key)
        .and_then(|p| p.strip_prefix("runs/*/"))
        .map(str::to_owned)
        .ok_or_else(|| RunError::Unreadable(format!("the layout keeps no per-run {key}")))
}

/// Where the layout keeps the shared folder `key`, relative to the records folder.
///
/// # Errors
/// The layout keeps no such shared folder.
pub fn shared(table: &LayoutTable, key: &str) -> Result<String, RunError> {
    table
        .path_at(LAYOUT_VERSION, key)
        .map(str::to_owned)
        .ok_or_else(|| RunError::Unreadable(format!("the layout keeps no {key}")))
}

/// # Errors
/// A row of the shipped layout table cannot be read.
pub fn layout() -> Result<LayoutTable, RunError> {
    nightshift_infra::layout_table()
        .map_err(|e| RunError::Unreadable(format!("the layout table: {e:?}")))
}

#[must_use]
pub fn relative(project: &Path, path: &Path) -> String {
    path.strip_prefix(project)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// # Errors
/// The record is there but cannot be read.
pub fn text(path: &Path) -> Result<Option<String>, RunError> {
    record_files::text(path).map_err(|e| unreadable(path, &e))
}

/// # Errors
/// The marker is there but cannot be read.
pub fn present(path: &Path) -> Result<bool, RunError> {
    Ok(record_files::text(path)
        .map_err(|e| unreadable(path, &e))?
        .is_some())
}

/// The folder of the run `id`, found from the id alone.
///
/// # Errors
/// A folder cannot be looked at, or the layout cannot be read.
pub fn run_dir(project: &Path, id: &str) -> Result<Option<PathBuf>, RunError> {
    let table = layout()?;
    let root = project.join(STATE_FOLDER);
    let runs = shared(&table, "runs")?;
    let (base, name) = match records::parse_run_id(id) {
        None => return Ok(None),
        Some(RunId::Live { name }) => (root.join(runs), name),
        Some(RunId::Filed { filed_on, name }) => (
            root.join(shared(&table, "archive")?)
                .join(filed_on)
                .join(runs),
            name,
        ),
    };
    if let Some((shift, role, item)) = records::helper_name_parts(&name) {
        let helper = base
            .join(shift)
            .join(HELPERS_FOLDER)
            .join(format!("{}-{item}", role.word()));
        if record_files::is_folder(&helper).map_err(|e| unreadable(&helper, &e))? {
            return Ok(Some(helper));
        }
    }
    let shift = base.join(name);
    Ok(record_files::is_folder(&shift)
        .map_err(|e| unreadable(&shift, &e))?
        .then_some(shift))
}

/// A record's first `RECORD_MAX_BYTES` as text; `None` when it is absent.
///
/// # Errors
/// The record is there but cannot be read.
pub fn head(path: &Path) -> Result<Option<String>, RunError> {
    record_files::head(path, RECORD_MAX_BYTES).map_err(|e| unreadable(path, &e))
}

/// The plain files of `dir` that `keep` takes, by name; none when the folder is absent.
///
/// # Errors
/// The folder is there but cannot be listed.
pub fn file_names(dir: &Path, keep: impl Fn(&str) -> bool) -> Result<Vec<String>, RunError> {
    let (_, files) = record_files::entries(dir).map_err(|e| unreadable(dir, &e))?;
    Ok(files.into_iter().filter(|n| keep(n)).collect())
}

/// The real subfolders of `dir`, by name; none when the folder is absent.
///
/// # Errors
/// The folder is there but cannot be listed.
pub fn folder_names(dir: &Path) -> Result<Vec<String>, RunError> {
    Ok(record_files::entries(dir)
        .map_err(|e| unreadable(dir, &e))?
        .0)
}

/// Whether `name` ends in the extension `ext`, in any case.
#[must_use]
pub fn has_extension(name: &str, ext: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

/// The folders under a records folder where records live, relative to it, `*` each subfolder.
/// Only these are watched: worktrees and saved evidence can hold whole code trees.
pub const RECORD_FOLDERS: [&str; 14] = [
    "",
    "runs",
    "runs/*",
    "runs/*/inbox",
    "runs/*/inbox/decisions",
    "runs/*/receipts",
    "runs/*/run",
    "staging",
    "staging/plans",
    "inbox",
    "inbox/decisions",
    "archive",
    "schedules",
    "schedules/runs/*",
];

/// The record folders under `root` that exist now, each `*` expanded to every real subfolder.
#[must_use]
pub fn record_folders(root: &Path) -> std::collections::BTreeSet<PathBuf> {
    let mut found = std::collections::BTreeSet::new();
    for pattern in RECORD_FOLDERS {
        let mut current = vec![root.to_path_buf()];
        for part in pattern.split('/').filter(|p| !p.is_empty()) {
            current = current
                .iter()
                .flat_map(|dir| {
                    let names = record_files::entries(dir).map_or_else(
                        |e| {
                            eprintln!(
                                "ns ui: listing {} for its records failed: {e}",
                                dir.display()
                            );
                            Vec::new()
                        },
                        |(folders, _)| folders,
                    );
                    names
                        .into_iter()
                        .filter(|n| part == "*" || n == part)
                        .map(|n| dir.join(n))
                        .collect::<Vec<_>>()
                })
                .collect();
        }
        found.extend(current.into_iter().filter(|d| d.is_dir()));
    }
    found
}
