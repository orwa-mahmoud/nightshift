//! Every worktree of a project, by the records that name them: the ones Nightshift made for a shift or
//! an agent, live or filed, and the ones a session made by itself.

use crate::system::fs::OnDisk as _;
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::layout::shifts;

use crate::checkout::checkouts;
use crate::checkout::session_worktrees;
use crate::checkout::worktree_aside;
use crate::filing::archive;
use crate::filing::filed_shift;
use crate::project::paths;
use crate::project::site::Site;
use crate::record::record_files;

/// One worktree the records name.
#[derive(Debug, Clone)]
pub struct Place {
    /// Where it really is, links followed.
    pub path: PathBuf,
    /// Its path as the records give it.
    pub shown: PathBuf,
    /// The record that names it.
    pub record: PathBuf,
    /// The shift it belongs to, by the name its folder has; empty when no shift is known.
    pub shift: String,
}

/// One shift or agent, live or filed: the name of the shift's folder, and its own runtime folder.
pub struct Run {
    pub shift: String,
    pub runtime: PathBuf,
}

/// Every shift and agent of the project, live and filed.
///
/// # Errors
/// A folder of the records cannot be read.
pub fn runs(site: &Site) -> io::Result<Vec<Run>> {
    // Every record of a worktree is in one folder, the one that holds the only one's.
    let folder_of = |record: Option<PathBuf>| record?.parent().map(Path::to_path_buf);
    let mut out = Vec::new();
    let mut add = |shift: String, record: Option<PathBuf>| {
        out.extend(folder_of(record).map(|runtime| Run { shift, runtime }));
    };
    if site.keeps_shifts() {
        for name in shifts(site.state()) {
            let of = site.for_shift(&name);
            add(of.parent_shift().unwrap_or(name), of.path(checkouts::ONLY));
        }
    } else {
        add(String::new(), site.path(checkouts::ONLY));
    }
    for (shift, dir) in filed_named(site)? {
        add(
            shift,
            filed_shift::in_folder(site.table(), &dir, checkouts::ONLY),
        );
    }
    Ok(out)
}

/// Every record of a worktree that Nightshift made for a live or a filed shift, or one of its agents.
///
/// # Errors
/// A folder of the records cannot be read.
pub fn records(site: &Site) -> io::Result<Vec<PathBuf>> {
    Ok(runs(site)?
        .iter()
        .flat_map(|run| checkouts::records_in(&run.runtime))
        .collect())
}

/// Every worktree those records name.
///
/// # Errors
/// A folder of the records cannot be read.
pub fn made(site: &Site) -> io::Result<Vec<Place>> {
    Ok(named_in(&runs(site)?, checkouts::records_in))
}

/// Every worktree of the project, whoever made it, each path once for each record that names it.
///
/// # Errors
/// A folder of the records cannot be read.
pub fn all(site: &Site) -> io::Result<Vec<Place>> {
    let runs = runs(site)?;
    let mut out = named_in(&runs, checkouts::records_in);
    let mut add = |more: Vec<Place>| {
        for one in more {
            if one.path.holds_folder() && !out.iter().any(|known| known.path == one.path) {
                out.push(one);
            }
        }
    };
    add(named_in(&runs, session_worktrees::claimed_in));
    let unclaimed = session_worktrees::unclaimed(site);
    add(unclaimed
        .into_iter()
        .filter_map(|record| place(String::new(), record))
        .collect());
    Ok(out)
}

/// Every worktree a shift of the project, or one of its agents, has on record, once for each shift
/// that does: several may have worked in the same one.
///
/// # Errors
/// A folder of the records cannot be read.
pub fn of_shifts(site: &Site) -> io::Result<Vec<Place>> {
    let runs = runs(site)?;
    let mut out = named_in(&runs, checkouts::records_in);
    out.extend(named_in(&runs, session_worktrees::claimed_in));
    Ok(out)
}

fn named_in(runs: &[Run], records: impl Fn(&Path) -> Vec<PathBuf>) -> Vec<Place> {
    runs.iter()
        .flat_map(|run| {
            records(&run.runtime)
                .into_iter()
                .filter_map(|record| place(run.shift.clone(), record))
        })
        .collect()
}

/// The worktree `record` names, of the shift whose folder is called `shift`.
fn place(shift: String, record: PathBuf) -> Option<Place> {
    let shown = worktree_aside::named_by(&record)?;
    Some(Place {
        path: paths::resolved_as_far(&shown),
        shown,
        record,
        shift,
    })
}

/// The folder of every shift filed in the project's archive, and of each of its agents, with the
/// name of the shift each belongs to.
fn filed_named(site: &Site) -> io::Result<Vec<(String, PathBuf)>> {
    let Some(root) = archive::root(site) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for shift in filed_shift::folders(&root)? {
        let name = shift
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let agents = filed_shift::agents_folder(&shift);
        let (names, _) = record_files::entries(&agents)
            .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", agents.display())))?;
        out.extend(names.iter().map(|agent| (name.clone(), agents.join(agent))));
        out.push((name, shift));
    }
    Ok(out)
}
