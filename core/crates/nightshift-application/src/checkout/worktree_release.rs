//! Releasing a recorded worktree once its branch is in the owner's checkout. The branch is never
//! deleted; an unmerged branch, or a worktree holding changes that are not committed, stays.
//!
//! [`release`] serves a filed shift. [`remove`] takes one Builder's worktree away once its work is
//! in the shift's branch, and [`decide`] says whether it may go; both read everything again from
//! disk each time, and neither changes a branch or a commit.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use nightshift_domain::loop_guard::fingerprint;
use nightshift_domain::worktree_keep::{kept_branch, Keep, Pending, Place};

pub use crate::checkout::worktree_contents::{dirty, note_copied, private_files, Into};

use crate::checkout::checkouts;
use crate::checkout::git::{common_dir, exchange, succeeds, toplevel, unfinished};
use crate::checkout::ignored::Known;
use crate::checkout::work_target::Worktree;
use crate::checkout::worktree_aside::{place, Refused, Spot};
use crate::checkout::worktree_build::{Build, Cleared};
use crate::checkout::worktree_contents::{self, known, Held, Occupants};
use crate::crew::agents;
use crate::crew::own_work;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::project::workspace::{workspace_root, LINK_FILE};
use crate::record::records::{field, set};

/// What became of one recorded worktree: a line for the report, or one naming why it stays.
#[derive(Debug, PartialEq, Eq)]
pub enum Released {
    /// The worktree is gone and its record cleared.
    Removed(String),
    /// The worktree stays, and why.
    Kept(String),
    /// Nothing to do: no record, a link, or a folder that is not a checkout.
    Untouched,
}

fn clear(record: &Path) {
    if let Err(e) = fs::remove_file(record) {
        eprintln!(
            "ns: the worktree record {} was not removed: {e}",
            record.display()
        );
    }
}

/// Whether the worktree `path` of `checkout` belongs to `workspace`: it is kept inside it, its
/// repository is, or that repository's link names it. The records of a project that was copied
/// still hold the paths of the one it was copied from, whose worktrees are not the copy's.
pub(crate) fn belongs(workspace: &Path, path: &Path, checkout: &Path) -> bool {
    let own = resolved(workspace);
    let inside = |p: &Path| resolved(p).starts_with(&own);
    inside(path)
        || inside(checkout)
        || checkout.join(LINK_FILE).is_named()
            && workspace_root(checkout).is_ok_and(|named| resolved(&named) == own)
}

/// Why nothing is written for a worktree on record that is not in the project of `site`, and what to
/// do: the project was moved with a shift in it, or it is a copy of another.
fn elsewhere(site: &Site, w: &Worktree) -> (String, String) {
    let checkout = w.checkout.display();
    if out_of_reach(&w.checkout).is_some() {
        return (
            format!(
                "project its records name the worktree {} of the repository {checkout}, which is not there now",
                w.path.display()
            ),
            format!(
                "when the project's folder was moved or renamed, put it back so that {checkout} is there again, end this shift, and move the folder after that"
            ),
        );
    }
    (
        format!(
            "project its records name the worktree {} of another place, as the records of a copied project do",
            w.path.display()
        ),
        format!(
            "run this in the project the records were written in; when the repository {checkout} is this project's own, link it with ns link-workspace --host-root \"{checkout}\" --workspace \"{}\"",
            site.workspace().display()
        ),
    )
}

/// Whether every worktree on record, of the site's shift and its agents, belongs to its project. A
/// command that writes asks first: in a copy of a project it would change the original.
///
/// # Errors
/// The first one that does not, and what to do about it.
pub fn ours(site: &Site) -> Result<(), (String, String)> {
    let shift = site.selected_shift().unwrap_or_default();
    let agents = agents::of(site, &shift);
    let all = std::iter::once(site.clone())
        .chain(agents.iter().map(|a| site.for_shift(a)))
        .flat_map(|one| checkouts::each(&one));
    for w in all.filter_map(|(_, read)| read.ok()) {
        if !belongs(site.workspace(), &w.path, &w.checkout) {
            return Err(elsewhere(site, &w));
        }
    }
    Ok(())
}

/// Why the folder `at` cannot be reached; `None` when it can.
#[must_use]
pub fn out_of_reach(at: &Path) -> Option<String> {
    match fs::symlink_metadata(at) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Some(format!("{} is not there", at.display()))
        }
        Err(e) => Some(format!("{}: {e}", at.display())),
        Ok(_) => fs::read_dir(at)
            .err()
            .map(|e| format!("{}: {e}", at.display())),
    }
}

/// Why the worktree of `w`, which Git still lists, cannot be reached: what it holds is not known.
/// `None` for one that can, and for one that is gone from Git's list too.
#[must_use]
pub fn unreachable(w: &Worktree) -> Option<String> {
    let why = out_of_reach(&w.path)?;
    match listed(&w.checkout) {
        Ok(all) if all.iter().all(|l| !same(Path::new(&l.path), &w.path)) => None,
        _ => Some(why),
    }
}

/// A commit that no branch holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stray {
    pub commit: String,
    pub subject: String,
}

impl Stray {
    #[must_use]
    pub fn short(&self) -> &str {
        crate::checkout::git::short(&self.commit)
    }
}

/// The commits made in the worktree `record` names that no branch and not `checkout` holds: only the
/// worktree's own log still names them.
fn strays(record: &Path, checkout: &Path) -> Result<Vec<Stray>, Keep> {
    let Some(w) = Worktree::read(record).map_err(Keep::Unreadable)? else {
        return Ok(Vec::new());
    };
    let sides = own_work::sides(&w, crate::checkout::git::head(checkout).as_deref())
        .map_err(Keep::Unreadable)?;
    sides
        .into_iter()
        .filter(|s| s.branch.is_none() && !s.taken_back)
        .map(|s| {
            let subject = git(checkout, &["log", "-1", "--format=%s", &s.commit])
                .map_err(Keep::Unreadable)?;
            Ok(Stray {
                commit: s.commit,
                subject: subject.trim().to_owned(),
            })
        })
        .collect()
}

/// Whether a branch, or `checkout`, holds every commit made in the worktree `record` names; else
/// the first of the [`strays`].
fn on_a_branch(record: &Path, checkout: &Path) -> Result<(), Keep> {
    strays(record, checkout)?.first().map_or(Ok(()), |s| {
        Err(Keep::Waiting(Pending::Astray(format!(
            "{} is on no branch",
            s.short()
        ))))
    })
}

/// Give each of `commits`, which only the worktree of `record` names, a branch of its own in its
/// repository: what each is called. One that is on a branch by now needs none.
///
/// # Errors
/// They cannot be read, or Git made no branch.
pub fn keep_strays(record: &Path, commits: &[String]) -> Result<Vec<String>, String> {
    let checkout = field(record, "checkout").ok_or("the record names no repository")?;
    let co = Path::new(&checkout);
    strays(record, co)
        .map_err(|why| why.to_string())?
        .into_iter()
        .filter(|s| commits.contains(&s.commit))
        .map(|s| {
            let name = kept_branch(s.short());
            git(co, &["branch", &name, &s.commit]).map(|_| name)
        })
        .collect()
}

/// Whose worktree a filed shift leaves, which says what its work needs before the folder goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Of<'a> {
    /// The shift's own. Its commits need a branch, merged or not, and each file only it holds counts:
    /// nobody promised the owner's own checkout anything about them.
    Shift,
    /// An agent's, by the name of its role. Its branch has to be in the owner's checkout.
    Agent(&'a str),
}

impl Of<'_> {
    fn word(self) -> String {
        match self {
            Self::Shift => "shift",
            Self::Agent(role) => role,
        }
        .to_owned()
    }

    /// Whether the work of `branch` is where this one's has to be; [`on_a_branch`] looks at the
    /// commits themselves.
    fn is_kept(self, co: &Path, branch: &str) -> Result<(), Keep> {
        match self {
            Self::Shift => Ok(()),
            Self::Agent(_) => in_checkout(co, branch),
        }
    }

    /// What is on record of the worktree, as it counts for this one.
    fn known(self, record: &Path) -> Known {
        let known = known(record);
        Known {
            whole: known.whole && self != Self::Shift,
            ..known
        }
    }
}

