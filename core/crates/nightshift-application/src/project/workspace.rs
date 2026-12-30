//! The two folders of a project: its workspace, the folder it is worked from, and the folder that
//! holds its Nightshift records. Every reader and writer asks this module which they are.
//!
//! The records folder is the first of these that is set: the one the person's own project list
//! names, the one the project's link names, the default one. One that is set and leads nowhere is an
//! error with its reason. It never falls through to the next, and nothing makes a folder for it.
//!
//! A link holds one line, written with `/` on every system: an absolute path, or one from the folder
//! the link is in. It names either another workspace, whose records the project then uses, or the
//! records folder itself, under any name and in any place. A link Git tracks belongs to the
//! repository: in a linked worktree it counts from the main checkout, and one that leads outside the
//! project is used once the person accepted it.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use nightshift_domain::layout::{STATE_FOLDER, STATE_VERSION_FILE};
use nightshift_domain::path_text;

use crate::checkout::git;
use crate::planning::room;
use crate::project::paths::{resolved_as_far, shown, tidy};
use crate::project::projects;
use crate::project::state_dir::is_plain_file;
use crate::record::said::{said, Said};
use crate::system::fs::{resolved, resolved_or_same};

/// The file a project uses to point at a workspace or a records folder elsewhere.
pub use nightshift_domain::layout::LINK_FILE;

/// What chose a project's records folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChosenBy {
    /// The person's own project list.
    List,
    /// The project's link.
    Link,
    /// Nothing: it is the default one.
    Default,
}

impl ChosenBy {
    /// The word a machine reads it by.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Link => "link",
            Self::Default => "default",
        }
    }
}

/// The records folder of a workspace, and what chose it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// The folder; the default one may not be there yet.
    pub records: PathBuf,
    pub by: ChosenBy,
    /// The folder the project's link names, when the person's list names a different one.
    pub other: Option<PathBuf>,
}

/// Which records folder is in use and what chose it, as a person reads it; `None` for the default
/// one, which nothing chose.
#[must_use]
pub fn in_use(choice: &Choice) -> Option<Said> {
    let records = shown(&choice.records);
    match (choice.by, &choice.other) {
        (ChosenBy::Default, _) => None,
        (ChosenBy::Link, _) => Some(said!(
            "recordsLinked",
            "storage location {records}, named by the project's link",
            records = records
        )),
        (ChosenBy::List, None) => Some(said!(
            "recordsListed",
            "storage location {records}, named by your project list",
            records = records
        )),
        (ChosenBy::List, Some(other)) => Some(said!(
            "recordsListedOverLink",
            "storage location {records}, named by your project list; the project's link names {other}, which is not used",
            records = records,
            other = shown(other)
        )),
    }
}

/// Why a project's folders could not be told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceError {
    /// The project folder itself cannot be opened.
    Project(PathBuf),
    /// The link at this path is not one line that names a workspace or a records folder.
    Link(PathBuf),
    /// The chosen records folder is not there.
    Gone {
        by: ChosenBy,
        records: PathBuf,
        /// Where the records still are, when a change of the folder was cut short.
        left: Option<PathBuf>,
    },
    /// The link came through Git, leads outside the project to `records`, and waits for the person
    /// to accept it.
    Unaccepted { link: PathBuf, records: PathBuf },
}

impl std::fmt::Display for WorkspaceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let explained = explained(self);
        write!(f, "{} {}", explained.wrong.text, explained.fix.text)
    }
}

impl std::error::Error for WorkspaceError {}

/// What is wrong with a project's folders and how to put it right, in words a page can put in the
/// reader's language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Explained {
    pub wrong: Said,
    pub fix: Said,
    /// The one command that puts it right; empty when none does.
    pub command: String,
}

/// `path` as a command line takes it.
fn quoted(path: &Path) -> String {
    format!("\"{}\"", shown(path))
}

