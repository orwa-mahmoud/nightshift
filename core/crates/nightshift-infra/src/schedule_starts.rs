//! Where the starts of a schedule are recorded: the folder `starts/<schedule-id>/` inside the
//! schedules folder the schedule is in.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::layout::{LAYOUT_3_STARTS_FOLDER, STARTS_FOLDER};

use crate::state_dir::is_plain_folder;

/// The folder of schedules the person keeps for every project; `None` with no home to keep it in.
#[must_use]
pub fn person_schedules() -> Option<PathBuf> {
    crate::paths::user_folder().map(|f| f.join("schedules"))
}

/// The folder the schedules in `schedules` record their starts in. A project not migrated yet
/// keeps its earlier folder until it is. No migration visits the person's own folder, so its
/// earlier one takes the current name the first time it is asked for.
///
/// # Errors
/// The person's earlier folder cannot be renamed.
pub fn folder(schedules: &Path) -> io::Result<PathBuf> {
    let (now, before) = (
        schedules.join(STARTS_FOLDER),
        schedules.join(LAYOUT_3_STARTS_FOLDER),
    );
    if now.exists() || !is_plain_folder(&before) {
        return Ok(now);
    }
    if person_schedules().as_deref() != Some(schedules) {
        return Ok(before);
    }
    match fs::rename(&before, &now) {
        // Another reader renamed it meanwhile.
        Err(e) if e.kind() == io::ErrorKind::NotFound && now.exists() => Ok(now),
        done => done.map(|()| now),
    }
}