/// Whether the owner's checkout `co` holds everything on `branch`.
fn in_checkout(co: &Path, branch: &str) -> Result<(), Keep> {
    if succeeds(co, &["merge-base", "--is-ancestor", branch, "HEAD"]) {
        return Ok(());
    }
    Err(Keep::NotMerged {
        commit: branch.to_owned(),
        into: co.display().to_string(),
    })
}

/// What the worktree of `record` holds, looked at in `folder`, when nothing in it would be lost.
fn looked_through(of: Of, record: &Path, co: &Path, folder: &Path) -> Result<Held, Keep> {
    if let Some(command) = unfinished(folder).map_err(Keep::Unreadable)? {
        return Err(Keep::Unfinished(command.to_owned()));
    }
    on_a_branch(record, co)?;
    worktree_contents::read(folder, co, &of.known(record))
}

/// Whether [`release`] would take the worktree away that `record` names, changing nothing.
///
/// # Errors
/// Why it would stay.
pub fn may_go(workspace: &Path, record: &Path, of: Of, occupants: &Occupants) -> Result<(), Keep> {
    let said = |name| field(record, name).ok_or(Keep::NotRecorded);
    let (path, branch, checkout) = (said("path")?, said("branch")?, said("checkout")?);
    let (home, co) = (Path::new(&path), Path::new(&checkout));
    if !belongs(workspace, home, co) {
        return Err(Keep::Elsewhere);
    }
    let now = place(record, home);
    if let Some(why) = out_of_reach(&now) {
        return Err(Keep::Unreachable(why));
    }
    if toplevel(&now).is_none() {
        return Err(Keep::NotAWorktree);
    }
    of.is_kept(co, &branch)?;
    looked_through(of, record, co, &now)?;
    occupants.vacant(&now)
}

/// Whether the worktree `record` names has build output, and nothing in it was written for `rest`.
///
/// # Errors
/// Git cannot answer, or a folder cannot be looked through.
pub fn has_old_build(record: &Path, rest: Duration) -> Result<bool, String> {
    let path = field(record, "path").ok_or("its record names no folder")?;
    let now = place(record, Path::new(&path));
    let folders = worktree_contents::tools_folders(&now, &known(record))?;
    let mut lately = false;
    for folder in &folders {
        fs::walk(&now.join(folder), |_, facts| {
            // A time that is not known, or still to come, says nothing of how long ago it was.
            lately |= facts
                .modified
                .and_then(|at| crate::system::clock::age(at).ok())
                .is_none_or(|age| age < rest);
        })
        .map_err(|e| e.to_string())?;
    }
    Ok(!folders.is_empty() && !lately)
}

/// Clear the build output of the worktree `record` names, when it belongs to `workspace` and nothing
/// works in it. Everything else in the worktree stays, and so does a report, a result or evidence in
/// the same folders.
///
/// # Errors
/// Why nothing was removed.
pub fn clear_build(workspace: &Path, record: &Path) -> Result<Cleared, Keep> {
    let said = |name| field(record, name).ok_or(Keep::NotRecorded);
    let (path, checkout) = (said("path")?, said("checkout")?);
    let (home, co) = (Path::new(&path), Path::new(&checkout));
    if !belongs(workspace, home, co) {
        return Err(Keep::Elsewhere);
    }
    if same(home, co) {
        return Err(Keep::OwnCheckout);
    }
    let now = place(record, home);
    if let Some(why) = out_of_reach(&now) {
        return Err(Keep::Unreachable(why));
    }
    if now.is_link() || !checkout_of(&now, co) {
        return Err(Keep::NotAWorktree);
    }
    worktree_contents::vacant(&now)?;
    let seen = crate::system::clock::now();
    let build = Build::of(&now, co, &known(record)).map_err(Keep::Unreadable)?;
    worktree_contents::vacant(&now)?;
    Ok(build.clear(seen))
}

/// Release the worktree `record` names, when it belongs to `workspace`. A folder that Git lists no
/// more clears the record.
#[must_use]
pub fn release(workspace: &Path, record: &Path, of: Of) -> Released {
    let kind = of.word();
    if !is_plain_file(record) {
        return Released::Untouched;
    }
    let Some(path) = field(record, "path") else {
        return Released::Untouched;
    };
    let home = Path::new(&path);
    if home.is_link() {
        return Released::Untouched;
    }
    let branch = field(record, "branch").unwrap_or_default();
    let checkout = field(record, "checkout").unwrap_or_default();
    let co = Path::new(&checkout);
    let at = Place {
        path: &path,
        repository: &checkout,
        branch: &branch,
        filed: true,
        ..Place::default()
    };
    let kept = |why: &str, next: &str| {
        Released::Kept(format!("kept the {kind} worktree {path}: {why}; {next}"))
    };
    let stays = |why: &Keep| kept(&why.to_string(), &why.next(&at));
    let spot = Spot {
        repository: co,
        record,
        home,
    };
    let gone = || {
        clear(record);
        Released::Removed(format!("the {kind} worktree {path} was already removed"))
    };
    if !belongs(workspace, home, co) {
        return stays(&Keep::Elsewhere);
    }
    match spot.finish() {
        Ok(true) => return gone(),
        Ok(false) => {}
        Err(why) => return stays(&Keep::Unreadable(why)),
    }
    let now = place(record, home);
    if let Some(why) = out_of_reach(&now) {
        // A repository that is gone with all its worktrees has no list to ask.
        let listed = co.holds_folder().then(|| listed(co));
        return match listed {
            Some(Ok(all)) if all.iter().all(|l| !same(Path::new(&l.path), &now)) => gone(),
            _ => stays(&Keep::Unreachable(why)),
        };
    }
    if toplevel(&now).is_none() {
        return Released::Untouched;
    }
    if let Err(merged) = of.is_kept(co, &branch) {
        return kept(
            &format!("branch {branch} is not merged into {checkout}"),
            &merged.next(&at),
        );
    }
    let look = |folder: &Path| looked_through(of, record, co, folder);
    let taken = look(&now)
        .and_then(|_| worktree_contents::vacant(&now))
        .map_err(|why| {
            spot.put_back()
                .map_or_else(Refused::Failed, |()| Refused::Keep(why))
        })
        .and_then(|()| spot.take_away(&look, &mut Vec::new()));
    match taken {
        Ok(()) => {
            clear(record);
            Released::Removed(format!(
                "removed the {kind} worktree {path}; branch {branch} is {}kept",
                if of == Of::Shift { "" } else { "merged and " }
            ))
        }
        Err(Refused::Keep(why)) => stays(&why),
        Err(Refused::Failed(why)) => kept(
            &format!("it could not be removed: {why}"),
            &Keep::Unreadable(String::new()).next(&at),
        ),
    }
}

/// What would be lost with a worktree, for the person who decides about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loss {
    /// The files only it holds, by their path in it. Its branch and commits stay.
    pub files: Vec<String>,
    /// Stands for exactly those files as they are now: [`lose`] asks for it.
    pub approval: String,
}

/// What would be lost with the worktree of `record`, looked at in `folder`.
fn loss_in(record: &Path, co: &Path, folder: &Path) -> Result<Loss, Keep> {
    if let Some(command) = unfinished(folder).map_err(Keep::Unreadable)? {
        return Err(Keep::Unfinished(command.to_owned()));
    }
    on_a_branch(record, co)?;
    files_in(record, co, folder)
}

/// The field of a worktree's record that says its owner chose to keep the folder at Archive.
const CHOSEN: &str = "chosen";
const STAYS: &str = "stays";

/// Note in `record` whether its owner chose that the folder stays when the shift is archived.
///
/// # Errors
/// The record cannot be written.
pub fn choose_to_keep(record: &Path, stays: bool) -> std::io::Result<()> {
    set(record, CHOSEN, if stays { STAYS } else { "" })
}

/// Whether its owner chose that the folder stays when the shift is archived.
#[must_use]
pub fn is_chosen_to_stay(record: &Path) -> bool {
    field(record, CHOSEN).as_deref() == Some(STAYS)
}