/// What is wrong with a project's folders, and the command that puts it right.
#[must_use]
pub fn explained(error: &WorkspaceError) -> Explained {
    match error {
        WorkspaceError::Project(folder) => Explained {
            wrong: said!(
                "projectGone",
                "Cannot open the project folder {folder}.",
                folder = shown(folder)
            ),
            fix: said!("projectGone", "Name a project folder that is there."),
            command: String::new(),
        },
        WorkspaceError::Link(link) => {
            let command = "ns records-folder use <folder>".to_owned();
            Explained {
                wrong: said!(
                    "linkInvalid",
                    "The link {link} does not name one folder that holds Nightshift records, or a project that has them.",
                    link = shown(link)
                ),
                fix: said!(
                    "linkInvalid",
                    "Name the folder the records are in with {command}.",
                    command = command
                ),
                command,
            }
        }
        WorkspaceError::Gone { by, records, left } => gone(*by, records, left.as_deref()),
        WorkspaceError::Unaccepted { link, records } => {
            let command = "ns records-folder accept".to_owned();
            Explained {
                wrong: said!(
                    "linkWaits",
                    "The link {link} came with the project through Git and leads outside it, to {records}. Nothing in that folder is used until you accept the link.",
                    link = shown(link),
                    records = shown(records)
                ),
                fix: said!(
                    "linkWaits",
                    "Look at that folder, then accept the link with {command}.",
                    command = command
                ),
                command,
            }
        }
    }
}

/// What is wrong when the chosen records folder is not there. The command that begins again in an
/// empty folder is named only while no records are known to be left elsewhere.
fn gone(by: ChosenBy, records: &Path, left: Option<&Path>) -> Explained {
    if let Some(left) = left {
        let command = format!("ns records-folder use {}", quoted(left));
        return Explained {
            wrong: said!(
                "recordsLeft",
                "This project's storage location is {records}, and it is not there. Records of this project are in {left}.",
                records = shown(records),
                left = shown(left)
            ),
            fix: said!(
                "recordsLeft",
                "Bring that folder back, or, when a change of it was cut short, run the same change again to finish it. To use the records in the other folder, run {command}.",
                command = command
            ),
            command,
        };
    }
    let command = format!("ns records-folder fresh {} --apply", quoted(records));
    let wrong = match by {
        ChosenBy::Link => said!(
            "linkLeadsNowhere",
            "This project's link, {link}, leads to {records}, and that folder is not there.",
            link = LINK_FILE,
            records = shown(records)
        ),
        ChosenBy::List | ChosenBy::Default => said!(
            "recordsGone",
            "This project's storage location is {records}, and it is not there.",
            records = shown(records)
        ),
    };
    Explained {
        wrong,
        fix: said!(
            "recordsGone",
            "Bring that folder back, or set a new one up in its place with {command}.",
            command = command
        ),
        command,
    }
}

/// A project's two folders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folders {
    /// The folder the project is worked from.
    pub workspace: PathBuf,
    /// The folder that holds its records; the default one may not be there yet.
    pub records: PathBuf,
}

/// Whether `folder` holds the marker every records folder has.
#[must_use]
pub fn holds_records(folder: &Path) -> bool {
    is_plain_file(&folder.join(STATE_VERSION_FILE))
}

/// Whether nothing is kept at `folder`: it is not there, or it is empty.
#[must_use]
pub fn nothing_at(folder: &Path) -> bool {
    !folder.holds_folder() || fs::read_dir(folder).is_ok_and(|mut all| all.next().is_none())
}

/// A link that names one path.
struct Link {
    file: PathBuf,
    /// Its line, as written.
    text: String,
    /// The project it belongs to: the folder it is in, or that folder in the main checkout when it
    /// is in a linked worktree.
    project: PathBuf,
    /// Where it leads, resolved as far as it is there.
    target: PathBuf,
}

/// Where the link of `folder` leads, there or not; `None` when it has none, or one that names no
/// path.
#[must_use]
pub fn link_target(folder: &Path) -> Option<PathBuf> {
    link_in(folder).ok().flatten().map(|link| link.target)
}

/// Where the path `text`, as a link in `folder` holds it, leads.
fn led_to(folder: &Path, text: &str) -> PathBuf {
    tidy(&resolved_as_far(&folder.join(text)))
}

/// The link in `folder`; `None` when it has none.
fn link_in(folder: &Path) -> Result<Option<Link>, WorkspaceError> {
    let file = folder.join(LINK_FILE);
    if !has_link(folder) {
        return Ok(None);
    }
    let bad = || WorkspaceError::Link(file.clone());
    if !is_plain_file(&file) {
        return Err(bad());
    }
    let text = fs::read_to_string(&file).map_err(|_| bad())?;
    let lines: Vec<&str> = text.lines().collect();
    let [text] = lines.as_slice() else {
        return Err(bad());
    };
    let relative = !path_text::is_absolute(text);
    // A path of another system, such as a drive on a computer that has none, names nothing.
    if text.is_empty() || !relative && !Path::new(text).is_absolute() {
        return Err(bad());
    }
    let own = resolved_or_same(folder);
    let project = match git::in_main_checkout(&own) {
        Some(main) if !relative || counts_from(&main, &own, text) => main,
        _ => own,
    };
    Ok(Some(Link {
        target: led_to(&project, text),
        text: (*text).to_owned(),
        project,
        file,
    }))
}

