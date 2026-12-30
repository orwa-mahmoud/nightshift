//! Deleting everything Nightshift keeps for a project: its records folder, what Git still lists of
//! the worktrees that were in it, the links that lead to it and what the person's project list says
//! of it. `ns purge-workspace` and the app both delete through this module.
//!
//! [`Found`] is where the records are, and changes nothing. [`Found::confirmed`] alone makes a
//! [`Purge`] of it, once the folder is the one the person named, holds this project's records and
//! nothing else that is known, and no other project needs it: every check comes before the first
//! change on disk.
//!
//! What a folder is known by goes last: the link file of a worktree, the marker of the records. So
//! whatever stopped a delete, the folders it left are still a worktree and records, and the next one
//! finishes it.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{fmt, io};

use nightshift_domain::layout::{STATE_FOLDER, STATE_VERSION_FILE};
use nightshift_domain::path_text::is_absolute;

use crate::checkout::git::{self, GIT_FOLDER};
use crate::checkout::project_worktrees;
use crate::checkout::revision;
use crate::checkout::work_target::Worktree;
use crate::checkout::worktree_aside;
use crate::checkout::worktree_contents;
use crate::checkout::worktree_release::{listed, same};
use crate::planning::room;
use crate::project::paths::{home, resolved_as_far, user_folder};
use crate::project::projects::{self, Listed};
use crate::project::site::Site;
use crate::project::state_dir::is_plain_folder;
use crate::project::workspace::{
    folders, has_link, holds_records, link_target, nothing_at, owner_of, records_folder,
    records_name, workspace_regardless, Folders, WorkspaceError, LINK_FILE,
};
use crate::record::records::field;
use crate::record::records_move::{checkouts, Checkout};
use crate::record::sharing::{self, Repo};
use crate::system::clock;
use crate::system::fs::resolved;
use crate::system::write;

/// How often a folder that is written to meanwhile is emptied, and the time between.
const CLEARINGS: u32 = 40;
const BETWEEN_CLEARINGS: Duration = Duration::from_millis(50);

/// Why the records of a project are not deleted. Nothing was changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// They are in this folder, and another one was named.
    Another(PathBuf),
    /// The folder they are in is not there: its disk may not be connected, so nothing says they are
    /// gone.
    OutOfReach(PathBuf),
    /// The folder is a link, or holds more than the records of this project.
    Unsafe(PathBuf),
    /// What is in the folder chosen for the records is something else.
    NotRecords(PathBuf),
    /// Other projects need the folder too.
    Needed { records: PathBuf, by: Vec<PathBuf> },
    /// Whether another project needs the folder is not known, and why.
    Unknown { records: PathBuf, why: String },
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Another(records) => write!(f, "the records are in {}", records.display()),
            Self::OutOfReach(records) => write!(
                f,
                "refusing to delete {}: the folder it is in is not there, or its disk is not connected",
                records.display()
            ),
            Self::Unsafe(records) => write!(f, "refusing to delete {}", records.display()),
            Self::NotRecords(records) => write!(
                f,
                "refusing to delete {}: it holds no Nightshift records",
                records.display()
            ),
            Self::Needed { records, by } => {
                let by: Vec<String> = by.iter().map(|p| p.display().to_string()).collect();
                write!(
                    f,
                    "refusing to delete {}: another project needs it, {}",
                    records.display(),
                    by.join(", ")
                )
            }
            Self::Unknown { records, why } => write!(
                f,
                "refusing to delete {}: whether another project needs it is not known, {why}",
                records.display()
            ),
        }
    }
}

/// What a purge leaves on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kept {
    /// A link to the records that Git tracks.
    Link(PathBuf),
    /// Another folder that holds records of the project.
    Earlier(PathBuf),
    /// A worktree of one of its shifts that is not in the records folder.
    Worktree(PathBuf),
    /// The person's own room for the project.
    Room(PathBuf),
}