/// The files only the worktree of `record` holds, looked at in `folder`.
fn files_in(record: &Path, co: &Path, folder: &Path) -> Result<Loss, Keep> {
    let files = worktree_contents::lost(folder, co, &known(record))?;
    let mut parts = Vec::new();
    for file in &files {
        let at = folder.join(file.trim_end_matches('/'));
        parts.push(file.clone());
        // A changed file that was deleted there has nothing left to read.
        if !at.is_named() {
            continue;
        }
        fs::walk(&at, |path, found| {
            let written = found
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok());
            let name = path.strip_prefix(&at).unwrap_or(path).display();
            parts.push(format!("{name}\0{}\0{written:?}", found.len()));
        })
        .map_err(|e| Keep::Unreadable(e.to_string()))?;
    }
    let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
    Ok(Loss {
        files,
        approval: fingerprint(&parts),
    })
}

/// What would be lost if the person took the worktree away that `record` names, merged or not.
/// Changes nothing.
///
/// # Errors
/// Why nobody may take it away as it stands: somebody is in it, a commit is on no branch, Git has it
/// locked, or what it holds cannot be said in full.
pub fn loss(workspace: &Path, record: &Path, occupants: &Occupants) -> Result<Loss, Keep> {
    let (co, now) = reached(workspace, record)?;
    let lost = loss_in(record, &co, &now)?;
    occupants.vacant(&now)?;
    Ok(lost)
}

/// What only the shift's own worktree of `record` holds, commits and files, whoever works in it.
/// Changes nothing.
///
/// # Errors
/// Why it cannot go as it stands, whatever its owner chooses about them.
pub fn at_risk(workspace: &Path, record: &Path) -> Result<(Vec<Stray>, Loss), Keep> {
    let (co, now) = reached(workspace, record)?;
    if let Some(command) = unfinished(&now).map_err(Keep::Unreadable)? {
        return Err(Keep::Unfinished(command.to_owned()));
    }
    let strays = strays(record, &co)?;
    Ok((strays, files_in(record, &co, &now)?))
}

/// The folder of the worktree `record` names and its repository, once it is one that a person may
/// take away.
fn reached(workspace: &Path, record: &Path) -> Result<(PathBuf, PathBuf), Keep> {
    let said = |name| field(record, name).ok_or(Keep::NotRecorded);
    let (path, branch, checkout) = (said("path")?, said("branch")?, said("checkout")?);
    let (home, co) = (Path::new(&path), Path::new(&checkout));
    if !belongs(workspace, home, co) {
        return Err(Keep::Elsewhere);
    }
    let now = place(record, home);
    if let Some(why) = out_of_reach(&now) {
        return Err(Keep::Unreachable(why));
    }
    if now.is_link() || !checkout_of(&now, co) {
        return Err(Keep::NotAWorktree);
    }
    let all = listed(co).map_err(Keep::Unreadable)?;
    let position = all
        .iter()
        .position(|l| same(Path::new(&l.path), &now))
        .ok_or(Keep::NotAWorktree)?;
    if position == 0 {
        return Err(Keep::OwnCheckout);
    }
    let found = &all[position];
    if found.branch.as_ref() != Some(&branch) {
        return Err(Keep::OtherBranch {
            recorded: branch,
            found: found.branch.clone(),
        });
    }
    if let Some(why) = found.locked.clone().or_else(|| lock(&now)) {
        return Err(Keep::Locked((!why.is_empty()).then_some(why)));
    }
    Ok((co.to_path_buf(), now))
}

/// Take the worktree away that `record` names, with the files `approval` stands for: the person saw
/// them named and chose to lose them. Its branch stays. When anything in it changed since, nothing
/// goes. Its record stays, as a live shift needs it.
///
/// # Errors
/// Why it is still there.
pub fn lose(workspace: &Path, record: &Path, approval: &str) -> Result<(), String> {
    let same_as_seen = |now: &Loss| {
        if now.approval == approval {
            Ok(())
        } else {
            Err("what it holds changed since it was shown; look at it again".to_owned())
        }
    };
    same_as_seen(&loss(workspace, record, &Occupants::default()).map_err(|why| why.to_string())?)?;
    let said = |name| field(record, name).unwrap_or_default();
    let (path, checkout) = (said("path"), said("checkout"));
    let spot = Spot {
        repository: Path::new(&checkout),
        record,
        home: Path::new(&path),
    };
    spot.take_whole(&|folder: &Path| {
        let now = loss_in(record, spot.repository, folder).map_err(|why| why.to_string())?;
        worktree_contents::vacant(folder).map_err(|why| why.to_string())?;
        same_as_seen(&now)
    })
}

/// As [`lose`], for a shift that is filed: the record goes with the worktree.
///
/// # Errors
/// Why it is still there.
pub fn discard(workspace: &Path, record: &Path, approval: &str) -> Result<(), String> {
    lose(workspace, record, approval)?;
    clear(record);
    Ok(())
}

/// Take away the worktree of an agent that ended and left nothing, so it can start again.
///
/// # Errors
/// It holds something after all, or could not be removed, and stays.
pub fn clear_spent(w: &Worktree) -> Result<(), String> {
    let spot = Spot {
        repository: &w.checkout,
        record: w.record(),
        home: &w.path,
    };
    let look = |folder: &Path| -> Result<Held, Keep> {
        let now = w.at(folder);
        if own_work::any(&now) {
            return Err(Keep::Unreadable("it holds work after all".to_owned()));
        }
        worktree_contents::read(folder, &w.checkout, &known(w.record()))
    };
    look(&w.path).map_err(|why| why.to_string())?;
    spot.take_away(&look, &mut Vec::new())
        .map_err(|why| match why {
            Refused::Keep(why) => why.to_string(),
            Refused::Failed(why) => why,
        })
}

/// One Builder's worktree in one repository, and the merge that would let it go.
#[derive(Debug, Clone, Copy)]
pub struct BuilderWorktree<'a> {
    /// The workspace the command runs in; a worktree of any other is left alone.
    pub workspace: &'a Path,
    /// The record its start wrote: the worktree's `path`, its `branch` and the repository's
    /// `checkout`.
    pub record: &'a Path,
    /// The commit that was reviewed and merged.
    pub commit: &'a str,
    /// The shift's branch in this repository.
    pub shift_branch: &'a str,
}

/// What the shift's records say of the assignment at the moment they are asked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Standing {
    /// Whether the record belongs to a Builder, a competition's included.
    pub builder: bool,
    /// Every agent or person working in the worktree or reading it, by name.
    pub in_use_by: Vec<String>,
    /// What still needs the worktree.
    pub pending: Vec<Pending>,
    /// Its competition is over and took another's work, so nothing of it waits to be merged. Its
    /// commits have to be on a branch, which stays.
    pub not_taken: bool,
}

/// What may be done with a worktree now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// It may go, with these ignored entries a build makes again.
    Remove {
        build_output: Vec<String>,
    },
    /// Its folder and Git's entry for it are both gone.
    AlreadyRemoved,
    Keep(Keep),
}

/// What became of a worktree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Removed,
    AlreadyRemoved,
    Kept(Keep),
    /// It was free to go and could not be removed, in the words of what refused.
    Failed(String),
}

/// The report of one worktree, for the records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Removal {
    /// The recorded folder, branch and repository; empty when the record cannot be read.
    pub path: String,
    pub branch: String,
    pub repository: String,
    pub commit: String,
    /// The build output deleted, whatever came after.
    pub cleared: Vec<String>,
    pub outcome: Outcome,
}

/// The `path`, `branch` and `checkout` of a worktree record.
struct Recorded {
    path: String,
    branch: String,
    repository: String,
}

impl Recorded {
    fn read(record: &Path) -> Option<Self> {
        Some(Self {
            path: field(record, "path")?,
            branch: field(record, "branch")?,
            repository: field(record, "checkout")?,
        })
    }
}

/// One worktree as `git worktree list` gives it.
#[derive(Debug, Default)]
pub(crate) struct Listed {
    pub path: String,
    head: String,
    branch: Option<String>,
    /// The lock's reason, empty when it has none.
    locked: Option<String>,
}

