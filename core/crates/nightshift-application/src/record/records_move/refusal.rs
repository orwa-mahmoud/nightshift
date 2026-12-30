//! Why a project's records folder cannot be changed: something works in the records, or the new
//! place is one they cannot be kept in.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use nightshift_domain::layout::{shift_dir, STATE_FOLDER, STATE_VERSION_FILE};

use super::Way;
use crate::checkout::git::{holds_repository, GIT_FOLDER};
use crate::filing::shift_folder;
use crate::planning::starting;
use crate::project::paths::{is_scratch, shown};
use crate::project::projects;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_folder;
use crate::project::workspace::{holds_records, link_target, owner_of, records_folder, LINK_FILE};
use crate::record::said::{said, Said};
use crate::shift::fence;
use crate::shift::watchman_start;
use crate::system::lock;

/// The shifts of `site` that something works on now, or that wait to be worked on, each with who
/// does.
#[must_use]
pub fn shifts_at_work(site: &Site) -> Vec<(Site, String)> {
    site.each_shift()
        .into_iter()
        .filter_map(|shift| {
            let who = works_on(&shift)?;
            Some((shift, who))
        })
        .collect()
}

/// That `who` works on `shift`, with what lets the records move.
#[must_use]
pub fn stop_first(shift: &Site, who: &str) -> String {
    format!(
        "{who}. Stop it with {}, and run this again once nothing works on it",
        fence::shift_command(shift, "stop-shift")
    )
}

/// What uses the records of `site` besides its shifts, said with what lets it stop; `None` when
/// nothing does.
#[must_use]
pub fn in_use_besides(site: &Site) -> Option<String> {
    besides(site).map(String::from)
}

fn besides(site: &Site) -> Option<Said> {
    if let Some(pid) = watchman_start::live_for_project(site.workspace(), "") {
        return Some(said!(
            "recordsWatchmanAtWork",
            "a watchman of this project still runs (process {pid}). Stop its shift with {command}, and run this again once it has left",
            pid = pid,
            command = fence::shift_command(site, "stop-shift")
        ));
    }
    let is_written = site
        .path("lock")
        .is_some_and(|dir| lock::stays_held(&dir, lock::SHORT_WAIT));
    is_written.then(|| {
        said!(
            "recordsBeingWritten",
            "another command is writing these records. Run this again in a moment"
        )
    })
}

/// What works in the records of `site` now, said with what lets it stop; `None` when nothing does.
pub(super) fn at_work(site: &Site) -> Option<Said> {
    let on_a_shift = shifts_at_work(site).first().map(|(shift, who)| {
        let name = shift.selected_shift().unwrap_or_default();
        let said = if name.is_empty() {
            said!("recordsShiftAtWorkUnnamed", "a shift is at work")
        } else {
            said!(
                "recordsShiftAtWork",
                "the shift {shift} is at work",
                shift = name
            )
        };
        said.with_text(stop_first(shift, who))
    });
    on_a_shift.or_else(|| besides(site))
}

/// Who works on the shift `site` selects, or that it waits to be worked on.
fn works_on(site: &Site) -> Option<String> {
    let name = site.selected_shift().unwrap_or_default();
    let called = if name.is_empty() {
        "the shift".to_owned()
    } else {
        format!("the shift {name}")
    };
    if starting::under_way(site) {
        return Some(format!("{called} is being started"));
    }
    let occupied = fence::occupant(site).map(|occupant| occupant.works(&called));
    let folder = || shift_dir(site.state(), &name).map(|rel| site.state().root().join(rel));
    occupied
        .or_else(|| {
            (site.is_live() && !fence::site_paused(site)).then(|| format!("{called} is started"))
        })
        .or_else(|| shift_folder::at_work(site, &folder()?))
}

/// Why the records of the project at `workspace`, which are in `from`, cannot be kept in `to` the way
/// `way` puts them there.
///
/// # Errors
/// The reason, with the place it is about.
pub(super) fn place(workspace: &Path, way: Way, from: &Path, to: &Path) -> Result<(), Said> {
    on_its_own(workspace, from, to)?;
    if let Some(checkout) = checkout_around(workspace, to) {
        return Err(said!(
            "recordsInWorktree",
            "{folder} is inside {worktree}, a Git worktree that can be removed with everything in it",
            folder = shown(to),
            worktree = shown(&checkout)
        ));
    }
    if let Some(other) = kept_by_another(workspace, way, to) {
        return Err(said!(
            "recordsOfAnother",
            "{folder} holds the records of another project, {project}",
            folder = shown(to),
            project = shown(&other)
        ));
    }
    if from == to && way == Way::Use {
        return Ok(());
    }
    taken(way, to)
}

