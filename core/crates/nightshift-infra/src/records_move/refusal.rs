//! Why a project's records folder cannot be changed: something works in the records, or the new
//! place is one they cannot be kept in.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::layout::{shift_dir, STATE_FOLDER, STATE_VERSION_FILE};

use super::Way;
use crate::git::{holds_repository, GIT_FOLDER};
use crate::paths::{is_scratch, shown};
use crate::site::Site;
use crate::state_dir::is_plain_folder;
use crate::workspace::{holds_records, link_target, owner_of, records_folder, LINK_FILE};
use crate::{fence, lock, projects, shift_folder, starting, watchman_start};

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

/// What uses the records of `site` besides its shifts, said with what lets it stop; `None` when
/// nothing does.
#[must_use]
pub fn in_use_besides(site: &Site) -> Option<String> {
    if let Some(pid) = watchman_start::live_for_project(site.workspace(), "") {
        return Some(format!(
            "a watchman of this project still runs (process {pid}). Stop its shift with {}, and run this again once it has left",
            fence::shift_command(site, "stop-shift")
        ));
    }
    let held = site.path("lock").is_some_and(|dir| lock::held(&dir));
    held.then(|| "another command is writing these records. Run this again in a moment".to_owned())
}

/// What works in the records of `site` now, said with what lets it stop; `None` when nothing does.
pub(super) fn at_work(site: &Site) -> Option<String> {
    let on_a_shift = shifts_at_work(site).first().map(|(shift, who)| {
        format!(
            "{who}. Stop it with {}, and run this again once nothing works on it",
            fence::shift_command(shift, "stop-shift")
        )
    });
    on_a_shift.or_else(|| in_use_besides(site))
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
pub(super) fn place(workspace: &Path, way: Way, from: &Path, to: &Path) -> Result<(), String> {
    on_its_own(workspace, from, to)?;
    if let Some(checkout) = checkout_around(workspace, to) {
        return Err(format!(
            "{} is inside {}, a Git worktree that can be removed with everything in it",
            shown(to),
            shown(&checkout)
        ));
    }
    if let Some(other) = kept_by_another(workspace, way, to) {
        return Err(format!(
            "{} holds the records of another project, {}",
            shown(to),
            shown(&other)
        ));
    }
    if from == to && way == Way::Use {
        return Ok(());
    }
    taken(way, to)
}

/// Whether `to` is a folder apart from the project's own and from the records.
fn on_its_own(workspace: &Path, from: &Path, to: &Path) -> Result<(), String> {
    let place = shown(to);
    let name = to.file_name().unwrap_or_default();
    if workspace.starts_with(to) {
        return Err(format!(
            "{place} is the project's own folder, or holds it; name a folder for the records alone"
        ));
    }
    if to.components().any(|part| part.as_os_str() == GIT_FOLDER) {
        return Err(format!("{place} is inside {GIT_FOLDER}, which is Git's own"));
    }
    if is_scratch(to) && !is_scratch(workspace) {
        return Err(format!(
            "{place} is in a scratch folder, which does not last"
        ));
    }
    let around = to.ancestors().skip(1).find(|above| {
        !workspace.starts_with(above) && (*above == from || holds_records(above))
    });
    if let Some(records) = around {
        return Err(format!(
            "{place} is inside the records folder {} itself",
            shown(records)
        ));
    }
    if from != to && from.starts_with(to) {
        return Err(format!(
            "{place} holds the records folder {}",
            shown(from)
        ));
    }
    if name == STATE_FOLDER && to != workspace.join(STATE_FOLDER) {
        return Err(format!(
            "a folder called {STATE_FOLDER} holds the records of the folder it is in, so {place} would belong to another one; choose another name"
        ));
    }
    if name == LINK_FILE {
        return Err(format!(
            "{LINK_FILE} is the name of the project's link; choose another name"
        ));
    }
    Ok(())
}

/// The checkout that holds `to` and that its repository can remove: a linked worktree or a
/// submodule, unless the project itself is in it.
fn checkout_around(workspace: &Path, to: &Path) -> Option<PathBuf> {
    let top = to.ancestors().skip(1).find(|above| holds_repository(above))?;
    let linked = !top.join(GIT_FOLDER).is_dir();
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
        let there = to.ancestors().find(|folder| folder.is_dir())?;
        let owner = owner_of(there).filter(|owner| owner != workspace)?;
        // A project that is itself inside another one's records keeps its own in its own folder.
        let in_the_project =
            to.starts_with(workspace) && workspace.starts_with(records_folder(&owner));
        (!in_the_project).then_some(owner)
    })
}

/// Whether what is at `to` lets `way` put the records there.
fn taken(way: Way, to: &Path) -> Result<(), String> {
    let place = shown(to);
    let is_there = fs::symlink_metadata(to).is_ok();
    match way {
        Way::Move if is_there => Err(format!(
            "{place} is there already, and nothing is moved over it"
        )),
        Way::Fresh if is_there && !unused(to) => Err(if holds_records(to) {
            format!("{place} holds records already; ns records-folder use \"{place}\" takes them into use")
        } else {
            format!("{place} is there already, and is not empty")
        }),
        Way::Use if !is_there => Err(format!("{place} is not there")),
        Way::Use if !holds_records(to) => Err(format!("{place} holds no Nightshift records")),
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
