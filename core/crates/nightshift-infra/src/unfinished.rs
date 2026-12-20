//! What a process that stopped in the middle of writing a record left beside it: the new text under
//! a hidden name, before it took the record's place, or the record itself, set aside while it was
//! changed. Either is told by the name the runtime gave it and the process that name holds.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::process::{pid_alive, Alive};
use crate::site::Site;
use crate::state_dir::is_plain_file;
use crate::{git, revise, write};

/// Git's own folder, when the state folder is a repository.
const GIT_FOLDER: &str = ".git";

/// One file a write left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unfinished {
    pub path: PathBuf,
    /// The record it was written for.
    pub record: PathBuf,
    /// Whether the process that wrote it still runs, or may: it is that one's to finish.
    pub writer_runs: bool,
    /// It is the record as it was, or part of a change to it, rather than a copy to drop.
    set_aside: bool,
}

/// The unfinished write the file at `path` is; `None` for any other file.
fn read(path: &Path) -> Option<Unfinished> {
    let name = path.file_name()?.to_str()?;
    let (record, pid, set_aside) = if let Some((record, pid)) = revise::aside_of(name) {
        (record, pid, true)
    } else if let Some((record, pid)) = write::part_of(name) {
        (record, pid, false)
    } else {
        let (record, pid) = write::earlier_part_of(name)?;
        if !is_copy(path, &path.with_file_name(record)) {
            return None;
        }
        (record, pid, false)
    };
    is_plain_file(path).then(|| Unfinished {
        path: path.to_path_buf(),
        record: path.with_file_name(record),
        writer_runs: pid == std::process::id().to_string()
            || matches!(pid_alive(pid), Alive::Yes | Alive::Unknown),
        set_aside,
    })
}

/// Whether the file at `path` holds the record beside it, or the first part of it, and nothing
/// else. An earlier release named its copies as a person might name a file, so the name alone does
/// not tell one.
fn is_copy(path: &Path, record: &Path) -> bool {
    is_plain_file(path)
        && is_plain_file(record)
        && fs::read(path).is_ok_and(|copy| {
            fs::read(record).is_ok_and(|whole| !copy.is_empty() && whole.starts_with(&copy))
        })
}

/// Every unfinished write in the state folder, in path order. Links, worktrees and any other folder
/// with a repository of its own are passed over.
///
/// # Errors
/// A folder cannot be read.
pub fn find(site: &Site) -> io::Result<Vec<Unfinished>> {
    let mut out = Vec::new();
    let mut stack = vec![site.state().root().to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries = match fs::read_dir(&dir) {
            // Its writer removed it meanwhile.
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            entries => entries?,
        };
        for entry in entries {
            let entry = entry?;
            let path = entry.path();
            if !entry.file_type()?.is_dir() {
                out.extend(read(&path));
            } else if entry.file_name() != GIT_FOLDER && !git::holds_repository(&path) {
                stack.push(path);
            }
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(out)
}

impl Unfinished {
    /// What it is, for a person.
    #[must_use]
    pub fn said(&self) -> String {
        if self.set_aside {
            format!(
                "{} is left of a change to {} that was cut short",
                self.path.display(),
                self.record.display()
            )
        } else {
            format!(
                "{} is an unfinished copy of {} that a stopped command left",
                self.path.display(),
                self.record.display()
            )
        }
    }

    /// Settle it: a change is finished or undone, so its record is whole, and a copy that never took
    /// its record's place is removed. What another one settled already is fine.
    ///
    /// # Errors
    /// A file cannot be read, written or removed, or a process still writes the record.
    pub fn settle(&self) -> io::Result<()> {
        if self.writer_runs || read(&self.path).is_none() {
            return Ok(());
        }
        if self.set_aside {
            revise::recover(self.path.parent().unwrap_or(&self.path))
        } else {
            write::drop_path(&self.path)
        }
    }
}

/// Settle every unfinished write in the state folder whose process is gone, and say what each was.
///
/// # Errors
/// A folder cannot be read, or one could not be settled, which is named.
pub fn settle(site: &Site) -> Result<Vec<String>, String> {
    let found = find(site).map_err(|e| format!("the records cannot be read: {e}"))?;
    found
        .iter()
        .filter(|one| !one.writer_runs)
        .map(|one| {
            one.settle()
                .map(|()| one.said())
                .map_err(|e| format!("{}, and it could not be settled: {e}", one.said()))
        })
        .collect()
}