impl Kept {
    #[must_use]
    pub fn path(&self) -> &Path {
        match self {
            Self::Link(path) | Self::Earlier(path) | Self::Worktree(path) | Self::Room(path) => {
                path
            }
        }
    }
}

/// As the command says it, a line each.
impl fmt::Display for Kept {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "kept {}", self.path().display())?;
        f.write_str(match self {
            Self::Link(_) => ": Git tracks it, so it is the repository's to remove",
            Self::Earlier(_) => ", an earlier storage location of this project",
            Self::Worktree(_) => ", a worktree outside the storage location",
            Self::Room(_) => ", your own room for this project",
        })
    }
}

/// Something that could not be deleted, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Left {
    pub path: PathBuf,
    pub why: String,
    /// A folder that was emptied and then written to: emptying it again can still delete it.
    written_to: bool,
}

impl Left {
    fn new(path: &Path, why: impl fmt::Display) -> Self {
        Self {
            path: path.to_path_buf(),
            why: why.to_string(),
            written_to: false,
        }
    }

    /// The folder `path` was emptied and could not be removed after that.
    fn emptied(path: &Path, why: &io::Error) -> Self {
        Self {
            written_to: why.kind() == io::ErrorKind::DirectoryNotEmpty,
            ..Self::new(path, why)
        }
    }
}

/// What a purge did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Purged {
    pub kept: Vec<Kept>,
    /// What stopped it. While this names something the records folder is still there, and the links
    /// to it and the person's project list are as they were.
    pub left: Vec<Left>,
    /// The links that could not be removed.
    pub links: Vec<Left>,
    /// Why the person's project list still names the folder.
    pub listed: Option<String>,
}

/// A worktree or another repository in the records folder with work that is nowhere else, or that
/// could not be looked into.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unsaved {
    /// Its branch; `None` when it is on none.
    pub branch: Option<String>,
    pub path: PathBuf,
}

/// Where a project keeps its records, as a purge of them finds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// The folder the purge is asked for in, then the project's other folders.
    folders: Vec<PathBuf>,
    /// The workspace the records belong to.
    workspace: PathBuf,
    /// The records folder, there or not, as the disk names it.
    records: PathBuf,
    /// The folder as a message names it.
    name: String,
}

impl Found {
    /// The records of the project in the folder `project`, which can be gone already. `others` are
    /// the project's other folders, such as a repository whose link names it: the links in them go
    /// with the records.
    ///
    /// # Errors
    /// The project cannot be opened, or its link names no path or waits for the person to accept it.
    pub fn of(project: &Path, others: &[PathBuf]) -> Result<Self, WorkspaceError> {
        let host = resolved(project).map_err(|_| WorkspaceError::Project(project.to_path_buf()))?;
        let Folders { workspace, records } = folders_of(&host)?;
        Ok(Self {
            folders: std::iter::once(host)
                .chain(others.iter().map(|folder| resolved_as_far(folder)))
                .collect(),
            records: written(&records.display().to_string()),
            name: records_name(&workspace),
            workspace,
        })
    }

    #[must_use]
    pub fn workspace(&self) -> &Path {
        &self.workspace
    }

    #[must_use]
    pub fn records(&self) -> &Path {
        &self.records
    }

    /// The records folder as a message names it.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Whether the records folder is there, and no link.
    #[must_use]
    pub fn is_there(&self) -> bool {
        is_plain_folder(&self.records)
    }

    /// Whether the records folder is gone from a place that is still there. One on a disk that is
    /// not connected is not known to be gone.
    #[must_use]
    pub fn is_gone(&self) -> bool {
        !self.records.is_named() && self.has_its_place()
    }

    /// Whether the folder the records folder is in is there.
    fn has_its_place(&self) -> bool {
        self.records.parent().is_some_and(Path::holds_folder)
    }

