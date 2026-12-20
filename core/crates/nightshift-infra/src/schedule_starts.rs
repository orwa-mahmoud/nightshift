//! Where the starts of a schedule are recorded: the folder `starts/<schedule-id>/` inside the
//! schedules folder the schedule is in.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use nightshift_domain::layout::{LAYOUT_3_STARTS_FOLDER, STARTS_FOLDER};

use crate::state_dir::{is_plain_file, is_plain_folder};

/// The folder of schedules the person keeps for every project; `None` with no home to keep it in.
#[must_use]
pub fn person_schedules() -> Option<PathBuf> {
    crate::paths::user_folder().map(|f| f.join("schedules"))
}

/// How long a prompt's start with no end may wait in the earlier folder for the app that recorded it
/// to say how it ended.
const STILL_WORKING: Duration = Duration::from_hours(24);

/// The folder the schedules in `schedules` record their starts in. A project not migrated yet
/// keeps its earlier folder until it is. No migration visits the person's own folder, so what is in
/// its earlier one, an app of an earlier version still writing there included, joins the current one
/// each time it is asked for.
///
/// # Errors
/// What the person's earlier folder holds cannot be read or moved.
pub fn folder(schedules: &Path) -> io::Result<PathBuf> {
    let (now, before) = (
        schedules.join(STARTS_FOLDER),
        schedules.join(LAYOUT_3_STARTS_FOLDER),
    );
    if !is_plain_folder(&before) {
        return Ok(now);
    }
    if person_schedules().as_deref() == Some(schedules) {
        join(&before, &now)?;
        return Ok(now);
    }
    Ok(if now.exists() { now } else { before })
}

/// Moves every start kept in `before` to the same schedule's folder in `now`, and removes the folders
/// that leaves empty. One that `now` already holds, and one its app still works on, stay.
fn join(before: &Path, now: &Path) -> io::Result<()> {
    for schedule in entries(before)?.iter().filter(|p| is_plain_folder(p)) {
        let into = now.join(schedule.file_name().unwrap_or_default());
        for start in entries(schedule)?.iter().filter(|p| is_plain_file(p)) {
            let to = into.join(start.file_name().unwrap_or_default());
            if to.exists() || still_working(start)? {
                continue;
            }
            fs::create_dir_all(&into)?;
            unless_gone(fs::rename(start, &to))?;
        }
        remove_empty(schedule)?;
    }
    remove_empty(before)
}

fn entries(dir: &Path) -> io::Result<Vec<PathBuf>> {
    match fs::read_dir(dir) {
        Ok(all) => all.map(|e| e.map(|e| e.path())).collect(),
        // Another reader joined it meanwhile.
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

/// Whether the record in `file` is of a prompt an open app may still be working on.
fn still_working(file: &Path) -> io::Result<bool> {
    let text = match fs::read_to_string(file) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        read => read?,
    };
    let says = |key: &str| {
        text.lines()
            .skip(1)
            .take_while(|l| *l != "---")
            .any(|l| l.strip_prefix(key).is_some_and(|l| l.starts_with(':')))
    };
    if !says("session") || says("ended") || says("outcome") {
        return Ok(false);
    }
    let written = fs::metadata(file)?.modified()?;
    Ok(written.elapsed().is_ok_and(|age| age < STILL_WORKING))
}

fn remove_empty(dir: &Path) -> io::Result<()> {
    if entries(dir)?.is_empty() {
        unless_gone(fs::remove_dir(dir))?;
    }
    Ok(())
}

/// `done`, with what another reader moved or removed, or wrote to, meanwhile counted as done.
fn unless_gone(done: io::Result<()>) -> io::Result<()> {
    match done {
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::DirectoryNotEmpty
            ) =>
        {
            Ok(())
        }
        done => done,
    }
}
