//! What projects, conversations and shifts that are over leave on the disk, and Nightshift or a tool
//! makes again: the record index of a project that is gone, what was kept of a conversation whose
//! transcript is gone, and the build output of shifts that are over. It goes by itself. No record goes,
//! and nothing a person wrote.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::host::loop_guard::STREAK_ENDING;
use crate::host::observed;
use crate::installed::core_release::{self, INDEX_ENDING};
use crate::left_worktrees;
use crate::project::projects::{self, Listed};
use crate::project::site::Site;
use crate::system::fs::{self, OnDisk as _};
use crate::system::{clock, process, record_index};

/// The command that clears them, which Nightshift starts itself as a shift ends.
pub const VERB: &str = "clear-leftovers";

/// How long what was kept of a conversation stays after it was written, whatever became of the
/// conversation: a host may write the transcript later than Nightshift hears of it.
const CONVERSATION_RESTS: Duration = Duration::from_hours(7 * 24);

/// Clears them all, and returns a line for each thing that went. What cannot be cleared is told and
/// left.
#[must_use]
pub fn clear() -> Vec<String> {
    let mut told = Vec::new();
    for (what, cleared) in [
        ("record indexes", indexes()),
        ("conversations", conversations()),
    ] {
        match cleared {
            Ok(0) => {}
            Ok(gone) => told.push(format!("cleared {what} nothing uses: {gone}")),
            Err(why) => eprintln!("ns: old {what} stay: {why}"),
        }
    }
    match Listed::read() {
        Ok(listed) => told.extend(listed.projects().flat_map(|p| builds(Path::new(&p.path)))),
        Err(why) => eprintln!("ns: old build output stays: {why}"),
    }
    told
}

/// Starts [`clear`] beside the work, for the shift of `site` that ended.
pub fn start(site: &Site) {
    if site.parent_shift().is_some() {
        return;
    }
    let started = crate::system::env::current_exe().and_then(|exe| {
        let argv = [exe.display().to_string(), VERB.to_owned()];
        // Outside the project, whose folder it would hold open on Windows.
        process::detach(&crate::system::env::temp_dir(), None, &argv, &[])
    });
    if let Err(e) = started {
        eprintln!("ns: old build output and indexes were not cleared: {e}");
    }
}

/// Removes the index of every project that is not on the person's list, and says how many went. One of
/// a project that is only not listed is built again from its records when somebody asks.
fn indexes() -> Result<usize, String> {
    let Some(folder) = core_release::record_indexes() else {
        return Ok(0);
    };
    let needed: BTreeSet<PathBuf> = projects::paths()?
        .into_iter()
        .chain(Listed::read()?.projects().map(|p| p.path.clone()))
        .flat_map(|path| {
            let path = PathBuf::from(path);
            [fs::resolved_or_same(&path), path]
        })
        .filter_map(|path| core_release::record_index(&path))
        .collect();
    let mut gone = 0;
    for file in files_in(&folder)? {
        if file.extension() != Some(OsStr::new(INDEX_ENDING)) || needed.contains(&file) {
            continue;
        }
        match record_index::forget(&file) {
            Ok(()) => gone += 1,
            Err(why) => eprintln!("ns: an old record index stays: {why}"),
        }
    }
    Ok(gone)
}

/// Removes what was kept of each conversation that is over: where its transcript was, once that is
/// gone, and the failures it had in a row. Says how many files went.
fn conversations() -> Result<usize, String> {
    let Some(folder) = observed::transcripts() else {
        return Ok(0);
    };
    let mut gone = 0;
    for file in files_in(&folder)? {
        let rests = fs::modified(&file)
            .and_then(|at| clock::age(at).ok())
            .is_some_and(|age| age >= CONVERSATION_RESTS);
        if !rests || !is_over(&file) {
            continue;
        }
        match fs::drop_file(&file) {
            Ok(()) => gone += 1,
            Err(e) => eprintln!("ns: {} stays: {e}", file.display()),
        }
    }
    Ok(gone)
}

/// Whether the conversation that `file` was kept for is over: its transcript is gone, or the file
/// only counts failures in a row.
fn is_over(file: &Path) -> bool {
    if file.extension() == Some(OsStr::new(STREAK_ENDING)) {
        return true;
    }
    fs::read_to_string(file).is_ok_and(|held| {
        let transcript = Path::new(held.trim_end());
        transcript.is_absolute()
            && matches!(fs::symlink_metadata(transcript),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound)
    })
}

fn files_in(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let found = fs::paths_in(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    Ok(found.into_iter().filter(|path| path.holds_file()).collect())
}

/// Clears the old build output of `project`: a line for each worktree that gave room back.
fn builds(project: &Path) -> Vec<String> {
    if !project.holds_folder() {
        return Vec::new();
    }
    match left_worktrees::clear_old_builds(project) {
        Ok(cleared) => cleared
            .into_iter()
            .filter(|(_, done)| done.removed > 0)
            .map(|(path, done)| {
                format!(
                    "cleared the build output in {}, which gave back {}",
                    path.display(),
                    done.freed
                )
            })
            .collect(),
        Err(why) => {
            eprintln!("ns: old build output stays: {why}");
            Vec::new()
        }
    }
}
