//! The worktrees a project's shifts left: which of them can go because their work is merged, why each
//! other one stays, and taking one away when the owner chooses it.

use crate::system::fs::OnDisk as _;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::at_once;
use crate::checkout::checkouts;
use crate::checkout::project_disk;
use crate::checkout::project_worktrees::{self, Place};
use crate::checkout::worktree_aside;
use crate::checkout::worktree_build::Cleared;
use crate::checkout::worktree_choice;
use crate::checkout::worktree_cleanup::{self as cleanup, Fate, When};
use crate::checkout::worktree_contents::Occupants;
use crate::checkout::worktree_release::{self, Loss, Of, Released, Stray};
use crate::project::site::Site;
use crate::record::records::field;
use nightshift_domain::shift_records::ShiftState;
use nightshift_domain::worktree_keep::{Choice, Keep};

use crate::app::shifts::{self, Role, Shift};

/// One worktree that is still there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Left {
    pub path: PathBuf,
    pub branch: String,
    /// The title of the shift it was made for, and the name its folder has.
    pub shift: String,
    pub folder: String,
    /// That shift is archived.
    pub archived: bool,
    /// Why it stays, by the contract's word, with the files it stays for; `None` when its work is
    /// merged and nothing in it would be lost.
    pub stays: Option<(String, Vec<String>)>,
    /// What would be lost if the owner took it away all the same; `None` when it can go without a
    /// loss, or cannot go at all.
    pub loss: Option<Loss>,
}

fn stays(why: &Keep) -> (String, Vec<String>) {
    (why.key().to_owned(), why.files().to_vec())
}

/// Why the worktree of `record`, which an archived shift left, stays, and what would be lost with it.
/// Nothing works on such a shift any more, so its owner may take it away with what it holds, except
/// where [`worktree_release::loss`] says otherwise.
fn left_behind(
    project: &Path,
    record: &Path,
    why: &Keep,
    occupants: &Occupants,
) -> ((String, Vec<String>), Option<Loss>) {
    match worktree_release::loss(project, record, occupants) {
        Err(why) => (stays(&why), None),
        Ok(loss) => {
            let (key, files) = stays(why);
            let compared = matches!(why, Keep::NotMerged { .. })
                .then(|| cleanup::stayed(record))
                .flatten();
            ((compared.unwrap_or(key), files), Some(loss))
        }
    }
}

/// The records of the worktrees that follow the shift's own rules: its own, once it is done, and
/// every one of a filed shift.
fn settled_records(shift: &Shift) -> Vec<(PathBuf, Of<'static>)> {
    if !is_over(shift) {
        return Vec::new();
    }
    let runtime = |dir: &Path| dir.join(nightshift_domain::layout::RUNTIME_FOLDER);
    let mut out: Vec<(PathBuf, Of)> = checkouts::records_in(&runtime(&shift.dir))
        .into_iter()
        .map(|record| (record, Of::Shift))
        .collect();
    if shift.archive.is_some() {
        let agents = shift.dir.join(nightshift_domain::layout::AGENTS_FOLDER);
        let mut dirs: Vec<PathBuf> = crate::system::fs::read_dir(agents)
            .into_iter()
            .flatten()
            .filter_map(|e| Some(e.ok()?.path()))
            .filter(|p| p.holds_folder())
            .collect();
        dirs.sort();
        out.extend(
            dirs.iter()
                .flat_map(|dir| checkouts::records_in(&runtime(dir)))
                .map(|record| (record, Of::Agent("agent"))),
        );
    }
    out
}

/// Whether the folder the record names is there, under its own name or the one a removal that was
/// cut short gave it.
fn is_there(record: &Path) -> Option<PathBuf> {
    let path = PathBuf::from(field(record, "path")?);
    worktree_aside::place(record, &path)
        .holds_folder()
        .then_some(path)
}

fn coordinators(project: &Path) -> Result<Vec<Shift>, String> {
    Ok(shifts::recorded(project)
        .map_err(|e| format!("the shifts of {} cannot be read: {e:?}", project.display()))?
        .into_iter()
        .filter(|s| s.role == Role::Shift)
        .collect())
}

fn site_of(project: &Path, shift: &Shift) -> Result<Site, String> {
    Site::open(project, None)
        .map(|s| s.for_shift(&shift.live_name))
        .map_err(|e| format!("the records of {} cannot be read: {e}", project.display()))
}

