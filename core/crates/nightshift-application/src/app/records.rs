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

/// One filed shift: the archive folder that holds it, its name and its own folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filed {
    pub archive: String,
    pub name: String,
    pub dir: PathBuf,
}

fn is_folder(path: &Path) -> Result<bool, RunError> {
    record_files::is_folder(path).map_err(|e| unreadable(path, &e))
}

/// The folder of the shift `name` filed in the archive folder `archive`: `archive/<archive>/
/// runs/<name>`, when it holds the shift's punch list. A folder that holds only some of a
/// shift's files, the rest filed elsewhere, is not a run of its own.
///
/// # Errors
/// A folder cannot be looked at, or the layout keeps no archive.
pub fn filed_shift(
    table: &LayoutTable,
    project: &Path,
    archive: &str,
    name: &str,
) -> Result<Option<PathBuf>, RunError> {
    if !records::is_archive_folder(archive) || !records::is_run_name(name) {
        return Ok(None);
    }
    let dir = project
        .join(STATE_FOLDER)
        .join(shared(table, "archive")?)
        .join(archive)
        .join(shared(table, "runs")?)
        .join(name);
    if !is_folder(&dir)? {
        return Ok(None);
    }
    Ok(present(&dir.join(in_run(table, "punch-list")?))?.then_some(dir))
}

/// Every filed shift of the project, by archive folder and name: the one discovery the runs
/// list, a run's page, its timeline and the live refresh all use, whatever layout named the
/// archive folders.
///
/// # Errors
/// A folder cannot be listed, or the layout keeps no archive.
pub fn filed_shifts(table: &LayoutTable, project: &Path) -> Result<Vec<Filed>, RunError> {
    let archive_root = project.join(STATE_FOLDER).join(shared(table, "archive")?);
    let runs = shared(table, "runs")?;
    let mut out = Vec::new();
    for archive in folder_names(&archive_root)? {
        for name in folder_names(&archive_root.join(&archive).join(&runs))? {
            if let Some(dir) = filed_shift(table, project, &archive, &name)? {
                out.push(Filed {
                    archive: archive.clone(),
                    name,
                    dir,
                });
            }
        }
    }
    out.sort_by(|a, b| (&a.archive, &a.name).cmp(&(&b.archive, &b.name)));
    Ok(out)
}

/// The folder of the shift a run id names, live or filed, with the archive folder it is filed in
/// and its name; a helper's id names its shift.
///
/// # Errors
/// A folder cannot be looked at, or the layout cannot be read.
pub fn shift_dir(
    table: &LayoutTable,
    project: &Path,
    id: &str,
) -> Result<Option<(Option<String>, String, PathBuf)>, RunError> {
    let (archive, name) = match records::parse_run_id(id) {
        None => return Ok(None),
        Some(RunId::Live { name }) => (None, name),
        Some(RunId::Filed { archive, name }) => (Some(archive), name),
    };
    let find = |shift: &str| -> Result<Option<PathBuf>, RunError> {
        if let Some(folder) = &archive {
            return filed_shift(table, project, folder, shift);
        }
        let dir = project
            .join(STATE_FOLDER)
            .join(shared(table, "runs")?)
            .join(shift);
        Ok(is_folder(&dir)?.then_some(dir))
    };
    // A shift whose own name ends like a helper's is still that shift.
    if let Some(dir) = find(&name)? {
        return Ok(Some((archive, name, dir)));
    }
    let Some((shift, _, _)) = records::helper_name_parts(&name) else {
        return Ok(None);
    };
    Ok(find(&shift)?.map(|dir| (archive, shift, dir)))
}

/// The folder of the run `id`, found from the id alone.
///
/// # Errors
/// A folder cannot be looked at, or the layout cannot be read.
pub fn run_dir(project: &Path, id: &str) -> Result<Option<PathBuf>, RunError> {
    let table = layout()?;
    let Some(parsed) = records::parse_run_id(id) else {
        return Ok(None);
    };
    let Some((_, shift, dir)) = shift_dir(&table, project, id)? else {
        return Ok(None);
    };
    if let Some((owner, role, item)) = records::helper_name_parts(parsed.name()) {
        let of_owner = if owner == shift {
            Some(dir.clone())
        } else {
            let owner_id = match &parsed {
                RunId::Live { .. } => owner,
                RunId::Filed { archive, .. } => records::shift_run_id(Some(archive), &owner),
            };
            shift_dir(&table, project, &owner_id)?.map(|(_, _, d)| d)
        };
        if let Some(owner_dir) = of_owner {
            let helper = owner_dir
                .join(HELPERS_FOLDER)
                .join(format!("{}-{item}", role.word()));
            if is_folder(&helper)? {
                return Ok(Some(helper));
            }
        }
    }
    Ok((shift == parsed.name()).then_some(dir))
}

/// A record's first `RECORD_MAX_BYTES` as text; `None` when it is absent.
///
/// # Errors
/// The record is there but cannot be read.
pub fn head(path: &Path) -> Result<Option<String>, RunError> {
    record_files::head(path, RECORD_MAX_BYTES).map_err(|e| unreadable(path, &e))
}

/// The extension of a record a person opens as a file.
const RECORD_EXTENSION: &str = "md";

/// A Markdown record's text, by its path relative to the project or to its records folder, for
/// "Open the file". Only a plain `.md` file that really lies inside the records folder is read.
///
/// # Errors
/// No such record, a path that steps outside the records folder, or a file that cannot be read.
pub fn record_text(project: &Path, path: &str) -> Result<String, RunError> {
    let inside = path
        .strip_prefix(STATE_FOLDER)
        .and_then(|rest| rest.strip_prefix('/'))
        .unwrap_or(path);
    let plain = !inside.is_empty()
        && !inside.contains(['\\', '\0'])
        && inside
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..");
    if !plain || !has_extension(inside, RECORD_EXTENSION) {
        return Err(RunError::NotFound);
    }
    let root = project.join(STATE_FOLDER);
    let file = root.join(inside);
    let Some(text) = head(&file)? else {
        return Err(RunError::NotFound);
    };
    // A folder on the way that is a link could lead outside the records folder.
    let real = |p: &Path| std::fs::canonicalize(p).map_err(|e| unreadable(p, &e));
    if !real(&file)?.starts_with(real(&root)?) {
        return Err(RunError::NotFound);
    }
    Ok(text)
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
pub const RECORD_FOLDERS: [&str; 20] = [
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
    "archive/*",
    "archive/*/runs",
    "archive/*/runs/*",
    "archive/*/runs/*/inbox",
    "archive/*/runs/*/inbox/decisions",
    "archive/*/runs/*/receipts",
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