    /// The purge of these records, when `named` is exactly their folder and they are safe to delete.
    ///
    /// # Errors
    /// Why they are not deleted.
    pub fn confirmed(self, named: &str) -> Result<Purge, Refused> {
        if written(named) != self.records {
            return Err(Refused::Another(self.records));
        }
        if !self.has_its_place() {
            return Err(Refused::OutOfReach(self.records));
        }
        if !self.is_itself() || !self.is_for_records_alone() {
            return Err(Refused::Unsafe(self.records));
        }
        let is_chosen = self.records != self.workspace.join(STATE_FOLDER);
        if is_chosen && !nothing_at(&self.records) && !holds_records(&self.records) {
            return Err(Refused::NotRecords(self.records));
        }
        let records = self.records.clone();
        match self.needed_by() {
            Ok(by) if by.is_empty() => Ok(Purge(self)),
            Ok(by) => Err(Refused::Needed { records, by }),
            Err(why) => Err(Refused::Unknown { records, why }),
        }
    }

    /// Whether the path of the records folder names a folder and leads through no link, or nothing
    /// is there.
    fn is_itself(&self) -> bool {
        !self.records.is_named()
            || self.is_there() && resolved(&self.records).is_ok_and(|real| real == self.records)
    }

    /// Whether nothing the person keeps outside the records is in their folder: the project and its
    /// repository, their home folder, their own Nightshift folder.
    fn is_for_records_alone(&self) -> bool {
        let outside = |path: &Path| !resolved_as_far(path).starts_with(&self.records);
        let persons = home().into_iter().chain(user_folder());
        let repositories = self.folders.iter().filter_map(|f| git::common_dir(f));
        !broad(&self.workspace)
            && !broad(&self.records)
            && outside(&self.workspace)
            && persons.chain(repositories).all(|path| outside(&path))
            && self
                .folders
                .iter()
                .all(|folder| outside(folder) || self.goes_with(folder))
    }

    /// Whether `folder`, which is in the records, is a linked worktree of a repository outside them:
    /// a shift's own, which goes with it.
    fn goes_with(&self, folder: &Path) -> bool {
        git::in_main_checkout(folder).is_some_and(|main| !main.starts_with(&self.records))
    }

    /// The other projects that need the records folder: each that keeps its records in it, and each
    /// that is in it itself.
    ///
    /// # Errors
    /// The person's project list cannot be read.
    fn needed_by(&self) -> Result<Vec<PathBuf>, String> {
        let list = on_the_list()?;
        let every = list
            .projects()
            .map(|project| PathBuf::from(&project.path))
            .chain(projects::records_by_project().into_iter().map(|(p, _)| p))
            .chain(owner_of(&self.records));
        let mut all = Vec::new();
        for project in every {
            let own = resolved_as_far(&project);
            if !all.contains(&own) && self.is_needed_by(&own) {
                all.push(own);
            }
        }
        Ok(all)
    }

    /// Whether the project in the resolved folder `own` is another one, and needs the records folder.
    fn is_needed_by(&self, own: &Path) -> bool {
        if own == self.workspace
            || workspace_regardless(own).is_ok_and(|workspace| workspace == self.workspace)
        {
            return false;
        }
        if own.starts_with(&self.records) {
            return own.holds_folder() && !self.goes_with(own);
        }
        let its = records_folder(own);
        resolved_as_far(&its).starts_with(&self.records) && !nothing_at(&its)
    }

    /// The links that lead to the records: one in each of the project's folders, and that of a
    /// workspace that keeps its records in a folder of another name.
    fn links(&self) -> Vec<PathBuf> {
        let own = (self.name != STATE_FOLDER).then_some(&self.workspace);
        let mut all = Vec::new();
        for folder in self.folders.iter().chain(own) {
            let link = folder.join(LINK_FILE);
            if has_link(folder) && !is_plain_folder(&link) && !all.contains(&link) {
                all.push(link);
            }
        }
        all
    }