/// Whose worktree a record is of, which says what decides about it.
enum Whose {
    /// A Builder's of a shift that is not filed, in the repository of this name.
    Builder {
        site: Box<Site>,
        agent: String,
        repository: String,
    },
    Settled(Of<'static>),
}

/// The worktrees of `shift`, by their records.
fn records_of(project: &Path, shift: &Shift) -> Result<Vec<(Whose, PathBuf)>, String> {
    let mut out = Vec::new();
    if shift.archive.is_none() {
        let site = Box::new(site_of(project, shift)?);
        for (agent, repository, record) in cleanup::of_builders(&site) {
            let site = site.clone();
            let whose = Whose::Builder {
                site,
                agent,
                repository,
            };
            out.push((whose, record));
        }
    }
    out.extend(
        settled_records(shift)
            .into_iter()
            .map(|(record, of)| (Whose::Settled(of), record)),
    );
    Ok(out)
}

/// How the worktree of `record`, which `shift` made, stands now; `None` for one that is gone.
fn left(
    project: &Path,
    shift: &Shift,
    whose: &Whose,
    record: &Path,
    occupants: &Occupants,
) -> Option<Left> {
    let archived = shift.archive.is_some();
    let (path, branch, stays, loss) = match whose {
        Whose::Builder {
            site,
            agent,
            repository,
        } => {
            let one =
                cleanup::look_beside(site, agent, repository, record, When::Offered, occupants);
            let why = match &one.fate {
                Fate::Removed => None,
                Fate::Gone => return None,
                Fate::Kept(why) => Some(stays(why)),
                Fate::Failed(_) | Fate::Unread(_) => Some(("unknown".to_owned(), Vec::new())),
            };
            (one.path, one.branch, why, None)
        }
        Whose::Settled(of) => {
            let path = is_there(record)?;
            let (why, loss) = match worktree_release::may_go(project, record, *of, occupants) {
                Ok(()) => (None, None),
                Err(why) if archived => {
                    let (why, loss) = left_behind(project, record, &why, occupants);
                    (Some(why), loss)
                }
                Err(why) => (Some(stays(&why)), None),
            };
            (path, field(record, "branch").unwrap_or_default(), why, loss)
        }
    };
    Some(Left {
        path,
        branch,
        shift: shift.title.clone(),
        folder: shift.archive.as_ref().unwrap_or(&shift.live_name).clone(),
        archived,
        stays,
        loss,
    })
}

/// Every worktree the project's shifts have, as each stands now. Changes nothing.
///
/// # Errors
/// The shifts cannot be read.
pub fn all(project: &Path) -> Result<Vec<Left>, String> {
    let shifts = coordinators(project)?;
    let mut trees = Vec::new();
    for shift in &shifts {
        for (whose, record) in records_of(project, shift)? {
            trees.push((shift, whose, record));
        }
    }
    let folders: Vec<PathBuf> = trees
        .iter()
        .filter_map(|(_, _, record)| is_there(record))
        .collect();
    let occupants = Occupants::of(folders.iter().map(PathBuf::as_path));
    let looked = std::thread::scope(|scope| {
        // Asked for beside the rest, since the worktrees that may go all wait for it.
        if !folders.is_empty() {
            scope.spawn(|| occupants.read());
        }
        at_once::each(&trees, |(shift, whose, record)| {
            left(project, shift, whose, record, &occupants)
        })
    });
    Ok(looked.into_iter().flatten().collect())
}

/// What the report says of the worktree at `path`, which stays: what would be lost with it, and the command that takes it away all the same.
fn offer(project: &Path, record: &Path, path: &Path, archived: bool) -> String {
    let loss = match worktree_release::loss(project, record, &Occupants::default()) {
        Ok(loss) => loss,
        Err(why) => return format!("\nit cannot be taken away as it stands: {why}"),
    };
    let files = if loss.files.is_empty() {
        "no file would be lost with it, and its branch stays".to_owned()
    } else {
        format!(
            "these files would be lost with it, and its branch stays:\n  {}",
            loss.files.join("\n  ")
        )
    };
    // A shift that is not filed keeps in its log why its Coordinator discarded something.
    let why = if archived {
        ""
    } else {
        " --why \"<why it is not needed>\""
    };
    format!(
        "\n{files}\nto take it away all the same: ns release-worktrees --worktree \"{}\" --losing {}{why}",
        path.display(),
        loss.approval
    )
}

/// Take away the worktree at `path` of a shift that is done: what the report says of it, and whether
/// it is gone. One that an `archived` shift left also goes with what only it holds, by the approval in
/// `losing`.
fn take_settled(
    project: &Path,
    (record, of): (&Path, Of),
    path: &Path,
    archived: bool,
    losing: Option<&str>,
) -> (bool, String) {
    let shown = path.display();
    if let Some(approval) = losing.filter(|_| archived) {
        let branch = field(record, "branch").unwrap_or_default();
        return match worktree_release::discard(project, record, approval) {
            Ok(()) => (
                true,
                format!("removed the worktree {shown}; branch {branch} is kept"),
            ),
            Err(why) => (false, format!("kept the worktree {shown}: {why}")),
        };
    }
    match worktree_release::release(project, record, of) {
        Released::Removed(line) => (true, line),
        Released::Kept(line) if archived => (false, line + &offer(project, record, path, true)),
        Released::Kept(line) => (false, line),
        Released::Untouched => (false, format!("{shown} is no worktree, so it stays")),
    }
}

/// Take away the worktree at `path` of a Builder of the `site`'s shift, which is not filed: what the
/// report says of it, and whether it is gone. Changes nobody committed go by the approval in `losing`,
/// with `why` for the shift log. `None` when no Builder of the shift has it.
fn take_builders(
    project: &Path,
    site: &Site,
    path: &Path,
    losing: Option<&str>,
    why: Option<&str>,
) -> Result<Option<(bool, String)>, String> {
    let Some((_, _, record)) = cleanup::at(site, path) else {
        return Ok(None);
    };
    let taken = match (losing, why) {
        (None, _) => cleanup::take_one(site, path)?,
        (Some(approval), Some(why)) => worktree_choice::discard(site, path, approval, why)?,
        (Some(_), None) => return Err(
            "its shift is not archived, so say why with --why \"<reason>\"; the shift log keeps it"
                .to_owned(),
        ),
    };
    Ok(taken.map(|one| {
        let gone = matches!(one.fate, Fate::Removed | Fate::Gone);
        let decides =
            matches!(&one.fate, Fate::Kept(kept) if kept.choice() == Some(Choice::Changes));
        let more = if decides && cleanup::enabled(site) == Ok(true) {
            offer(project, &record, path, false)
        } else {
            String::new()
        };
        (gone, one.to_string() + &more)
    }))
}

/// Take away the worktree at `path`, which the owner chose: what the report says of it, and whether
/// it is gone. Its branch stays. `losing` is the approval of what would be lost with it, once that was
/// seen, and `why` the reason of a Coordinator whose shift is not archived.
///
/// # Errors
/// No shift of the project has it, or it could not be looked at.
pub fn remove(
    project: &Path,
    path: &Path,
    losing: Option<&str>,
    why: Option<&str>,
) -> Result<(bool, String), String> {
    for shift in coordinators(project)? {
        if shift.archive.is_none() {
            if let Some(said) =
                take_builders(project, &site_of(project, &shift)?, path, losing, why)?
            {
                return Ok(said);
            }
        }
        let record = settled_records(&shift)
            .into_iter()
            .find(|(r, _)| field(r, "path").is_some_and(|p| Path::new(&p) == path));
        if let Some((record, of)) = record {
            return Ok(take_settled(
                project,
                (&record, of),
                path,
                shift.archive.is_some(),
                losing,
            ));
        }
    }
    Err(format!(
        "no shift of this project has the worktree {}",
        path.display()
    ))
}

/// What only one of a shift's own worktrees holds, asked before the shift is archived.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub path: PathBuf,
    pub branch: String,
    /// The commits on no branch and the files that would be lost, or why it cannot go whatever its
    /// owner chooses.
    pub holds: Result<(Vec<Stray>, Loss), Keep>,
}