/// The worktrees of the repository at `checkout`; Git names its own checkout first.
pub(crate) fn listed(checkout: &Path) -> Result<Vec<Listed>, String> {
    let text = git(checkout, &["worktree", "list", "--porcelain"])?;
    let mut all: Vec<Listed> = Vec::new();
    for line in text.lines() {
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        if word == "worktree" {
            all.push(Listed {
                path: rest.to_owned(),
                ..Listed::default()
            });
            continue;
        }
        let Some(entry) = all.last_mut() else {
            continue;
        };
        match word {
            "HEAD" => rest.clone_into(&mut entry.head),
            "branch" => {
                entry.branch = Some(rest.strip_prefix("refs/heads/").unwrap_or(rest).to_owned());
            }
            "locked" => entry.locked = Some(rest.to_owned()),
            _ => {}
        }
    }
    Ok(all)
}

/// The reason the worktree at `path` is locked for, empty when it has none, by the file Git keeps for
/// it: a Git older than 2.31 lists no lock.
fn lock(path: &Path) -> Option<String> {
    let own = git(path, &["rev-parse", "--absolute-git-dir"]).ok()?;
    let why = fs::read_to_string(Path::new(own.trim_end()).join("locked")).ok()?;
    Some(why.trim_end().to_owned())
}

/// What a read-only Git command printed.
fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let mut all = vec!["--no-optional-locks"];
    all.extend(args);
    crate::checkout::git::text(dir, &all)
}

/// The folder `path` really is, also when it is gone and only its parent can be asked.
pub(crate) fn resolved(path: &Path) -> PathBuf {
    fs::resolved(path).unwrap_or_else(|_| {
        match (path.parent().map(fs::resolved), path.file_name()) {
            (Some(Ok(parent)), Some(name)) => parent.join(name),
            _ => path.to_path_buf(),
        }
    })
}

/// Whether two paths name one folder, also when it is gone and only its parent can be asked.
#[must_use]
pub fn same(a: &Path, b: &Path) -> bool {
    resolved(a) == resolved(b)
}

/// Whether `folder` is the top of a checkout of the repository at `checkout`. A folder that lost
/// its link file would otherwise answer for the repository above it.
fn checkout_of(folder: &Path, checkout: &Path) -> bool {
    toplevel(folder).is_some_and(|top| same(&top, folder))
        && match (common_dir(folder), common_dir(checkout)) {
            (Some(a), Some(b)) => same(&a, &b),
            _ => false,
        }
}

/// Whether `commit` is in the shift's branch.
fn merged(checkout: &Path, commit: &str, shift_branch: &str) -> Result<bool, String> {
    let commit = format!("{commit}^{{commit}}");
    let into = format!("refs/heads/{shift_branch}");
    exchange(
        checkout,
        &["merge-base", "--is-ancestor", &commit, &into],
        b"",
        |code| matches!(code, 0 | 1),
    )
    .map(|(code, _)| code == 0)
}

/// Everything but the files: whose worktree it is, whether it is free, and whether its work is in
/// the shift's branch. Its folder is `at` now. `None` when the worktree is already gone.
fn settled(
    w: &BuilderWorktree,
    r: &Recorded,
    now: &Standing,
    at: &Path,
) -> Result<Option<()>, Keep> {
    if !now.builder {
        return Err(Keep::NotABuilders);
    }
    let checkout = Path::new(&r.repository);
    if !belongs(w.workspace, Path::new(&r.path), checkout) {
        return Err(Keep::Elsewhere);
    }
    if at.is_link() {
        return Err(Keep::NotAWorktree);
    }
    let mut all = listed(checkout).map_err(Keep::Unreadable)?;
    let away = out_of_reach(at);
    let Some(position) = all.iter().position(|l| same(Path::new(&l.path), at)) else {
        return match fs::symlink_metadata(at) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(Keep::Unreachable(format!("{}: {e}", at.display()))),
            Ok(_) => Err(Keep::NotAWorktree),
        };
    };
    if position == 0 {
        return Err(Keep::OwnCheckout);
    }
    if let Some(why) = away {
        return Err(Keep::Unreachable(why));
    }
    if !checkout_of(at, checkout) {
        return Err(Keep::NotAWorktree);
    }
    if let Some(command) = unfinished(at).map_err(Keep::Unreadable)? {
        return Err(Keep::Unfinished(command.to_owned()));
    }
    let found = all.swap_remove(position);
    on_its_branch(w, r, &found)?;
    if let Some(why) = found.locked.or_else(|| lock(at)) {
        return Err(Keep::Locked((!why.is_empty()).then_some(why)));
    }
    if !now.in_use_by.is_empty() {
        return Err(Keep::InUse(now.in_use_by.clone()));
    }
    if let Some(pending) = now.pending.first() {
        return Err(Keep::Waiting(pending.clone()));
    }
    if now.not_taken {
        on_a_branch(w.record, checkout)?;
    } else {
        in_shift(w, checkout, &found.head)?;
    }
    Ok(Some(()))
}

/// The worktree Git `found` is on the branch its record names, and that is not the shift's own.
fn on_its_branch(w: &BuilderWorktree, r: &Recorded, found: &Listed) -> Result<(), Keep> {
    if r.branch == w.shift_branch || found.branch.as_deref() == Some(w.shift_branch) {
        return Err(Keep::ShiftBranch(w.shift_branch.to_owned()));
    }
    if found.branch.as_ref() != Some(&r.branch) {
        return Err(Keep::OtherBranch {
            recorded: r.branch.clone(),
            found: found.branch.clone(),
        });
    }
    Ok(())
}

/// Both the recorded commit and the branch's `head` have to be in the shift's branch.
fn in_shift(w: &BuilderWorktree, checkout: &Path, head: &str) -> Result<(), Keep> {
    // The branch may have moved on since the recorded commit was merged.
    for commit in [w.commit, head] {
        if !merged(checkout, commit, w.shift_branch).map_err(Keep::Unreadable)? {
            return Err(Keep::NotMerged {
                commit: commit.to_owned(),
                into: w.shift_branch.to_owned(),
            });
        }
    }
    Ok(())
}

/// What the worktree, whose folder is `at` now, holds when Git may take it away; `None` when it is
/// already gone.
fn look(
    w: &BuilderWorktree,
    r: &Recorded,
    now: &Standing,
    at: &Path,
) -> Result<Option<Held>, Keep> {
    if settled(w, r, now, at)?.is_none() {
        return Ok(None);
    }
    worktree_contents::read(at, Path::new(&r.repository), &known(w.record)).map(Some)
}

/// Whether the worktree may go now. Changes nothing.
#[must_use]
pub fn decide(w: &BuilderWorktree, standing: &Standing, occupants: &Occupants) -> Decision {
    let Some(r) = Recorded::read(w.record) else {
        return Decision::Keep(Keep::NotRecorded);
    };
    let at = place(w.record, Path::new(&r.path));
    let seen = look(w, &r, standing, &at).and_then(|held| {
        if held.is_some() {
            occupants.vacant(&at)?;
        }
        Ok(held)
    });
    match seen {
        Ok(Some(held)) => Decision::Remove {
            build_output: held.build,
        },
        Ok(None) => Decision::AlreadyRemoved,
        Err(keep) => Decision::Keep(keep),
    }
}

/// The edits in the worktree that nobody committed, when it holds any: they are in no branch, so
/// they go with it.
#[must_use]
pub fn uncommitted(w: &BuilderWorktree) -> Option<Keep> {
    let r = Recorded::read(w.record)?;
    let at = place(w.record, Path::new(&r.path));
    worktree_contents::read(&at, Path::new(&r.repository), &known(w.record))
        .err()
        .filter(|why| matches!(why, Keep::Changed(_)))
}