    /// What stays on disk when the records are deleted, each named once.
    #[must_use]
    pub fn kept(&self) -> Vec<Kept> {
        let links = self.links().into_iter().filter(|link| git::tracks(link));
        let earlier = projects::records_before(&self.workspace)
            .into_iter()
            .chain([self.workspace.join(STATE_FOLDER)])
            .chain(link_target(&self.workspace))
            .filter(|folder| *folder != self.records && holds_records(folder));
        let worktrees = self
            .worktree_records()
            .into_iter()
            .filter_map(|record| worktree_aside::named_by(&record))
            .filter(|at| {
                git::holds_repository(at) && !resolved_as_far(at).starts_with(&self.records)
            });
        // One that cannot be read may hold something.
        let room = room::folder(&self.workspace)
            .filter(|room| room::records(room).map_or(true, |all| !all.is_empty()));
        let mut all = Vec::new();
        for one in links
            .map(Kept::Link)
            .chain(earlier.map(Kept::Earlier))
            .chain(worktrees.map(Kept::Worktree))
            .chain(room.map(Kept::Room))
        {
            if !all.contains(&one) {
                all.push(one);
            }
        }
        all
    }

    /// Whether Git tracks a file in the records folder.
    ///
    /// # Errors
    /// Git cannot list them.
    pub fn is_shared(&self) -> Result<bool, String> {
        sharing::tracked(&Repo::enclosing(&self.workspace, self.records.clone()))
            .map(|files| !files.is_empty())
    }

    /// Every worktree in the records folder whose work would be lost with it: changes that are not
    /// committed, or commits no branch holds. A repository of its own goes with its branches, so it
    /// counts until a remote has every commit of it. What could not be looked into counts.
    #[must_use]
    pub fn unsaved(&self) -> Vec<Unsaved> {
        let looked = checkouts(&self.records, &self.records)
            .and_then(|found| Ok((self.repositories_besides(&found)?, found)));
        let (own, found) = match looked {
            Ok(looked) => looked,
            Err(why) => {
                self.log("the worktrees were not looked into", &why);
                return vec![Unsaved {
                    branch: None,
                    path: self.records.clone(),
                }];
            }
        };
        let own = own.into_iter().filter(|at| {
            !is_pushed(at).unwrap_or_else(|why| {
                self.log("a repository was not looked into", &why);
                false
            })
        });
        let mut all: Vec<Unsaved> = own
            .map(|path| Unsaved {
                branch: git::branch(&path),
                path,
            })
            .collect();
        if !found.is_empty() {
            all.extend(self.unsaved_worktrees(found));
        }
        all
    }

    /// Every folder in the records that holds a repository and is none of `worktrees`: one of its
    /// own, or a worktree its repository no longer knows.
    fn repositories_besides(&self, worktrees: &[Checkout]) -> Result<Vec<PathBuf>, String> {
        let folders = sharing::tree(&self.records)?.dirs;
        Ok(folders
            .iter()
            .map(|rel| self.records.join(rel))
            .filter(|at| git::holds_repository(at))
            .filter(|at| !worktrees.iter().any(|worktree| worktree.at == *at))
            .collect())
    }

    /// Those of the worktrees `found` whose work is nowhere else.
    fn unsaved_worktrees(&self, found: Vec<Checkout>) -> Vec<Unsaved> {
        let named: Vec<(PathBuf, PathBuf)> = self
            .worktree_records()
            .into_iter()
            .filter_map(|record| Some((worktree_aside::named_by(&record)?, record)))
            .collect();
        found
            .into_iter()
            .filter_map(|Checkout { at, .. }| {
                let record = named.iter().find(|(path, _)| same(path, &at));
                let branch = git::branch(&at);
                let saved = is_saved(&at, record.map(|(_, record)| record), branch.is_some())
                    .unwrap_or_else(|why| {
                        self.log("a worktree was not looked into", &why);
                        false
                    });
                (!saved).then_some(Unsaved { branch, path: at })
            })
            .collect()
    }