/// Whether the worktrees of `shift` go by themselves when it is archived, and what only its own ones
/// hold. Changes nothing.
///
/// # Errors
/// The project's records or the owner's setting cannot be read.
pub fn before_archive(project: &Path, shift: &Shift) -> Result<(bool, Vec<Check>), String> {
    let goes = cleanup::enabled(&site_of(project, shift)?)?;
    let runtime = shift.dir.join(nightshift_domain::layout::RUNTIME_FOLDER);
    let checks = checkouts::records_in(&runtime)
        .into_iter()
        .filter_map(|record| {
            let path = is_there(&record)?;
            Some(Check {
                branch: field(&record, "branch").unwrap_or_default(),
                holds: worktree_release::at_risk(project, &record),
                path,
            })
        })
        .collect();
    Ok((goes, checks))
}

/// Whether `shift` is the one whose folder, live or filed, has the name `folder`.
#[must_use]
pub fn is_named(shift: &Shift, folder: &str) -> bool {
    shift.role == Role::Shift
        && shift
            .archive
            .as_deref()
            .map_or(shift.live_name == folder, |filed| filed == folder)
}

/// How long nothing was built in a worktree whose shift is over before its build output goes by
/// itself: whoever reviews the shift still builds and runs it there.
const BUILT_LATELY: Duration = Duration::from_hours(24);