/// Whether `to` is a folder apart from the project's own and from the records.
fn on_its_own(workspace: &Path, from: &Path, to: &Path) -> Result<(), Said> {
    let place = shown(to);
    let name = to.file_name().unwrap_or_default();
    if workspace.starts_with(to) {
        return Err(said!(
            "recordsNeedOwnFolder",
            "{folder} is the project's own folder, or holds it; name a folder for the records alone",
            folder = place
        ));
    }
    if to.components().any(|part| part.as_os_str() == GIT_FOLDER) {
        return Err(said!(
            "recordsInGit",
            "{folder} is inside {git}, which is Git's own",
            folder = place,
            git = GIT_FOLDER
        ));
    }
    if is_scratch(to) && !is_scratch(workspace) {
        return Err(said!(
            "recordsInScratch",
            "{folder} is in a scratch folder, which does not last",
            folder = place
        ));
    }
    let around = to
        .ancestors()
        .skip(1)
        .find(|above| !workspace.starts_with(above) && (*above == from || holds_records(above)));
    if let Some(records) = around {
        return Err(said!(
            "recordsInRecords",
            "{folder} is inside the storage location {records} itself",
            folder = place,
            records = shown(records)
        ));
    }
    if from != to && from.starts_with(to) {
        return Err(said!(
            "recordsAroundRecords",
            "{folder} holds the storage location {records}",
            folder = place,
            records = shown(from)
        ));
    }
    if name == STATE_FOLDER && to != workspace.join(STATE_FOLDER) {
        return Err(said!(
            "recordsNameTaken",
            "a folder called {name} holds the records of the folder it is in, so {folder} would belong to another one; choose another name",
            name = STATE_FOLDER,
            folder = place
        ));
    }
    if name == LINK_FILE {
        return Err(said!(
            "recordsLinkName",
            "{name} is the name of the project's link; choose another name",
            name = LINK_FILE
        ));
    }
    Ok(())
}

/// The checkout that holds `to` and that its repository can remove: a linked worktree or a
/// submodule, unless the project itself is in it.
fn checkout_around(workspace: &Path, to: &Path) -> Option<PathBuf> {
    let top = to
        .ancestors()
        .skip(1)
        .find(|above| holds_repository(above))?;
    let linked = !top.join(GIT_FOLDER).holds_folder();
    (linked && !workspace.starts_with(top)).then(|| top.to_path_buf())
}

/// The other project whose records are in `to` or around it. A folder this project used before, or
/// that its own link names, is its own as well.
fn kept_by_another(workspace: &Path, way: Way, to: &Path) -> Option<PathBuf> {
    let its_own = || {
        link_target(workspace).as_deref() == Some(to)
            || projects::records_before(workspace)
                .iter()
                .any(|folder| folder == to)
    };
    if way == Way::Use && its_own() {
        return None;
    }
    let listed = projects::records_by_project()
        .into_iter()
        .find(|(project, records)| records == to && project != workspace)
        .map(|(project, _)| project);
    listed.or_else(|| {
        let there = to.ancestors().find(|folder| folder.holds_folder())?;
        let owner = owner_of(there).filter(|owner| owner != workspace)?;
        // A project that is itself inside another one's records keeps its own in its own folder.
        let in_the_project =
            to.starts_with(workspace) && workspace.starts_with(records_folder(&owner));
        (!in_the_project).then_some(owner)
    })
}

/// Whether what is at `to` lets `way` put the records there.
fn taken(way: Way, to: &Path) -> Result<(), Said> {
    let place = shown(to);
    let is_there = to.is_named();
    match way {
        Way::Move if is_there => Err(said!(
            "recordsFolderTaken",
            "{folder} is there already, and nothing is moved over it",
            folder = place
        )),
        Way::Fresh if is_there && !unused(to) => Err(if holds_records(to) {
            said!(
                "recordsFolderHeld",
                "{folder} holds records already; ns records-folder use \"{folder}\" takes them into use",
                folder = place
            )
        } else {
            said!(
                "recordsFolderNotEmpty",
                "{folder} is there already, and is not empty",
                folder = place
            )
        }),
        Way::Use if !is_there => Err(said!(
            "recordsFolderMissing",
            "{folder} is not there",
            folder = place
        )),
        Way::Use if !holds_records(to) => Err(said!(
            "recordsFolderHasNone",
            "{folder} holds no Nightshift records",
            folder = place
        )),
        Way::Move | Way::Fresh | Way::Use => Ok(()),
    }
}

/// Whether `folder` is an empty one, or holds only the marker setting it up began with.
fn unused(folder: &Path) -> bool {
    is_plain_folder(folder)
        && fs::read_dir(folder).is_ok_and(|mut all| {
            all.all(|entry| entry.is_ok_and(|e| e.file_name() == STATE_VERSION_FILE))
        })
}