    /// Every record of a worktree, of a live or a filed shift; what cannot be read has none.
    fn worktree_records(&self) -> Vec<PathBuf> {
        if !self.is_there() {
            return Vec::new();
        }
        Site::open(&self.workspace, None)
            .map_err(|e| e.to_string())
            .and_then(|site| project_worktrees::records(&site).map_err(|e| e.to_string()))
            .unwrap_or_else(|why| {
                self.log("the records of its worktrees were not read", &why);
                Vec::new()
            })
    }

    fn log(&self, what: &str, why: &str) {
        eprintln!("ns: {}: {what}: {why}", self.records.display());
    }

    /// The Git folder of every repository that may list a worktree in the records: those the
    /// project's folders are in, those its shifts worked on, and those of `worktrees`. One in the
    /// records goes with them.
    fn repositories(&self, worktrees: &[Checkout]) -> BTreeSet<PathBuf> {
        let worked_on: BTreeSet<PathBuf> = self
            .worktree_records()
            .iter()
            .filter_map(|record| field(record, "checkout"))
            .map(PathBuf::from)
            .chain(self.folders.iter().cloned())
            .chain([self.workspace.clone()])
            .collect();
        worked_on
            .iter()
            .filter_map(|folder| git::common_dir(folder))
            .chain(worktrees.iter().map(|worktree| worktree.common.clone()))
            .filter_map(|common| resolved(common).ok())
            .filter(|common| !common.starts_with(&self.records))
            .collect()
    }

    /// Takes each worktree that went with the records off the list of the repository whose Git
    /// folder is `common`: the ones that were in the folder, and those `known` names, where the
    /// repository last had them. A worktree that is still there stays on it, and so does every
    /// branch.
    fn forget_worktrees(&self, common: &Path, known: &[PathBuf], left: &mut Vec<Left>) {
        let all = match listed(common) {
            Ok(all) => all,
            Err(why) => return self.log("the list of its worktrees was not read", &why),
        };
        for entry in all {
            let at = Path::new(&entry.path);
            let was_there = resolved_as_far(at).starts_with(&self.records)
                || known.iter().any(|known| same(known, at));
            let is_gone = fs::symlink_metadata(at).is_err_and(|e| is_absent(&e));
            if !was_there || !is_gone {
                continue;
            }
            // Twice, so one that was locked goes too.
            let args = ["worktree", "remove", "--force", "--force", &entry.path];
            if let Err(why) = git::exchange(common, &args, b"", |code| code == 0) {
                left.push(Left::new(at, why));
            }
        }
    }

    /// Deletes the records folder, its worktrees first. While one of them is left the records stay
    /// whole, since they name it. A folder that cannot be looked through is left as it is.
    fn delete_records(&self) -> Vec<Left> {
        let worktrees = match checkouts(&self.records, &self.records) {
            Ok(found) => found,
            Err(why) => return vec![Left::new(&self.records, why)],
        };
        let mut left = Vec::new();
        let repositories = self.repositories(&worktrees);
        let known: Vec<PathBuf> = worktrees.iter().filter_map(Checkout::known_at).collect();
        for worktree in &worktrees {
            clear(&worktree.at, GIT_FOLDER, &mut left);
        }
        for common in &repositories {
            self.forget_worktrees(common, &known, &mut left);
        }
        if left.is_empty() {
            clear(&self.records, STATE_VERSION_FILE, &mut left);
        }
        left
    }
}

/// The delete of the records of one project, which the person confirmed and nothing stands in the
/// way of.
#[derive(Debug)]
pub struct Purge(Found);

impl Purge {
    #[must_use]
    pub fn found(&self) -> &Found {
        &self.0
    }