/// Whether the relative path `text` of the link in `own`, a folder of a linked worktree, counts from
/// `main`, the same folder in the main checkout. The repository's own link does. Git is asked only
/// when the path leads nowhere from there and somewhere from the worktree.
fn counts_from(main: &Path, own: &Path, text: &str) -> bool {
    led_to(main, text).holds_folder()
        || !led_to(own, text).holds_folder()
        || git::tracks(&own.join(LINK_FILE))
}

impl Link {
    /// What the person accepts: this line, leading to this folder.
    fn revision(&self) -> String {
        nightshift_domain::digest::sha256_hex(
            format!("{}\n{}", self.text, self.target.display()).as_bytes(),
        )
    }

    /// Whether the link waits for the person: it leads outside its project, they have not accepted
    /// it, and Git tracks it. Git is asked last, so a hook seldom starts it.
    fn waits(&self) -> bool {
        !self.target.starts_with(&self.project) && !self.accepted() && git::tracks(&self.file)
    }

    /// Whether the person accepted it as it is. A record that cannot be read accepts nothing.
    fn accepted(&self) -> bool {
        room::folder(&self.project)
            .and_then(|room| room::accepted(&room).ok())
            .is_some_and(|all| all.get(LINK_FILE) == Some(&self.revision()))
    }

    /// Whether it is the repository's own: a relative one that counts from the main checkout, or one
    /// Git tracks.
    fn is_the_repositorys(&self) -> bool {
        !path_text::is_absolute(&self.text) || git::tracks(&self.file)
    }

    /// Whether it names the folder its project would use without it.
    fn names_the_default(&self) -> bool {
        self.target == self.project.join(STATE_FOLDER)
    }

    /// Why it cannot be followed.
    fn check(&self) -> Result<(), WorkspaceError> {
        if !holds_records(&self.target) && !is_workspace(&self.target) {
            return Err(if nothing_at(&self.target) {
                WorkspaceError::Gone {
                    by: ChosenBy::Link,
                    records: self.target.clone(),
                    left: left_behind(&self.project, &self.target),
                }
            } else {
                WorkspaceError::Link(self.file.clone())
            });
        }
        if self.waits() {
            return Err(WorkspaceError::Unaccepted {
                link: self.file.clone(),
                records: self.target.clone(),
            });
        }
        Ok(())
    }
}

/// Whether `folder` is a workspace: it holds the default records folder, or the person's list or its
/// own link names another.
fn is_workspace(folder: &Path) -> bool {
    folder.join(STATE_FOLDER).holds_folder()
        || projects::records_of(folder).is_some()
        || matches!(link_in(folder), Ok(Some(link)) if link.target != folder
            && (holds_records(&link.target) || nothing_at(&link.target)))
}

/// The folder other than `chosen` that still holds records of the project at `workspace`: one its
/// lines in the person's list say it used before, or the default one.
fn left_behind(workspace: &Path, chosen: &Path) -> Option<PathBuf> {
    projects::records_before(workspace)
        .into_iter()
        .chain([workspace.join(STATE_FOLDER)])
        .find(|folder| folder != chosen && holds_records(folder))
}

/// The records folder the link of `workspace` names; `None` when it has no link, or one that names
/// another workspace or the default folder.
fn linked_records(workspace: &Path) -> Result<Option<PathBuf>, WorkspaceError> {
    let Some(link) = link_in(workspace)? else {
        return Ok(None);
    };
    if link.names_the_default() || is_workspace(&link.target) {
        return Ok(None);
    }
    link.check()?;
    Ok(Some(link.target))
}

