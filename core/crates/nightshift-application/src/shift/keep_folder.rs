//! Where a worker keeps what must outlast its worktree and is no code: a folder of its own beside the
//! records of its shift, outside every worktree and archived with the shift. A worktree whose worker
//! was told so goes whole once its work is merged; one whose worker never heard of it does not.

use crate::system::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::shift_records::agent_name_parts;

use crate::checkout::checkouts;
use crate::checkout::worktree_cleanup::enabled;
use crate::project::site::Site;
use crate::record::records;

/// The layout's name for the folder that holds one for each worker.
const KEY: &str = "keep";
/// The field of a worktree's record that names the folder its worker was told of.
const FIELD: &str = "keep";
/// The Coordinator's own folder.
const COORDINATOR: &str = "coordinator";

/// The keep folder of the worker whose site this is, there or not.
fn folder(site: &Site) -> Option<PathBuf> {
    let own = site
        .selected_shift()
        .and_then(|name| agent_name_parts(&name))
        .map_or_else(
            || COORDINATOR.to_owned(),
            |(_, role, item)| format!("{}-{item}", role.word()),
        );
    Some(site.path(KEY)?.join(own))
}

/// Make the keep folder of the worker whose site this is, and note in the records of its worktrees
/// that it is told of it. `None` when it has no worktree of its own, or when merged worktrees stay by
/// the owner's choice: then no folder goes.
///
/// # Errors
/// The owner's choice cannot be read, or the folder or a record cannot be written.
pub fn prepare(site: &Site) -> Result<Option<PathBuf>, String> {
    let own = checkouts::records(site);
    let on = enabled(site)?;
    if own.is_empty() {
        return Ok(None);
    }
    let unwritten = |at: &Path, e: std::io::Error| format!("{}: {e}", at.display());
    let Some(folder) = folder(site).filter(|_| on) else {
        // One that was told before the owner's choice changed is told so no more.
        for (_, record) in own.iter().filter(|(_, record)| is_told(record)) {
            records::set(record, FIELD, "").map_err(|e| unwritten(record, e))?;
        }
        return Ok(None);
    };
    fs::create_dir_all(&folder).map_err(|e| unwritten(&folder, e))?;
    for (_, record) in own {
        records::set(&record, FIELD, &folder.display().to_string())
            .map_err(|e| unwritten(&record, e))?;
    }
    Ok(Some(folder))
}

/// Whether the worker of the worktree `record` names was told that the folder goes whole.
#[must_use]
pub fn is_told(record: &Path) -> bool {
    records::field(record, FIELD).is_some()
}

/// What the worker whose site this is has to know of its worktree's end, in a sentence or two; empty
/// when its worktree stays.
#[must_use]
pub fn said(site: &Site) -> String {
    let told = checkouts::records(site)
        .iter()
        .find_map(|(_, record)| records::field(record, FIELD));
    let Some(folder) = told else {
        return String::new();
    };
    let goes = if site.parent_shift().is_some() {
        "whole once your work is merged, with every file Git ignores in it"
    } else {
        "once the shift is archived, with what a build or an install makes again"
    };
    format!("This worktree is deleted {goes}; its branch and commits stay. Commit what belongs to the code, and put anything else that must stay, such as the result of an experiment, in {folder}, which is archived with the shift.")
}