    /// Deletes the records, then the links to them that Git does not track, and takes what the
    /// person's project list says of them out of it. When something is left, doing it again finishes
    /// it.
    ///
    /// # Errors
    /// A link was put in the folder's place since it was confirmed; nothing is deleted.
    pub fn delete(self) -> Result<Purged, Refused> {
        let found = self.0;
        if !found.is_itself() {
            return Err(Refused::Unsafe(found.records));
        }
        let mut done = Purged {
            kept: found.kept(),
            left: found.delete_records(),
            ..Purged::default()
        };
        if !done.left.is_empty() {
            return Ok(done);
        }
        for link in found.links().iter().filter(|link| !git::tracks(link)) {
            if let Err(e) = fs::remove_file(link) {
                done.links.push(Left::new(link, e));
            }
        }
        done.listed = projects::forget_records(&found.workspace).err();
        Ok(done)
    }
}

/// The two folders of `host`, whose records can be gone already.
fn folders_of(host: &Path) -> Result<Folders, WorkspaceError> {
    match folders(host) {
        Err(WorkspaceError::Gone { records, .. }) => Ok(Folders {
            workspace: workspace_regardless(host)?,
            records,
        }),
        // A link to a workspace that was purged already is left over, and goes too.
        Err(e @ WorkspaceError::Link(_)) => {
            let workspace = link_target(host).ok_or(e)?;
            let records = records_folder(&workspace);
            Ok(Folders { workspace, records })
        }
        found => found,
    }
}

/// The projects of the person's list; none when they have no list.
fn on_the_list() -> Result<Listed, String> {
    let Some(file) = projects::list_file() else {
        return Ok(Listed::default());
    };
    match fs::read(&file) {
        Err(e) if !is_absent(&e) => Err(format!("{} cannot be read: {e}", file.display())),
        _ => Listed::read(),
    }
}

/// Whether what is in the checkout at `at` is somewhere else as well: every change is committed, and
/// a branch or a tag holds the commit. `record` names it when a shift works or worked in it.
fn is_saved(at: &Path, record: Option<&PathBuf>, on_a_branch: bool) -> Result<bool, String> {
    let worktree = record
        .map(|record| Worktree::read(record))
        .transpose()?
        .flatten();
    let dirty = worktree
        .as_ref()
        .map_or_else(|| revision::dirty(at), worktree_contents::dirty)?;
    Ok(!dirty && (on_a_branch || is_held(at)?))
}

/// Whether a branch, of the repository or of a remote, or a tag holds the commit checked out in
/// `dir`.
fn is_held(dir: &Path) -> Result<bool, String> {
    let args = [
        "for-each-ref",
        "--count=1",
        "--contains=HEAD",
        "refs/heads",
        "refs/remotes",
        "refs/tags",
    ];
    git::exchange(dir, &args, b"", |code| code == 0).map(|(_, found)| !found.is_empty())
}

/// Whether what is in the repository of its own at `at` is on a remote as well: every change is
/// committed, and a remote's branch holds every commit, a stashed one too.
fn is_pushed(at: &Path) -> Result<bool, String> {
    if revision::dirty(at)? {
        return Ok(false);
    }
    let args = ["rev-list", "--max-count=1", "--all", "--not", "--remotes"];
    git::exchange(at, &args, b"", |code| code == 0).map(|(_, found)| found.is_empty())
}

fn is_absent(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::NotFound
}

/// As [`clear_once`], again while all that stopped it is another program, such as the app, that wrote
/// into a folder as it was deleted.
fn clear(folder: &Path, last: &str, left: &mut Vec<Left>) {
    let mut found = Vec::new();
    for _ in 0..CLEARINGS {
        found.clear();
        clear_once(folder, last, &mut found);
        if !found.iter().any(|one| one.written_to) {
            break;
        }
        clock::sleep(BETWEEN_CLEARINGS);
    }
    left.append(&mut found);
}