fn take(w: &BuilderWorktree, r: &Recorded, standing: Asked, cleared: &mut Vec<String>) -> Outcome {
    let (repository, home) = (Path::new(&r.repository), Path::new(&r.path));
    let spot = Spot {
        repository,
        record: w.record,
        home,
    };
    let see = |at: &Path| look(w, r, &standing().map_err(Keep::Unreadable)?, at);
    let first = see(&place(w.record, home));
    match first {
        Ok(Some(_)) => {}
        Ok(None) => return Outcome::AlreadyRemoved,
        Err(keep @ Keep::Unreachable(_)) => return Outcome::Kept(keep),
        Err(keep) => {
            return match spot.put_back() {
                Ok(()) => Outcome::Kept(keep),
                Err(why) => Outcome::Failed(format!("{keep}; {why}")),
            }
        }
    }
    let again = |at: &Path| {
        see(at)?.ok_or_else(|| Keep::Unreachable(format!("{} went meanwhile", at.display())))
    };
    match spot.take_away(&again, cleared) {
        Ok(()) => Outcome::Removed,
        Err(Refused::Keep(keep)) => Outcome::Kept(keep),
        // Another cleanup may have finished first.
        Err(Refused::Failed(why)) => match see(&place(w.record, home)) {
            Ok(None) => Outcome::AlreadyRemoved,
            _ => Outcome::Failed(why),
        },
    }
}

/// Reads the shift's records for how the assignment stands now.
pub type Asked<'a> = &'a dyn Fn() -> Result<Standing, String>;