/// The records folder of the workspace `workspace`, and what chose it. The default one may not be
/// there yet; one that was chosen is.
///
/// # Errors
/// The folder that was chosen is not there, or the link names none or waits to be accepted.
pub fn choice(workspace: &Path) -> Result<Choice, WorkspaceError> {
    if let Some(listed) = projects::records_of(workspace) {
        let records = resolved_as_far(&listed);
        if nothing_at(&records) {
            return Err(WorkspaceError::Gone {
                by: ChosenBy::List,
                left: left_behind(workspace, &records),
                records,
            });
        }
        let other = link_target(workspace).filter(|named| *named != records);
        return Ok(Choice {
            records,
            by: ChosenBy::List,
            other,
        });
    }
    let (records, by) = match linked_records(workspace)? {
        Some(records) => (records, ChosenBy::Link),
        None => (workspace.join(STATE_FOLDER), ChosenBy::Default),
    };
    if by == ChosenBy::Default && !records.holds_folder() {
        if let Some(left) = left_behind(workspace, &records) {
            return Err(WorkspaceError::Gone {
                by,
                records,
                left: Some(left),
            });
        }
    }
    Ok(Choice {
        records,
        by,
        other: None,
    })
}

/// Whether `folder` has a link, whatever it holds.
#[must_use]
pub fn has_link(folder: &Path) -> bool {
    folder.join(LINK_FILE).is_named()
}

/// Whether something says where the records of `folder` are: a line of the person's list, or a link.
#[must_use]
pub fn is_chosen(folder: &Path) -> bool {
    has_link(folder) || projects::records_of(folder).is_some()
}

/// The workspace the resolved folder `own` belongs to: itself, or the one its link names.
fn workspace_of(own: PathBuf) -> Result<PathBuf, WorkspaceError> {
    if projects::records_of(&own).is_some() {
        return Ok(own);
    }
    let Some(link) = link_in(&own)? else {
        return Ok(own);
    };
    if link.names_the_default() {
        return Ok(link.project);
    }
    // A linked worktree with the repository's own link is a checkout of the project the main one is,
    // wherever the person keeps that project's records.
    let main = Some(&link.project).filter(|main| **main != own);
    if let Some(main) = main {
        let theirs = projects::records_of(main).is_some() && link.is_the_repositorys();
        if link.target == *main || theirs {
            return Ok(main.clone());
        }
    }
    link.check()?;
    if is_workspace(&link.target) {
        return Ok(link.target);
    }
    if let Some(main) = main {
        if choice(main).is_ok_and(|its| its.records == link.target) {
            return Ok(main.clone());
        }
    }
    Ok(own)
}

/// The two folders of `project`. Nothing is guessed.
///
/// # Errors
/// A project that cannot be opened, or a choice of its records folder that cannot be followed.
pub fn folders(project: &Path) -> Result<Folders, WorkspaceError> {
    let own = resolved(project).map_err(|_| WorkspaceError::Project(project.to_path_buf()))?;
    let workspace = workspace_of(own)?;
    let records = choice(&workspace)?.records;
    Ok(Folders { workspace, records })
}

/// The workspace of `project`: the first of its [`folders`].
///
/// # Errors
/// As [`folders`].
pub fn workspace_root(project: &Path) -> Result<PathBuf, WorkspaceError> {
    folders(project).map(|f| f.workspace)
}

/// The workspace of `project`, also while the folder chosen for its records cannot be used, for
/// what says or changes that choice.
///
/// # Errors
/// The project folder cannot be opened.
pub fn workspace_regardless(project: &Path) -> Result<PathBuf, WorkspaceError> {
    let own = resolved(project).map_err(|_| WorkspaceError::Project(project.to_path_buf()))?;
    workspace_of(own.clone()).or_else(|_| {
        let main = link_in(&own).ok().flatten().map(|link| link.project);
        Ok(main.unwrap_or(own))
    })
}

/// The folder that holds the records of the workspace `workspace`, there or not.
///
/// A choice that leads nowhere answers the chosen folder, never the default one. A link that names
/// no folder, or waits to be accepted, answers the link itself: a file, so nothing is read or made
/// below it. Whoever would write asks [`folders`] or [`choice`] first, which say what is wrong.
#[must_use]
pub fn records_folder(workspace: &Path) -> PathBuf {
    match choice(workspace) {
        Ok(choice) => choice.records,
        Err(WorkspaceError::Gone { records, .. }) => records,
        Err(WorkspaceError::Link(link) | WorkspaceError::Unaccepted { link, .. }) => link,
        Err(WorkspaceError::Project(_)) => workspace.join(STATE_FOLDER),
    }
}