/// Deletes `folder` with everything in it, its entry `last` after all the rest. While something
/// could not go, that entry stays, and the folder is still known by it.
fn clear_once(folder: &Path, last: &str, left: &mut Vec<Left>) {
    let before = left.len();
    let all = match fs::paths_in(folder) {
        Ok(all) => all,
        Err(e) if is_absent(&e) => return,
        Err(e) => return left.push(Left::new(folder, e)),
    };
    for path in all.iter().filter(|path| !path.ends_with(last)) {
        drop_all(path, left);
    }
    if left.len() > before {
        return;
    }
    let mark = folder.join(last);
    let said = fs::read(&mark).ok();
    let gone = write::drop_path(&mark).and_then(|()| fs::remove_dir(folder));
    let Some(why) = gone.err().filter(|e| !is_absent(e)) else {
        return;
    };
    left.push(Left::emptied(folder, &why));
    let taken = said.filter(|_| !mark.is_named());
    if let Some(Err(e)) = taken.map(|said| fs::write(&mark, said)) {
        left.push(Left::new(&mark, e));
    }
}

/// Deletes what is at `path`, going on past what cannot be deleted, which `left` then names: a folder
/// once when nothing in it could be. Whether anything was deleted.
fn drop_all(path: &Path, left: &mut Vec<Left>) -> bool {
    let Err(why) = write::drop_path(path) else {
        return true;
    };
    let before = left.len();
    let all = match fs::paths_in(path) {
        Ok(all) if is_plain_folder(path) => all,
        _ => {
            left.push(Left::new(path, why));
            return false;
        }
    };
    let mut some = false;
    for one in &all {
        some |= drop_all(one, left);
    }
    if left.len() == before {
        return match fs::remove_dir(path) {
            Err(e) if !is_absent(&e) => {
                left.push(Left::emptied(path, &e));
                some
            }
            _ => true,
        };
    }
    if !some && left.len() > before + 1 {
        left.truncate(before);
        left.push(Left::new(path, why));
    }
    some
}

/// A canonical absolute path; the folder need not exist.
fn canon(path: &str) -> Option<PathBuf> {
    let raw = path.strip_suffix('/').unwrap_or(path);
    if !is_absolute(raw) {
        return None;
    }
    if raw.is_empty() {
        return Some(PathBuf::from("/"));
    }
    let p = Path::new(raw);
    if is_plain_folder(p) {
        return resolved(p).ok();
    }
    let parent = resolved(p.parent().unwrap_or(Path::new("/"))).ok()?;
    Some(parent.join(p.file_name()?))
}

/// `path` as the disk names it; one on a disk that is not connected as it is written.
fn written(path: &str) -> PathBuf {
    canon(path).unwrap_or_else(|| PathBuf::from(path))
}

/// Whether `ws` is a folder of the system, or the person's home folder.
fn broad(ws: &Path) -> bool {
    let w = ws.display().to_string();
    let w = w.trim_end_matches('/');
    if w.is_empty() {
        return true;
    }
    let home = home().and_then(|h| resolved(h).ok());
    [
        "/Users", "/home", "/etc", "/usr", "/bin", "/sbin", "/var", "/opt", "/private", "/System",
        "/tmp",
    ]
    .contains(&w)
        || home.is_some_and(|h| h == Path::new(w))
        || windows_broad(ws)
}

/// A drive's root, or a folder Windows itself owns: its system, program, shared-data, temporary
/// and users folders.
fn windows_broad(ws: &Path) -> bool {
    if !cfg!(windows) {
        return false;
    }
    if ws.parent().is_none() {
        return true;
    }
    let own = [
        "SystemRoot",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramData",
        "TEMP",
        "PUBLIC",
    ]
    .into_iter()
    .filter_map(crate::system::env::var_os)
    .map(PathBuf::from)
    .chain(home().and_then(|h| h.parent().map(Path::to_path_buf)));
    let same = |p: &Path| resolved(p).is_ok_and(|c| c == ws) || p == ws;
    own.into_iter().any(|p| same(&p))
}