/// Take the worktree away when nothing holds it. `standing` is asked again right before Git is, so
/// it reads the records each time. Asking for a worktree that is gone says so and does nothing.
#[must_use]
pub fn remove(w: &BuilderWorktree, standing: Asked) -> Removal {
    let recorded = Recorded::read(w.record);
    let mut cleared = Vec::new();
    let outcome = recorded
        .as_ref()
        .map_or(Outcome::Kept(Keep::NotRecorded), |r| {
            let checkout = Path::new(&r.repository);
            let spot = Spot {
                repository: checkout,
                record: w.record,
                home: Path::new(&r.path),
            };
            // Only what this project made is finished here.
            if !belongs(w.workspace, spot.home, checkout) {
                return Outcome::Kept(Keep::Elsewhere);
            }
            match spot.finish() {
                Ok(true) => Outcome::Removed,
                Ok(false) => take(w, r, standing, &mut cleared),
                Err(why) => Outcome::Failed(why),
            }
        });
    let (path, branch, repository) = recorded.map_or_default(|r| (r.path, r.branch, r.repository));
    Removal {
        path,
        branch,
        repository,
        commit: w.commit.to_owned(),
        cleared,
        outcome,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nightshift_domain::layout::STATE_FOLDER;
    use std::cell::Cell;

    const IGNORES: &str = "target/\nnode_modules\n.env\nnotes.txt\n";

    /// A repository on the shift's branch, with one Builder's worktree of it, in a folder of its
    /// own that goes when the test ends.
    struct Bench {
        root: PathBuf,
        commit: String,
    }

    impl Drop for Bench {
        fn drop(&mut self) {
            if let Err(e) = fs::remove_dir_all(&self.root) {
                eprintln!("{} was not removed: {e}", self.root.display());
            }
        }
    }

    fn run(dir: &Path, args: &[&str]) -> String {
        let mut all = vec![
            "-c",
            "user.name=Builder",
            "-c",
            "user.email=builder@example.com",
            "-c",
            "commit.gpgsign=false",
        ];
        all.extend(args);
        git(dir, &all).expect("git answers").trim().to_owned()
    }

    impl Bench {
        /// The Builder committed its work and nothing is merged yet.
        fn unmerged(name: &str) -> Self {
            let root =
                std::env::temp_dir().join(format!("ns-wt-release-{name}-{}", std::process::id()));
            fs::create_dir_all(root.join("repo")).expect("made");
            let mut bench = Self {
                root,
                commit: String::new(),
            };
            let repo = bench.repo();
            run(&repo, &["init", "-q", "-b", "shift"]);
            fs::write(repo.join(".gitignore"), IGNORES).expect("written");
            fs::write(repo.join("a.txt"), "a\n").expect("written");
            run(&repo, &["add", "."]);
            run(&repo, &["commit", "-qm", "start"]);
            let wt = bench.wt();
            let path = wt.display().to_string();
            run(&repo, &["worktree", "add", "-q", "-b", "shift-ab12", &path]);
            fs::write(wt.join("b.txt"), "b\n").expect("written");
            run(&wt, &["add", "."]);
            run(&wt, &["commit", "-qm", "work"]);
            bench.commit = run(&wt, &["rev-parse", "HEAD"]);
            bench.record(&wt, "shift-ab12");
            bench
        }

        fn merged(name: &str) -> Self {
            let bench = Self::unmerged(name);
            let merge = ["merge", "-q", "--no-ff", "-m", "merge", "shift-ab12"];
            run(&bench.repo(), &merge);
            bench
        }

        fn repo(&self) -> PathBuf {
            self.root.join("repo")
        }

        fn wt(&self) -> PathBuf {
            self.root.join("wt")
        }

        fn record(&self, path: &Path, branch: &str) {
            let text = format!(
                "path={}\nbranch={branch}\ncheckout={}\n",
                path.display(),
                self.repo().display()
            );
            fs::write(self.root.join("record"), text).expect("written");
        }

        fn remove_when(&self, standing: &dyn Fn() -> Standing) -> Removal {
            let record = self.root.join("record");
            let w = BuilderWorktree {
                workspace: &self.root,
                record: &record,
                commit: &self.commit,
                shift_branch: "shift",
            };
            remove(&w, &|| Ok(standing()))
        }

        fn remove(&self) -> Removal {
            self.remove_when(&builder)
        }

        /// It stayed, with its work in place, and this is why.
        fn kept(&self) -> Keep {
            self.kept_when(&builder)
        }

        fn kept_when(&self, standing: &dyn Fn() -> Standing) -> Keep {
            let done = self.remove_when(standing);
            assert!(self.wt().join("b.txt").is_file(), "{done:?}");
            assert!(done.cleared.is_empty(), "{done:?}");
            match done.outcome {
                Outcome::Kept(keep) => keep,
                other => panic!("it was not kept: {other:?}"),
            }
        }
    }

    fn builder() -> Standing {
        Standing {
            builder: true,
            ..Standing::default()
        }
    }

    #[test]
    fn a_merged_clean_worktree_goes_and_its_branch_and_commit_stay() {
        let bench = Bench::merged("clean");
        let done = bench.remove();
        assert_eq!(done.outcome, Outcome::Removed);
        assert_eq!(done.branch, "shift-ab12");
        assert!(!bench.wt().exists());
        let repo = bench.repo();
        assert_eq!(run(&repo, &["rev-parse", "shift-ab12"]), bench.commit);
        assert_eq!(run(&repo, &["show", "shift:b.txt"]), "b");
        assert!(bench.root.join("record").is_file());

        assert_eq!(bench.remove().outcome, Outcome::AlreadyRemoved);
    }

    #[test]
    fn changed_and_untracked_files_keep_it() {
        let bench = Bench::merged("dirty");
        fs::write(bench.wt().join("a.txt"), "changed\n").expect("written");
        fs::write(bench.wt().join("new file.txt"), "new\n").expect("written");
        let files = vec!["a.txt".to_owned(), "new file.txt".to_owned()];
        assert_eq!(bench.kept(), Keep::Changed(files));
    }

    #[test]
    fn a_renamed_file_is_named_once() {
        let bench = Bench::merged("renamed");
        run(&bench.wt(), &["mv", "a.txt", "c.txt"]);
        assert_eq!(bench.kept(), Keep::Changed(vec!["c.txt".to_owned()]));
    }

    #[test]
    fn an_edit_git_was_told_to_overlook_keeps_it() {
        let bench = Bench::merged("overlooked");
        run(
            &bench.wt(),
            &["update-index", "--skip-worktree", "--", "a.txt"],
        );
        fs::write(bench.wt().join("a.txt"), "mine\n").expect("written");
        assert_eq!(bench.kept(), Keep::Unchecked(vec!["a.txt".to_owned()]));
    }

    #[test]
    fn a_private_ignored_file_keeps_it_and_its_build_output() {
        let bench = Bench::merged("private");
        fs::create_dir(bench.wt().join("target")).expect("made");
        fs::write(bench.wt().join("target/app"), "built").expect("written");
        fs::write(bench.wt().join(".env"), "TOKEN=x").expect("written");
        fs::write(bench.wt().join("notes.txt"), "mine").expect("written");
        let files = vec![".env".to_owned(), "notes.txt".to_owned()];
        assert_eq!(bench.kept(), Keep::Ignored(files));
        assert!(bench.wt().join("target/app").is_file());
    }

    #[test]
    fn filing_a_shift_keeps_a_merged_worktree_that_holds_a_private_file() {
        let bench = Bench::merged("filed-private");
        fs::write(bench.wt().join(".env"), "KEY=1\n").expect("written");
        let record = bench.root.join("record");
        match release(&bench.root, &record, Of::Shift) {
            Released::Kept(why) => assert!(why.contains(".env"), "{why}"),
            other => panic!("it was not kept: {other:?}"),
        }
        assert!(bench.wt().join(".env").is_file() && record.is_file());
        fs::remove_file(bench.wt().join(".env")).expect("removed");
        assert!(matches!(
            release(&bench.root, &record, Of::Shift),
            Released::Removed(_)
        ));
        assert!(!bench.wt().exists());
    }

    #[test]
    fn filing_keeps_a_worktree_whose_commit_no_branch_holds() {
        let bench = Bench::merged("detached");
        let wt = bench.wt();
        run(&wt, &["checkout", "-q", "--detach"]);
        run(
            &wt,
            &["commit", "-q", "--allow-empty", "-m", "on no branch"],
        );
        let lost = run(&wt, &["rev-parse", "--short=7", "HEAD"]);
        run(&wt, &["checkout", "-q", "shift-ab12"]);
        let said = release(&bench.root, &bench.root.join("record"), Of::Agent("agent"));
        assert!(
            matches!(&said, Released::Kept(why) if why.contains(&format!("commit {lost} is on no branch"))
                && why.contains(&format!("branch kept-{lost} {lost}`"))),
            "{said:?}"
        );
        run(&wt, &["branch", "kept", &lost]);
        let said = release(&bench.root, &bench.root.join("record"), Of::Agent("agent"));
        assert!(matches!(said, Released::Removed(_)), "{said:?}");
    }

    #[test]
    fn filing_in_a_copy_of_a_project_leaves_the_worktrees_of_the_original() {
        let bench = Bench::merged("copied");
        let copy = std::env::temp_dir().join(format!("ns-wt-copy-{}", std::process::id()));
        fs::create_dir_all(&copy).expect("made");
        let record = copy.join("record");
        fs::copy(bench.root.join("record"), &record).expect("copied");
        let done = release(&copy, &record, Of::Shift);
        assert!(matches!(&done, Released::Kept(_)), "{done:?}");
        assert!(bench.wt().join("b.txt").is_file());
        // A repository outside the workspace that links to it is the workspace's own.
        fs::create_dir_all(copy.join(STATE_FOLDER)).expect("made");
        let link = format!("{}\n", resolved(&copy).display());
        fs::write(bench.repo().join(LINK_FILE), link).expect("linked");
        let done = release(&copy, &record, Of::Shift);
        assert!(matches!(&done, Released::Removed(_)), "{done:?}");
        fs::remove_dir_all(&copy).expect("removed");
    }

    #[test]
    fn build_output_alone_goes_with_it() {
        let bench = Bench::merged("build");
        fs::create_dir_all(bench.wt().join("target/debug")).expect("made");
        fs::write(bench.wt().join("target/debug/app"), "built").expect("written");
        fs::create_dir_all(bench.wt().join("web/node_modules/x")).expect("made");
        for file in ["x/i.js", ".package-lock.json"] {
            fs::write(bench.wt().join("web/node_modules").join(file), "x").expect("written");
        }
        let done = bench.remove();
        assert_eq!(done.outcome, Outcome::Removed);
        assert_eq!(done.cleared, ["target/", "web/node_modules/"]);
        assert!(!bench.wt().exists());
    }

    #[cfg(unix)]
    #[test]
    fn links_to_outside_go_and_what_they_lead_to_stays() {
        use std::os::unix::fs::symlink;
        let bench = Bench::merged("links");
        let outside = bench.root.join("shared");
        fs::create_dir(&outside).expect("made");
        fs::write(outside.join("kept"), "x").expect("written");
        symlink(&outside, bench.wt().join("node_modules")).expect("linked");
        fs::create_dir(bench.wt().join("target")).expect("made");
        symlink(&outside, bench.wt().join("target/shared")).expect("linked");
        assert_eq!(bench.remove().outcome, Outcome::Removed);
        assert!(!bench.wt().exists());
        assert!(outside.join("kept").is_file());
    }

    #[cfg(unix)]
    #[test]
    fn a_record_that_names_a_link_removes_nothing() {
        let bench = Bench::merged("linked");
        let link = bench.root.join("link");
        std::os::unix::fs::symlink(bench.wt(), &link).expect("linked");
        bench.record(&link, "shift-ab12");
        assert_eq!(bench.kept(), Keep::NotAWorktree);
    }

    #[test]
    fn a_locked_worktree_stays_with_the_reason_it_was_locked_for() {
        let bench = Bench::merged("locked");
        let path = bench.wt().display().to_string();
        let lock = ["worktree", "lock", "--reason", "on loan", &path];
        run(&bench.repo(), &lock);
        assert_eq!(bench.kept(), Keep::Locked(Some("on loan".to_owned())));
    }

    #[test]
    fn unmerged_work_stays() {
        let bench = Bench::unmerged("unmerged");
        let keep = Keep::NotMerged {
            commit: bench.commit.clone(),
            into: "shift".to_owned(),
        };
        assert_eq!(bench.kept(), keep);
    }

    #[test]
    fn a_commit_added_after_the_merge_keeps_it() {
        let bench = Bench::merged("later");
        fs::write(bench.wt().join("c.txt"), "c\n").expect("written");
        run(&bench.wt(), &["add", "."]);
        run(&bench.wt(), &["commit", "-qm", "more"]);
        let keep = Keep::NotMerged {
            commit: run(&bench.wt(), &["rev-parse", "HEAD"]),
            into: "shift".to_owned(),
        };
        assert_eq!(bench.kept(), keep);
    }

    #[test]
    fn another_branch_or_none_keeps_it() {
        let bench = Bench::merged("branch");
        let other = |found: Option<&str>| Keep::OtherBranch {
            recorded: "shift-ab12".to_owned(),
            found: found.map(str::to_owned),
        };
        run(&bench.wt(), &["switch", "-q", "-c", "mine"]);
        assert_eq!(bench.kept(), other(Some("mine")));
        run(&bench.wt(), &["switch", "-q", "--detach"]);
        assert_eq!(bench.kept(), other(None));
    }

    #[test]
    fn only_a_recorded_builders_worktree_goes() {
        let bench = Bench::merged("others");
        assert_eq!(bench.kept_when(&Standing::default), Keep::NotABuilders);
        bench.record(&bench.repo(), "shift");
        assert_eq!(bench.kept(), Keep::OwnCheckout);
        let own = bench.root.join("coordinator");
        let path = own.display().to_string();
        run(&bench.repo(), &["switch", "-q", "--detach"]);
        run(&bench.repo(), &["worktree", "add", "-q", &path, "shift"]);
        bench.record(&own, "shift");
        assert_eq!(bench.kept(), Keep::ShiftBranch("shift".to_owned()));
        assert!(own.join("b.txt").is_file());
        bench.record(&bench.root, "shift-ab12");
        assert_eq!(bench.kept(), Keep::NotAWorktree);
        fs::remove_file(bench.root.join("record")).expect("removed");
        assert_eq!(bench.kept(), Keep::NotRecorded);
    }

    #[test]
    fn a_reader_keeps_it_until_its_process_ends() {
        use crate::system::process::{recorded, start_time, Alive};
        let bench = Bench::merged("reader");
        // It reads its input until that closes.
        let mut reader = std::process::Command::new("git")
            .args(["hash-object", "--stdin"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
            .expect("started");
        let pid = reader.id().to_string();
        let start = start_time(&pid);
        let standing = || Standing {
            in_use_by: (recorded(&pid, &start) == Alive::Yes)
                .then(|| "the Reviewer of item ab12".to_owned())
                .into_iter()
                .collect(),
            ..builder()
        };
        let keep = Keep::InUse(vec!["the Reviewer of item ab12".to_owned()]);
        assert_eq!(bench.kept_when(&standing), keep);
        drop(reader.stdin.take());
        reader.wait().expect("ended");
        assert_eq!(bench.remove_when(&standing).outcome, Outcome::Removed);
    }

    #[test]
    fn work_still_pending_elsewhere_keeps_it() {
        let bench = Bench::merged("pending");
        let pending = Pending::Merge("api".to_owned());
        let standing = || Standing {
            pending: vec![pending.clone()],
            ..builder()
        };
        assert_eq!(bench.kept_when(&standing), Keep::Waiting(pending.clone()));
    }

    #[test]
    fn a_private_file_written_after_the_first_look_puts_the_folder_back() {
        // Right after it was moved aside, and after the build output went.
        for (moment, cleared) in [(2, vec![]), (3, vec!["target/".to_owned()])] {
            let bench = Bench::merged(&format!("race-{moment}"));
            fs::create_dir(bench.wt().join("target")).expect("made");
            let asked = Cell::new(0);
            let standing = || {
                asked.set(asked.get() + 1);
                if asked.get() == moment {
                    let record = bench.root.join("record");
                    let now = place(&record, &bench.wt());
                    assert_ne!(now, bench.wt(), "nobody writes to it by its name now");
                    fs::write(now.join(".env"), "TOKEN=x").expect("written");
                }
                builder()
            };
            let done = bench.remove_when(&standing);
            let keep = Keep::Ignored(vec![".env".to_owned()]);
            assert_eq!(done.outcome, Outcome::Kept(keep));
            assert_eq!(done.cleared, cleared);
            assert!(bench.wt().join(".env").is_file());
            assert!(bench.wt().join("b.txt").is_file());
            let listed = run(&bench.repo(), &["worktree", "list"]);
            assert!(!listed.contains("leaving"), "{listed}");
        }
    }

    /// The folder the worktree's record in Git names.
    fn git_says(bench: &Bench) -> bool {
        listed(&bench.repo())
            .expect("the list")
            .iter()
            .any(|l| l.branch.as_deref() == Some("shift-ab12"))
    }

    #[test]
    fn a_folder_that_cannot_be_reached_is_left_with_gits_record_of_it() {
        let bench = Bench::merged("away");
        let wt = bench.wt();
        run(&wt, &["checkout", "-q", "--detach"]);
        run(
            &wt,
            &["commit", "-q", "--allow-empty", "-m", "on no branch"],
        );
        let only = run(&wt, &["rev-parse", "HEAD"]);
        run(&wt, &["checkout", "-q", "shift-ab12"]);
        let away = bench.root.join("away");
        fs::rename(&wt, &away).expect("its disk is away");
        let done = bench.remove();
        assert!(
            matches!(done.outcome, Outcome::Kept(Keep::Unreachable(_))),
            "{done:?}"
        );
        let record = bench.root.join("record");
        match release(&bench.root, &record, Of::Shift) {
            Released::Kept(why) => assert!(why.contains("cannot be reached"), "{why}"),
            other => panic!("it was not kept: {other:?}"),
        }
        assert!(record.is_file() && git_says(&bench));
        fs::rename(&away, &wt).expect("the disk is back");
        assert_eq!(run(&wt, &["status", "--porcelain"]), "");
        assert!(run(&wt, &["reflog", "--format=%H"]).contains(&only));

        // Deleted on purpose, the command the line gives settles it.
        let place = Place {
            path: &wt.display().to_string(),
            repository: &bench.repo().display().to_string(),
            ..Place::default()
        };
        let next = Keep::Unreachable(String::new()).next(&place);
        assert!(next.contains("worktree remove"), "{next}");
        fs::remove_dir_all(&wt).expect("deleted");
        run(
            &bench.repo(),
            &["worktree", "remove", &wt.display().to_string()],
        );
        assert_eq!(bench.remove().outcome, Outcome::AlreadyRemoved);
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_nobody_may_read_stays() {
        use std::os::unix::fs::PermissionsExt;
        let bench = Bench::merged("closed");
        let closed = bench.wt().join("closed");
        fs::create_dir(&closed).expect("made");
        fs::write(closed.join("notes.txt"), "mine").expect("written");
        for dir in [closed, bench.wt()] {
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o000)).expect("closed");
            let done = bench.remove();
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).expect("opened");
            assert!(
                matches!(
                    done.outcome,
                    Outcome::Kept(Keep::Unreadable(_) | Keep::Unreachable(_))
                ),
                "{done:?}"
            );
            assert!(bench.wt().join("closed/notes.txt").is_file());
        }
    }

    #[test]
    fn a_removal_cut_short_is_undone_or_finished_by_the_next() {
        let bench = Bench::merged("cut-short");
        let (repo, record) = (bench.repo(), bench.root.join("record"));
        let aside = bench.root.join(".wt.leaving-1");
        let (from, to) = (
            bench.wt().display().to_string(),
            aside.display().to_string(),
        );
        // It was moved and not looked at again: what it holds puts it back.
        crate::record::records::set(&record, "aside", &to).expect("noted");
        run(&repo, &["worktree", "move", &from, &to]);
        fs::write(aside.join(".env"), "TOKEN=x").expect("written");
        assert_eq!(bench.kept(), Keep::Ignored(vec![".env".to_owned()]));
        fs::remove_file(bench.wt().join(".env")).expect("removed");

        // Both places out of reach, it is neither gone nor removed.
        crate::record::records::set(&record, "aside", &to).expect("noted");
        run(&repo, &["worktree", "move", &from, &to]);
        let away = bench.root.join("away");
        fs::rename(&aside, &away).expect("its disk is away");
        let done = bench.remove();
        assert!(
            matches!(done.outcome, Outcome::Kept(Keep::Unreachable(_))),
            "{done:?}"
        );
        assert!(git_says(&bench));
        fs::rename(&away, &aside).expect("the disk is back");
        run(&repo, &["worktree", "move", &to, &from]);

        // It was seen and partly deleted: the rest goes, and Git's record with it.
        crate::record::records::set(&record, "aside", &to).expect("noted");
        run(&repo, &["worktree", "move", &from, &to]);
        let later = crate::system::clock::epoch_now() + 5;
        crate::record::records::set(&record, "going", &later.to_string()).expect("noted");
        fs::remove_file(aside.join(crate::checkout::git::GIT_FOLDER)).expect("deleted first");
        assert_eq!(bench.remove().outcome, Outcome::Removed);
        assert!(!aside.exists() && !git_says(&bench));
        assert_eq!(bench.remove().outcome, Outcome::AlreadyRemoved);
    }

    #[test]
    fn a_git_command_that_is_not_finished_keeps_it() {
        let bench = Bench::merged("am");
        let wt = bench.wt();
        // Two patches, the first of which does not apply.
        run(&wt, &["checkout", "-q", "-b", "patches"]);
        for (file, text) in [("b.txt", "b, patched\n"), ("c.txt", "c\n")] {
            fs::write(wt.join(file), text).expect("written");
            run(&wt, &["add", "."]);
            run(&wt, &["commit", "-qm", file]);
        }
        let patches = bench.root.join("patches");
        let to = patches.display().to_string();
        run(&wt, &["format-patch", "-q", "-2", "-o", &to]);
        run(&wt, &["checkout", "-q", "shift-ab12"]);
        run(&wt, &["branch", "-qD", "patches"]);
        fs::write(wt.join("b.txt"), "other\n").expect("written");
        run(&wt, &["commit", "-qam", "other"]);
        run(&bench.repo(), &["merge", "-q", "-m", "merge", "shift-ab12"]);
        let mut files: Vec<String> = fs::read_dir(&patches)
            .expect("the patches")
            .map(|e| e.expect("one").path().display().to_string())
            .collect();
        files.sort();
        // Git asks for a name before it applies the first patch.
        let mut am = vec![
            "-c",
            "user.name=Builder",
            "-c",
            "user.email=builder@example.com",
            "am",
        ];
        am.extend(files.iter().map(String::as_str));
        assert!(git(&wt, &am).is_err(), "it stops on the first");
        assert_eq!(run(&wt, &["status", "--porcelain"]), "");
        assert_eq!(bench.kept(), Keep::Unfinished("am".to_owned()));
        run(&wt, &["am", "--abort"]);

        // A merge whose conflicts are settled and that is not committed.
        let head = run(&bench.repo(), &["rev-parse", "HEAD"]);
        fs::write(bench.repo().join("z.txt"), "z\n").expect("written");
        run(&bench.repo(), &["add", "."]);
        run(&bench.repo(), &["commit", "-qm", "theirs"]);
        run(&wt, &["merge", "-q", "--no-commit", "--no-ff", &head]);
        assert_eq!(bench.kept(), Keep::Unfinished("merge".to_owned()));
    }

    #[cfg(unix)]
    #[test]
    fn a_process_that_works_in_it_keeps_it_until_it_ends() {
        let bench = Bench::merged("occupied");
        let mut held = std::process::Command::new("cat")
            .current_dir(bench.wt())
            .stdin(std::process::Stdio::piped())
            .spawn()
            .expect("started");
        match bench.kept() {
            Keep::Occupied(by) => {
                assert_eq!(by, [format!("cat (process {})", held.id())]);
            }
            other => panic!("kept for something else: {other:?}"),
        }
        drop(held.stdin.take());
        held.wait().expect("ended");
        assert_eq!(bench.remove().outcome, Outcome::Removed);
    }

    #[test]
    fn a_persons_files_in_a_folder_called_build_output_keep_it() {
        let bench = Bench::merged("inside");
        let target = bench.wt().join("target");
        fs::create_dir_all(target.join("debug")).expect("made");
        fs::write(target.join("debug/app"), "built").expect("written");
        for file in [".env.production", "notes.md", "app.sqlite"] {
            fs::write(target.join(file), "mine").expect("written");
            let keep = Keep::Ignored(vec![format!("target/{file}")]);
            assert_eq!(bench.kept(), keep);
            let record = bench.root.join("record");
            let filed = release(&bench.root, &record, Of::Shift);
            assert!(
                matches!(&filed, Released::Kept(why) if why.contains(file)),
                "{filed:?}"
            );
            fs::remove_file(target.join(file)).expect("removed");
        }
        let sdk = target.join("sdk");
        fs::create_dir(&sdk).expect("made");
        run(&sdk, &["init", "-q", "-b", "main"]);
        run(&sdk, &["commit", "-q", "--allow-empty", "-m", "mine"]);
        assert_eq!(bench.kept(), Keep::Ignored(vec!["target/sdk/".to_owned()]));
        fs::remove_dir_all(&sdk).expect("removed");
        assert_eq!(bench.remove().outcome, Outcome::Removed);
    }

    #[test]
    fn a_folder_that_lost_its_link_to_the_repository_stays() {
        let bench = Bench::merged("cut");
        fs::remove_file(bench.wt().join(crate::checkout::git::GIT_FOLDER)).expect("removed");
        assert_eq!(bench.kept(), Keep::NotAWorktree);
    }

    #[test]
    fn a_worktree_with_submodules_stays_whole_and_names_them() {
        let bench = Bench::merged("submodules");
        let repo = bench.repo();
        let sub = bench.root.join("sub");
        fs::create_dir(&sub).expect("made");
        run(&sub, &["init", "-q", "-b", "main"]);
        run(&sub, &["commit", "-q", "--allow-empty", "-m", "sub"]);
        let from = sub.display().to_string();
        let add = [
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "--quiet",
            "add",
            &from,
            "sub",
        ];
        run(&bench.wt(), &add);
        run(&bench.wt(), &["commit", "-qm", "sub"]);
        run(&repo, &["merge", "-q", "-m", "merge", "shift-ab12"]);
        assert_eq!(bench.kept(), Keep::Submodules(vec!["sub".to_owned()]));
        // A commit made only in the submodule is a change of the worktree.
        run(
            &bench.wt().join("sub"),
            &["commit", "-q", "--allow-empty", "-m", "mine"],
        );
        assert_eq!(bench.kept(), Keep::Changed(vec!["sub".to_owned()]));
    }

    /// The owner's files, ignored and not, copied into the worktree and noted as copies.
    fn with_copies(name: &str) -> Bench {
        let bench = Bench::merged(name);
        fs::write(bench.repo().join(".git/info/exclude"), "config/\n").expect("written");
        let files = [".env", "local.txt", "config/keys/dev.pem"];
        for file in files {
            for top in [bench.repo(), bench.wt()] {
                fs::create_dir_all(top.join(file).parent().expect("a folder")).expect("made");
                fs::write(top.join(file), format!("{file}\n")).expect("written");
            }
        }
        let files: Vec<String> = files.iter().map(|f| (*f).to_owned()).collect();
        note_copied(&bench.root.join("record"), &files).expect("noted");
        bench
    }

    #[test]
    fn unchanged_copies_of_the_owners_files_go_with_it() {
        let bench = with_copies("copies");
        assert_eq!(bench.remove().outcome, Outcome::Removed);
        assert!(!bench.wt().exists());
        for file in [".env", "local.txt", "config/keys/dev.pem"] {
            let text = fs::read_to_string(bench.repo().join(file)).expect("the owner's own");
            assert_eq!(text, format!("{file}\n"));
        }
        let filed = with_copies("copies-filed");
        let done = release(&filed.root, &filed.root.join("record"), Of::Shift);
        assert!(matches!(&done, Released::Removed(_)), "{done:?}");
        assert!(!filed.wt().exists());
    }

    #[test]
    fn a_copy_that_was_changed_or_joined_by_another_file_keeps_it() {
        let bench = with_copies("copy-changed");
        let copy = bench.wt().join(".env");
        fs::write(&copy, "mine\n").expect("written");
        assert_eq!(bench.kept(), Keep::CopyChanged(vec![".env".to_owned()]));
        fs::write(&copy, ".env\n").expect("written");
        let more = bench.wt().join("config/keys/mine.pem");
        fs::write(&more, "x").expect("written");
        assert_eq!(bench.kept(), Keep::Ignored(vec!["config/".to_owned()]));
        fs::remove_file(more).expect("removed");
        fs::remove_file(bench.repo().join("local.txt")).expect("the owner removed his");
        let keep = Keep::CopyChanged(vec!["local.txt".to_owned()]);
        assert_eq!(bench.kept(), keep);
    }

    #[test]
    fn a_removal_git_refuses_is_reported_and_leaves_the_work_and_the_copies() {
        let bench = with_copies("refused");
        // Git takes what a submodule left in its own folder for one that is there.
        let modules = run(&bench.wt(), &["rev-parse", "--git-path", "modules"]);
        fs::create_dir_all(Path::new(&modules).join("old")).expect("made");
        let done = bench.remove();
        assert!(matches!(done.outcome, Outcome::Failed(_)), "{done:?}");
        for file in ["b.txt", ".env", "local.txt", "config/keys/dev.pem"] {
            assert!(bench.wt().join(file).is_file(), "{file}");
        }
        assert_eq!(run(&bench.repo(), &["show", "shift:b.txt"]), "b");
    }

    #[test]
    fn a_copy_of_a_project_never_removes_a_worktree_of_the_original() {
        let bench = Bench::merged("builder-copied");
        let copy = std::env::temp_dir().join(format!("ns-wt-builder-{}", std::process::id()));
        fs::create_dir_all(&copy).expect("made");
        let record = copy.join("record");
        fs::copy(bench.root.join("record"), &record).expect("copied");
        let w = BuilderWorktree {
            workspace: &copy,
            record: &record,
            commit: &bench.commit,
            shift_branch: "shift",
        };
        let done = remove(&w, &|| Ok(builder()));
        assert_eq!(done.outcome, Outcome::Kept(Keep::Elsewhere));
        assert!(bench.wt().join("b.txt").is_file());
        fs::remove_dir_all(&copy).expect("removed");
    }

    #[test]
    fn records_that_cannot_be_read_again_keep_it() {
        let bench = Bench::merged("unread");
        let record = bench.root.join("record");
        let w = BuilderWorktree {
            workspace: &bench.root,
            record: &record,
            commit: &bench.commit,
            shift_branch: "shift",
        };
        let done = remove(&w, &|| Err("the list is gone".to_owned()));
        let keep = Keep::Unreadable("the list is gone".to_owned());
        assert_eq!(done.outcome, Outcome::Kept(keep));
        assert!(bench.wt().join("b.txt").is_file());
    }
}