/// Whether `shift` is over, so that nobody goes on in its worktrees.
fn is_over(shift: &Shift) -> bool {
    shift.archive.is_some() || shift.standing() == ShiftState::Ended
}

/// The worktrees whose build output may go by itself: every shift that worked in one is over, and the
/// owner lets worktrees go by themselves. One no shift is known for may be anybody's, so it stays.
fn done_with(project: &Path, site: &Site) -> Result<BTreeMap<PathBuf, Place>, String> {
    let shifts = coordinators(project)?;
    let mut over = BTreeSet::new();
    for shift in shifts.iter().filter(|shift| is_over(shift)) {
        if cleanup::enabled(&site_of(project, shift)?)? {
            over.insert(shift.archive.as_ref().unwrap_or(&shift.live_name));
        }
    }
    let mut out: BTreeMap<PathBuf, Place> = BTreeMap::new();
    let mut stay = BTreeSet::new();
    let places = project_worktrees::of_shifts(site)
        .map_err(|e| format!("the worktrees of {} cannot be read: {e}", project.display()))?;
    for place in places.into_iter().filter(|p| p.path.holds_folder()) {
        if over.contains(&place.shift) {
            out.insert(place.path.clone(), place);
        } else {
            stay.insert(place.path);
        }
    }
    out.retain(|path, _| !stay.contains(path));
    Ok(out)
}

/// Clear the build output of every worktree of `project` whose shifts are over and where nothing was
/// built for a day: what each clear did, by the worktree. One that cannot be cleared is told and left.
///
/// # Errors
/// The project's shifts, its worktrees or the owner's setting cannot be read.
pub fn clear_old_builds(project: &Path) -> Result<Vec<(PathBuf, Cleared)>, String> {
    let site = Site::open(project, None)
        .map_err(|e| format!("the records of {} cannot be read: {e}", project.display()))?;
    let mut out = Vec::new();
    for (path, place) in done_with(project, &site)? {
        let cleared = match worktree_release::has_old_build(&place.record, BUILT_LATELY) {
            Ok(false) => continue,
            Ok(true) => clear_build(project, &place.shown),
            Err(why) => Err(why),
        };
        match cleared {
            Ok(Ok(done)) => out.push((path, done)),
            Ok(Err(why)) => eprintln!("ns: the build output in {} stays: {why}", path.display()),
            Err(why) => eprintln!("ns: the build output in {} stays: {why}", path.display()),
        }
    }
    Ok(out)
}

/// Clear the build output of the worktree at `path`, which the owner chose: what a build or an
/// install makes again. The worktree stays, with every report, result and piece of evidence in it.
/// While its shift is at work nothing is removed.
///
/// # Errors
/// Why nothing was removed, or no shift of the project has the worktree.
pub fn clear_build(project: &Path, path: &Path) -> Result<Result<Cleared, Keep>, String> {
    let site = Site::open(project, None)
        .map_err(|e| format!("the records of {} cannot be read: {e}", project.display()))?;
    let tree = project_worktrees::all(&site)
        .map_err(|e| format!("the worktrees of {} cannot be read: {e}", project.display()))?
        .into_iter()
        .find(|tree| tree.shown == path)
        .ok_or_else(|| {
            format!(
                "no shift of this project has the worktree {}",
                path.display()
            )
        })?;
    // One of no known shift may be of any that is at work.
    let at_work = coordinators(project)?.into_iter().find(|shift| {
        (tree.shift.is_empty() || is_named(shift, &tree.shift))
            && shift.archive.is_none()
            && shift.state == ShiftState::Armed
    });
    if let Some(shift) = at_work {
        let who = format!("the shift \"{}\", which is at work", shift.title);
        return Ok(Err(Keep::InUse(vec![who])));
    }
    let done = worktree_release::clear_build(project, &tree.record);
    if done.is_ok() {
        project_disk::build_cleared(&site, &tree)?;
    }
    Ok(done)
}