/// Accept the link of the project at `workspace`, as it is and leading where it leads now; the
/// folder it leads to. One that waits for nobody is left as it is.
///
/// # Errors
/// The project has no link, its link cannot be followed, or the acceptance cannot be kept.
pub fn accept_link(workspace: &Path) -> Result<PathBuf, String> {
    let own = resolved(workspace)
        .map_err(|_| WorkspaceError::Project(workspace.to_path_buf()).to_string())?;
    let link = link_in(&own).map_err(|e| e.to_string())?.ok_or_else(|| {
        format!(
            "{} has no {LINK_FILE}, so there is nothing to accept",
            shown(&own)
        )
    })?;
    match link.check() {
        Ok(()) => return Ok(link.target),
        Err(WorkspaceError::Unaccepted { .. }) => {}
        Err(e) => return Err(e.to_string()),
    }
    let room = room::folder(&link.project)
        .ok_or("this computer has no Nightshift folder of yours to keep the acceptance in")?;
    let mut all = room::accepted(&room)?;
    all.insert(LINK_FILE.to_owned(), link.revision());
    room::record_accepted(&room, &all)?;
    Ok(link.target)
}

/// The records folder of `workspace` as a message names it: from the workspace, with `/` between its
/// folders, or in full when it is outside or the workspace itself.
#[must_use]
pub fn records_name(workspace: &Path) -> String {
    name_from(workspace, &records_folder(workspace))
}

/// `records` as a message names it from `workspace`; in full also for a workspace that is its own
/// records folder.
pub(crate) fn name_from(workspace: &Path, records: &Path) -> String {
    let below = |folder: &Path| {
        let rel = records.strip_prefix(folder).ok()?;
        let rel = crate::project::paths::shown(rel);
        (!rel.is_empty()).then_some(rel)
    };
    below(workspace)
        .or_else(|| below(&resolved(workspace).ok()?))
        .unwrap_or_else(|| shown(records))
}

/// The workspace whose records hold `path`; `None` when `path` is in no records folder.
///
/// A folder the person's own list names for a project belongs to that project, and any other of the
/// default name to the folder it is in. The rest are known by a link: that of a folder above, or of a
/// project on the list.
#[must_use]
pub fn owner_of(path: &Path) -> Option<PathBuf> {
    let at = resolved(path).ok()?;
    let listed = projects::records_by_project();
    at.ancestors()
        .find_map(|folder| {
            if let Some((project, _)) = listed.iter().find(|(_, records)| records == folder) {
                return Some(project.clone());
            }
            let default = folder.file_name().is_some_and(|n| n == STATE_FOLDER)
                && !folder.join(STATE_FOLDER).holds_folder();
            if default {
                return folder.parent().map(Path::to_path_buf);
            }
            keeps(folder, &at)
                .then(|| workspace_of(folder.to_path_buf()).ok())
                .flatten()
        })
        .or_else(|| listed_owner(&at))
}

/// The workspace that keeps its records in `folder`; `None` when none does.
#[must_use]
pub fn keeper_of(folder: &Path) -> Option<PathBuf> {
    let beside = folder
        .parent()
        .filter(|workspace| records_folder(workspace) == folder);
    if let Some(workspace) = beside {
        return Some(workspace.to_path_buf());
    }
    let at = resolved(folder).ok()?;
    owner_of(&at).filter(|workspace| records_folder(workspace) == at)
}

/// The project `path` belongs to: the workspace whose records hold it, else `path` itself.
#[must_use]
pub fn project_of(path: &Path) -> PathBuf {
    owner_of(path)
        .or_else(|| resolved(path).ok())
        .unwrap_or_else(|| path.to_path_buf())
}

/// Whether the link of `folder` names a records folder that holds `at`.
fn keeps(folder: &Path, at: &Path) -> bool {
    linked_records(folder)
        .ok()
        .flatten()
        .is_some_and(|records| at.starts_with(records))
}

/// The project of the person's own list whose link names a records folder outside it that holds `at`.
fn listed_owner(at: &Path) -> Option<PathBuf> {
    // Without a folder of their own the person has no list.
    projects::paths()
        .ok()?
        .into_iter()
        .map(PathBuf::from)
        .find(|project| keeps(project, at))
}

/// What a command says when `workspace` has no records folder.
#[must_use]
pub fn no_records(workspace: &Path) -> String {
    format!("no {}/ at {}", records_name(workspace), workspace.display())
}

/// What to do when a record in `workspace` could not be written.
#[must_use]
pub fn check_writable(workspace: &Path) -> String {
    format!("check that {}/ is writable", records_name(workspace))
}
