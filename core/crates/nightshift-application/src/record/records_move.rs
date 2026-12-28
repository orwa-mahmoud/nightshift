//! Changing where a project keeps its records: the whole folder goes to another name or place, a
//! new one is set up beside it, or one that already holds records is taken into use. [`plan`] says
//! what a change does and holds every refusal; [`carry_out`] makes the change.
//!
//! A move writes the new place into the person's list and the project's link, renames the folder,
//! and then writes again what depends on its place. A note in the records says the move is under
//! way and goes with them, so a move that was cut short is finished by asking for it again.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use nightshift_domain::words::counted;
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::layout::{STATE_FOLDER, STATE_VERSION_FILE};
use nightshift_domain::path_text::is_absolute;
use nightshift_domain::state_kind::{refuse_message, StateKind};

use crate::checkout::git;
use crate::project::folder_move::{self, Recovered};
use crate::project::paths::{resolved_as_far, shown, tidy};
use crate::project::projects::{keep_records, records_before, records_of};
use crate::project::scaffold;
use crate::project::setup::{hide_from_git, link_records, make_records_folder, show_to_git};
use crate::project::site::Site;
use crate::project::state_dir::{is_plain_folder, kind_of};
use crate::project::workspace::{choice, holds_records, link_target, WorkspaceError, LINK_FILE};
use crate::record::records::field;
use crate::record::said::{said, Said};
use crate::record::sharing::Repo;
use crate::system::fs::resolved;
use crate::system::lock::PidLock;
use crate::system::write;

mod refusal;
mod repair;

pub use refusal::{in_use_besides, shifts_at_work, stop_first};
pub(crate) use repair::{checkouts, Checkout};

/// A way to change where the records are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// The whole folder goes to the new name or place.
    Move,
    /// A new folder is set up as for a new project, and the one before stays untouched.
    Fresh,
    /// A folder that already holds records is taken into use.
    Use,
}

impl Way {
    pub const ALL: [Self; 3] = [Self::Move, Self::Fresh, Self::Use];

    /// The word a command names it by.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Move => "move",
            Self::Fresh => "fresh",
            Self::Use => "use",
        }
    }
}

/// A change nothing stands in the way of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Planned {
    /// Where the records are, or were to be when nothing is there.
    pub from: PathBuf,
    pub to: PathBuf,
    /// What the change does, a sentence each.
    pub lines: Vec<String>,
}

/// The note a move keeps in the records while something still depends on the place they were in.
struct Underway {
    from: PathBuf,
    to: PathBuf,
}

impl Underway {
    /// Where the note is kept: in the folder of the moves under way.
    fn file(site: &Site) -> Option<PathBuf> {
        site.path("moves").map(|moves| moves.join("records-folder"))
    }

    fn read(site: &Site) -> Option<Self> {
        let file = Self::file(site)?;
        Some(Self {
            from: field(&file, "from")?.into(),
            to: field(&file, "to")?.into(),
        })
    }

    fn write(&self, site: &Site) -> Result<(), String> {
        let file = Self::file(site).ok_or("the layout keeps no folder for moves under way")?;
        let text = format!("from={}\nto={}\n", self.from.display(), self.to.display());
        file.parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| write::replace(&file, &text))
            .map_err(|e| format!("{} cannot be written: {e}", file.display()))
    }

    fn forget(site: &Site) -> Result<(), String> {
        let Some(file) = Self::file(site) else {
            return Ok(());
        };
        write::drop_path(&file).map_err(|e| format!("{} cannot be removed: {e}", file.display()))
    }
}

/// The place the records of `site` were moved from while something still depends on it. The same
/// move finishes it.
#[must_use]
pub fn unfinished(site: &Site) -> Option<PathBuf> {
    Underway::read(site)
        .filter(|note| note.to == site.state().root())
        .map(|note| note.from)
}

/// The project's folder, as the disk names it.
fn workspace_of(site: &Site) -> Result<PathBuf, String> {
    resolved(site.workspace())
        .map_err(|_| WorkspaceError::Project(site.workspace().to_path_buf()).to_string())
}

/// That a change could not be looked into, for the reason `why`, which only the core words.
fn unchecked(why: &str) -> Said {
    said!("recordsUnchecked", "{why}", why = why)
}

/// The place `named` means: from the project's folder, so a name alone is a folder in it.
fn placed(workspace: &Path, named: &Path) -> Result<PathBuf, Said> {
    let text = named.to_string_lossy();
    if text.trim().is_empty() {
        return Err(said!("recordsUnnamed", "name a folder for the records"));
    }
    if text.contains(['\t', '\n', '\r']) {
        return Err(said!(
            "recordsNameUnusable",
            "{name} has a tab or a line break in it, and no record can name such a folder",
            name = format!("{text:?}")
        ));
    }
    Ok(tidy(&resolved_as_far(&workspace.join(named))))
}

/// `to` as the person's list and the project's link name it; `None` for the default folder, which
/// needs neither.
fn list_name<'a>(workspace: &Path, to: &'a Path) -> Option<&'a Path> {
    (to != workspace.join(STATE_FOLDER)).then_some(to)
}

/// The folder the project's records are in: the one in use, the one a move that was cut short left
/// them in, or, for a change that does not touch them, the one chosen for them.
fn standing(site: &Site, workspace: &Path, way: Way) -> Result<PathBuf, String> {
    let error = match choice(workspace) {
        Ok(choice) => return Ok(choice.records),
        Err(error) => error,
    };
    match error {
        WorkspaceError::Gone {
            records,
            left: Some(left),
            ..
        } if Underway::read(&site.kept_in(left.clone())).is_some_and(|n| n.to == records) => {
            Ok(left)
        }
        error if way == Way::Move => Err(error.to_string()),
        WorkspaceError::Gone { records, .. } => Ok(records),
        _ => Ok(workspace.join(STATE_FOLDER)),
    }
}

/// What changing the records folder of `site` to `to` does, the way `way` says.
///
/// # Errors
/// Why it cannot be done; nothing is changed.
pub fn plan(site: &Site, way: Way, to: &Path) -> Result<Planned, Said> {
    let workspace = workspace_of(site).map_err(|why| unchecked(&why))?;
    let to = placed(&workspace, to)?;
    let from = standing(site, &workspace, way).map_err(|why| unchecked(&why))?;
    let old = site.kept_in(from.clone());
    if way == Way::Move && from == to {
        return finishing(&old, from, to);
    }
    // Records that were moved by hand hold their shifts in the new place.
    let new = (way == Way::Use).then(|| site.kept_in(to.clone()));
    if let Some(why) = std::iter::once(&old).chain(&new).find_map(refusal::at_work) {
        return Err(why);
    }
    if way == Way::Move {
        movable(&from)?;
    }
    refusal::place(&workspace, way, &from, &to)?;
    let in_git = InGit::of(&workspace, way, &from, &to)?;
    let mut lines = match way {
        Way::Move => move_lines(&from, &to).map_err(|why| unchecked(&why))?,
        Way::Fresh => fresh_lines(&from, &to),
        Way::Use => use_lines(&from, &to),
    };
    lines.extend(in_git.line(&to));
    lines.extend(link_line(&workspace, &to));
    if from != to && from.holds_folder() {
        lines.extend(repair::schedules(&from));
    }
    Ok(Planned { from, to, lines })
}

/// The plan of a move into the folder in use: the rest of one that was cut short.
fn finishing(site: &Site, from: PathBuf, to: PathBuf) -> Result<Planned, Said> {
    let Some(before) = unfinished(site) else {
        return Err(said!(
            "recordsAlreadyThere",
            "the records are in {folder} already",
            folder = shown(&to)
        ));
    };
    if let Some(why) = refusal::at_work(site) {
        return Err(why);
    }
    let line = format!(
        "The move from {} is finished: what still names that place is written for {}.",
        shown(&before),
        shown(&to)
    );
    Ok(Planned {
        from,
        to,
        lines: vec![line],
    })
}

/// Whether the records in `from` can be moved.
fn movable(from: &Path) -> Result<(), Said> {
    let place = shown(from);
    match kind_of(from) {
        StateKind::Current => {}
        StateKind::Absent => {
            return Err(said!(
                "recordsNotThere",
                "{folder} is not there, so there is nothing to move",
                folder = place
            ))
        }
        StateKind::Legacy => {
            return Err(said!(
            "recordsOlder",
            "the records in {folder} are of an earlier layout: run ns migrate-state --apply first",
            folder = place
        ))
        }
        kind @ StateKind::Future => {
            return Err(said!("recordsNewer", "{why}", why = refuse_message(kind)))
        }
        kind @ StateKind::Malformed => {
            return Err(said!(
                "recordsUnreadable",
                "{why}",
                why = refuse_message(kind)
            ))
        }
    }
    if !is_plain_folder(from) {
        return Err(said!(
            "recordsFolderIsLink",
            "{folder} is a link to the folder that holds the records, and only that folder can be moved",
            folder = place
        ));
    }
    let found = repair::checkouts(from, from).map_err(|why| unchecked(&why))?;
    found
        .iter()
        .find(|checkout| checkout.holds_submodules())
        .map_or(Ok(()), |checkout| {
            Err(said!(
                "recordsSubmodules",
                "the worktree {worktree} holds Git submodules, and Git cannot move such a worktree: remove it first, with ns release-worktrees or git worktree remove",
                worktree = shown(&checkout.at)
            ))
        })
}

fn move_lines(from: &Path, to: &Path) -> Result<Vec<String>, String> {
    let mut lines = vec![
        format!(
            "The whole folder {} moves to {}, and nothing stays behind.",
            shown(from),
            shown(to)
        ),
        "The records and links that name the folder are written for its new place.".to_owned(),
    ];
    let worktrees = repair::checkouts(from, from)?.len();
    if worktrees > 0 {
        lines.push(format!(
            "Git is told the new place of {} in it.",
            counted(worktrees, "worktree")
        ));
    }
    Ok(lines)
}

/// That the folder before stays, when it holds records.
fn kept_line(from: &Path, to: &Path) -> Option<String> {
    (from != to && holds_records(from)).then(|| {
        let from = shown(from);
        format!("{from} stays as it is, and ns records-folder use \"{from}\" brings it back.")
    })
}

fn fresh_lines(from: &Path, to: &Path) -> Vec<String> {
    let new = format!(
        "A new storage location is set up at {}, as for a new project: it has no plan, no shift and no settings of the one before.",
        shown(to)
    );
    std::iter::once(new).chain(kept_line(from, to)).collect()
}

fn use_lines(from: &Path, to: &Path) -> Vec<String> {
    let used = format!("The project uses the records in {}.", shown(to));
    std::iter::once(used).chain(kept_line(from, to)).collect()
}

/// That the link Git tracks names another folder than `to`, when it does.
fn link_line(workspace: &Path, to: &Path) -> Option<String> {
    let named = link_target(workspace).filter(|named| named != to)?;
    if !git::tracks(&workspace.join(LINK_FILE)) {
        return None;
    }
    Some(if list_name(workspace, to).is_none() {
        format!("The project's own link, {LINK_FILE}, is in Git. It is written to name this folder, for you to commit.")
    } else {
        format!(
            "The project's own link, {LINK_FILE}, is in Git and names {}. It stays so unless you share the link; your project list comes before it.",
            shown(&named)
        )
    })
}

/// What Git makes of a records folder, and what is to be done so it makes the same of the one that
/// takes its place.
enum InGit {
    /// Nothing has to be done.
    Same,
    /// Git does not see the records, and would see them in the new place without this rule.
    Hide { top: PathBuf, rule: String },
    /// Others get the records through Git, and will from the new place.
    Shared,
    /// Others get the records through Git, and cannot from the new place.
    Leaves { top: PathBuf },
}

impl InGit {
    fn of(workspace: &Path, way: Way, from: &Path, to: &Path) -> Result<Self, Said> {
        if from == to {
            return Ok(Self::Same);
        }
        let was = Repo::enclosing(workspace, from.to_path_buf());
        let now = Repo::enclosing(workspace, to.to_path_buf());
        let sees = |repo: &Repo| repo.sees_state().map_err(|why| unchecked(&why));
        if !sees(&was)? {
            let hide = sees(&now)? && !now.shared();
            return Ok(if hide {
                Self::Hide {
                    rule: now.hiding_rule(),
                    top: now.top,
                }
            } else {
                Self::Same
            });
        }
        if way == Way::Use || !was.shared() {
            return Ok(Self::Same);
        }
        if !now.holds_state() || now.top != was.top {
            return Ok(Self::Leaves { top: was.top });
        }
        if sees(&now)? {
            return Ok(Self::Shared);
        }
        Err(said!(
            "recordsIgnoredByGit",
            "others get these records through Git, and Git ignores {folder}: take it out of the ignore rules first, or choose another name",
            folder = shown(to)
        ))
    }

    /// What it means for the person, when it means something.
    fn line(&self, to: &Path) -> Option<String> {
        match self {
            Self::Same => None,
            Self::Hide { .. } => Some(
                "Git does not see the records now, and does not see the new folder either.".to_owned(),
            ),
            Self::Shared => Some(
                "The records are shared through Git, and stay shared: the change is there for you to commit.".to_owned(),
            ),
            Self::Leaves { top } => Some(format!(
                "The records are shared through Git now. {} is outside the repository {}, so others get no more of them from it.",
                shown(to),
                shown(top)
            )),
        }
    }

    /// Keep the new place out of Git, when that is what it takes.
    fn hide(&self) -> Result<(), String> {
        match self {
            Self::Hide { top, rule } => hide_from_git(top, rule).map_err(|e| unhidden(top, &e)),
            Self::Same | Self::Shared | Self::Leaves { .. } => Ok(()),
        }
    }

    /// Take [`hide`](Self::hide) back.
    fn undo(&self) -> Result<(), String> {
        match self {
            Self::Hide { top, rule } => show_to_git(top, rule).map_err(|e| unhidden(top, &e)),
            Self::Same | Self::Shared | Self::Leaves { .. } => Ok(()),
        }
    }
}

fn unhidden(top: &Path, e: &io::Error) -> String {
    format!(
        "the ignore rules of this copy of {} cannot be written: {e}",
        shown(top)
    )
}

/// What chose the records folder before a change, to put back when the change cannot be made.
struct Before {
    listed: Option<PathBuf>,
    link: Option<Vec<u8>>,
}

impl Before {
    /// # Errors
    /// The project's link cannot be read, so it could not be put back.
    fn of(workspace: &Path) -> Result<Self, String> {
        let link = match fs::read(workspace.join(LINK_FILE)) {
            Ok(text) => Some(text),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("{LINK_FILE} cannot be read: {e}")),
        };
        Ok(Self {
            listed: records_of(workspace),
            link,
        })
    }

    /// Choose `from` the way it was chosen before.
    fn restore(&self, workspace: &Path, from: &Path) -> Result<(), String> {
        self.link_again(workspace).map_err(|e| unlinked(&e))?;
        // Naming the folder itself first takes it off the earlier ones the list keeps.
        keep_records(workspace, Some(from), None)?;
        keep_records(workspace, self.listed.as_deref(), None)
    }

    fn link_again(&self, workspace: &Path) -> io::Result<()> {
        let file = workspace.join(LINK_FILE);
        let Some(text) = &self.link else {
            return write::drop_path(&file);
        };
        write::replace_bytes(&file, text)?;
        if is_absolute(&String::from_utf8_lossy(text)) && !git::tracks(&file) {
            hide_from_git(workspace, LINK_FILE)?;
        }
        Ok(())
    }
}

fn unlinked(e: &io::Error) -> String {
    format!("{LINK_FILE} cannot be written: {e}")
}

/// Make `to` the records folder of `workspace`, in the person's list and in the project's link.
/// `left` is the folder the records are in until now, kept as one to go back to.
fn choose(
    workspace: &Path,
    to: &Path,
    left: Option<&Path>,
    share_link: bool,
) -> Result<(), String> {
    let named = list_name(workspace, to);
    keep_records(workspace, named, left)?;
    link_records(workspace, named, share_link).map_err(|e| unlinked(&e))
}

/// The person's own folder for what a change of a project's records folder keeps while it is made:
/// the journal of a copy to another disk, and the lock beside it.
fn desk(workspace: &Path) -> Result<PathBuf, String> {
    let own = crate::installed::core_release::user_data()
        .ok_or("no home folder is set to keep the change in while it is made")?;
    let id = nightshift_domain::project::id(&workspace.display().to_string());
    Ok(own.join("moves").join(id))
}

/// Keep every other change of the project's records folder out while this one is made.
fn alone(desk: &Path) -> Result<PidLock, String> {
    PidLock::acquire_for_long(&desk.with_extension("lock"), 1).ok_or_else(|| {
        "the storage location of this project is being changed by another command".to_owned()
    })
}

/// Make the change `planned`, which [`plan`] answered for `way`, and say what was done. With
/// `share_link` the project's link names the new place for everyone, and is left to be committed.
///
/// # Errors
/// Something stands in the way by now, or a step failed. A change that could not be made leaves
/// everything as it was; one that was made in part says what is left, and the same change finishes
/// it.
pub fn carry_out(
    site: &Site,
    way: Way,
    planned: &Planned,
    share_link: bool,
) -> Result<Vec<String>, String> {
    let workspace = workspace_of(site)?;
    let desk = desk(&workspace)?;
    let _alone = alone(&desk)?;
    let now = plan(site, way, &planned.to)?;
    if now.from != planned.from {
        return Err(format!(
            "the records are in {} by now; look at what the change does again",
            shown(&now.from)
        ));
    }
    let change = Change {
        site,
        workspace: &workspace,
        from: &now.from,
        to: &now.to,
        share_link,
    };
    match way {
        Way::Move => change.relocate(&desk),
        Way::Fresh => change.begin_anew(),
        Way::Use => change.take_into_use(),
    }
}

/// Make `to` the records folder of a project that has no records yet, for Setup to fill, and say
/// what was done; nothing when the project has its records there already.
///
/// # Errors
/// The project has its records elsewhere, or `to` cannot be its records folder.
pub fn begin(site: &Site, to: &Path) -> Result<Vec<String>, String> {
    let workspace = workspace_of(site)?;
    let to = placed(&workspace, to)?;
    if let Some(records) = kept(&workspace) {
        if records == to {
            return Ok(Vec::new());
        }
        return Err(format!(
            "this project keeps its records in {}. Move them with ns records-folder move \"{to}\", or begin with new ones with ns records-folder fresh \"{to}\"",
            shown(&records),
            to = shown(&to)
        ));
    }
    let _alone = alone(&desk(&workspace)?)?;
    let planned = plan(site, Way::Fresh, &to)?;
    let change = Change {
        site,
        workspace: &workspace,
        from: &planned.from,
        to: &planned.to,
        share_link: false,
    };
    let in_git = change.make()?;
    let made = format!("Made the storage location {}.", shown(&to));
    Ok(std::iter::once(made)
        .chain(change.meaning(&in_git))
        .collect())
}

/// The folder that holds the records the project has; `None` while it has none.
fn kept(workspace: &Path) -> Option<PathBuf> {
    match choice(workspace) {
        Ok(now) => Some(now.records).filter(|records| kind_of(records) != StateKind::Absent),
        Err(WorkspaceError::Gone { left, .. }) => left,
        Err(_) => Some(workspace.join(STATE_FOLDER)).filter(|records| holds_records(records)),
    }
}

/// One change of a project's records folder.
struct Change<'a> {
    site: &'a Site,
    workspace: &'a Path,
    from: &'a Path,
    to: &'a Path,
    share_link: bool,
}

impl Change<'_> {
    /// Move the whole folder, or finish the move that brought it to the folder in use.
    fn relocate(&self, desk: &Path) -> Result<Vec<String>, String> {
        settled(desk)?;
        let mut lines = Vec::new();
        if self.from != self.to {
            lines.extend(self.rename(desk)?);
        }
        let site = self.reopened()?;
        let Some(was) = unfinished(&site) else {
            return Err(format!(
                "the records are in {} already",
                shown(site.state().root())
            ));
        };
        lines.extend(repaired(&site, &was)?);
        lines.extend(repair::schedules(&was));
        Ok(lines)
    }

    /// The project with the records folder it has now.
    fn reopened(&self) -> Result<Site, String> {
        Site::open(self.workspace, None).map_err(|e| e.to_string())
    }

    /// Choose the new place and put the folder there. When it cannot be put there, everything is as
    /// it was.
    fn rename(&self, desk: &Path) -> Result<Vec<String>, String> {
        let old = self.site.kept_in(self.from.to_path_buf());
        if let Some(earlier) = unfinished(&old) {
            repaired(&old, &earlier)?;
        }
        if let Some(moves) = old.path("moves") {
            settled(&moves)?;
        }
        let in_git = InGit::of(self.workspace, Way::Move, self.from, self.to)?;
        let before = Before::of(self.workspace)?;
        let in_use = choice(self.workspace).is_ok();
        let note = Underway {
            from: self.from.to_path_buf(),
            to: self.to.to_path_buf(),
        };
        let moved = note
            .write(&old)
            .and_then(|()| in_git.hide())
            .and_then(|()| choose(self.workspace, self.to, Some(self.from), self.share_link))
            .and_then(|()| {
                folder_move::move_whole(self.from, self.to, desk)
                    .map_err(|e| format!("{} was not moved: {e}", shown(self.from)))
            });
        if let Err(why) = moved {
            let back = settled(desk).and_then(|()| {
                if self.arrived() {
                    return Ok(());
                }
                if in_use {
                    before.restore(self.workspace, self.from)?;
                } else {
                    // An earlier try was cut short once it had chosen the new place.
                    choose(self.workspace, self.from, None, false)?;
                }
                in_git.undo()?;
                Underway::forget(&old)
            });
            return Err(self.not_moved(&why, back));
        }
        let mut lines = vec![format!(
            "Moved the records from {} to {}.",
            shown(self.from),
            shown(self.to)
        )];
        lines.extend(self.meaning(&in_git));
        Ok(lines)
    }

    /// Whether the new place holds the whole records, which the note of the move that came with
    /// them says: a complete copy on another disk stays the one in use.
    fn arrived(&self) -> bool {
        unfinished(&self.site.kept_in(self.to.to_path_buf())).is_some()
    }

    /// How a move that failed with `why` left the records, once `back` tried to put everything
    /// back.
    fn not_moved(&self, why: &str, back: Result<(), String>) -> String {
        if self.arrived() {
            return format!(
                "{why}. The records are in {} and are used from there; run the same command again to finish the move",
                shown(self.to)
            );
        }
        match back {
            Ok(()) => format!("{why}. The records are where they were, and nothing was changed"),
            Err(left) => format!(
                "{why}. The records are still in {}, and choosing that folder again failed: {left}",
                shown(self.from)
            ),
        }
    }

    /// Set a new folder up as for a new project, and use it from now on.
    fn begin_anew(&self) -> Result<Vec<String>, String> {
        let in_git = self.make()?;
        let old = self.site.kept_in(self.from.to_path_buf());
        furnish(&self.reopened()?, &old, matches!(in_git, InGit::Shared)).map_err(|why| {
            format!(
                "{} is the storage location now, and setting it up is not finished: {why}. Run ns setup-project to finish it",
                shown(self.to)
            )
        })?;
        let mut lines = vec![format!(
            "Set up a new storage location at {}.",
            shown(self.to)
        )];
        lines.extend(self.around(&in_git));
        Ok(lines)
    }

    /// Make the new folder with nothing in it, and choose it. When that fails, everything is as it
    /// was.
    fn make(&self) -> Result<InGit, String> {
        let in_git = InGit::of(self.workspace, Way::Fresh, self.from, self.to)?;
        let before = Before::of(self.workspace)?;
        let was_there = self.to.holds_folder();
        let made = make_records_folder(self.to)
            .map_err(|e| format!("{} cannot be made: {e}", shown(self.to)))
            .and_then(|()| self.choose(&in_git));
        let Err(why) = made else {
            return Ok(in_git);
        };
        let back = unmake(self.to, was_there)
            .map_err(|e| format!("{} cannot be removed: {e}", shown(self.to)))
            .and_then(|()| self.undo(&before, &in_git));
        Err(unchanged(&why, back))
    }

    /// Use the records that are in the new place already.
    fn take_into_use(&self) -> Result<Vec<String>, String> {
        let by_hand = self.moved_by_hand();
        let in_git = InGit::of(self.workspace, Way::Use, self.from, self.to)?;
        let before = Before::of(self.workspace)?;
        self.choose(&in_git)
            .map_err(|why| unchanged(&why, self.undo(&before, &in_git)))?;
        let site = self.reopened()?;
        let mut lines = vec![format!(
            "The project uses the records in {}.",
            shown(self.to)
        )];
        lines.extend(self.around(&in_git));
        match unfinished(&site).or_else(|| by_hand.then(|| self.from.to_path_buf())) {
            Some(was) => lines.extend(repaired(&site, &was)?),
            // A move that never came to pass leaves its note behind.
            None => Underway::forget(&site)?,
        }
        Ok(lines)
    }

    /// Choose the new place, unless it is the one in use and the project's link stays as it is.
    fn choose(&self, in_git: &InGit) -> Result<(), String> {
        in_git.hide()?;
        let chosen = choice(self.workspace).is_ok_and(|now| now.records == self.to);
        if chosen && !self.share_link {
            return Ok(());
        }
        choose(self.workspace, self.to, self.left(), self.share_link)
    }

    fn undo(&self, before: &Before, in_git: &InGit) -> Result<(), String> {
        before.restore(self.workspace, self.from)?;
        in_git.undo()
    }

    /// The folder the change leaves, when it holds records to go back to.
    fn left(&self) -> Option<&Path> {
        Some(self.from).filter(|from| *from != self.to && holds_records(from))
    }

    /// Whether the records in the new place are those of the folder in use until now, which is
    /// gone: the person moved it, so what depends on its place still names the earlier one.
    fn moved_by_hand(&self) -> bool {
        self.from != self.to
            && !self.from.is_named()
            && kind_of(self.to) == StateKind::Current
            && !records_before(self.workspace)
                .iter()
                .any(|folder| folder == self.to)
    }

    /// What the change means for the folder it leaves, for Git, for the link and for the schedules.
    fn around(&self, in_git: &InGit) -> Vec<String> {
        kept_line(self.from, self.to)
            .into_iter()
            .chain(self.meaning(in_git))
            .chain(self.left().map_or_default(repair::schedules))
            .collect()
    }

    /// What the change means for Git and for the project's link.
    fn meaning(&self, in_git: &InGit) -> Vec<String> {
        let shared = self.share_link.then(|| {
            format!("{LINK_FILE} names the folder for everyone who has the project: it is there for you to commit.")
        });
        in_git
            .line(self.to)
            .into_iter()
            .chain(shared.or_else(|| link_line(self.workspace, self.to)))
            .collect()
    }
}

/// A change that failed with `why`, once `back` tried to put everything back.
fn unchanged(why: &str, back: Result<(), String>) -> String {
    match back {
        Ok(()) => format!("{why}. Nothing was changed"),
        Err(left) => format!("{why}. Putting everything back failed: {left}"),
    }
}

/// Take the new records folder `folder` away again, or only its marker when the folder was there.
fn unmake(folder: &Path, was_there: bool) -> io::Result<()> {
    write::drop_path(&folder.join(STATE_VERSION_FILE))?;
    if was_there {
        return Ok(());
    }
    match fs::remove_dir(folder) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Finish or take back every move that `journals` says was cut short.
fn settled(journals: &Path) -> Result<(), String> {
    let found = folder_move::recover(journals)
        .map_err(|e| format!("a move that was cut short cannot be settled: {e}"))?;
    found.into_iter().try_for_each(|one| match one {
        Recovered::Finished(_) | Recovered::RolledBack(_) => Ok(()),
        Recovered::Conflict { from, to } => Err(format!(
            "a move from {} to {} was cut short, and the two differ: keep the one you need, and take the other away",
            shown(&from),
            shown(&to)
        )),
    })
}

/// Write everything that depends on the place of the records of `site` for where they are, and drop
/// the note of the move from `was` once that is done.
fn repaired(site: &Site, was: &Path) -> Result<Vec<String>, String> {
    let workspace = site.workspace();
    // Naming the folder again lets go of an earlier one that is gone.
    keep_records(workspace, records_of(workspace).as_deref(), None)?;
    let done = repair::all(site, was);
    if !done.wrong.is_empty() {
        return Err(format!(
            "the records are in {}, and something still depends on the earlier place. Run the same command again once it is put right:\n{}",
            shown(site.state().root()),
            done.wrong.join("\n")
        ));
    }
    Underway::forget(site)?;
    let mut lines = Vec::new();
    if done.records > 0 {
        lines.push(format!(
            "Wrote the new place into {}.",
            counted(done.records, "record")
        ));
    }
    if done.worktrees > 0 {
        lines.push(format!(
            "Told Git the new place of {}.",
            counted(done.worktrees, "worktree")
        ));
    }
    if !done.settings.is_empty() {
        lines.push(format!(
            "These settings are yours to change, and still name a path in {}: {}.",
            shown(was),
            done.settings.join(", ")
        ));
    }
    Ok(lines)
}

/// Fill the new records folder of `site` as Setup does: the drafting table, the rules from the
/// shipped template, and what the project works on as `old` has it. What others get through Git is
/// chosen as in `old` while they get it from both.
fn furnish(site: &Site, old: &Site, shared: bool) -> Result<(), String> {
    scaffold::scaffold(site, &["drafting-table".to_owned()]).map_err(|(_, why)| why)?;
    scaffold::rules(site)?;
    let git_files: &[&str] = if shared {
        &["gitignore", "gitattributes"]
    } else {
        &[]
    };
    for key in ["work-mode", "work-target"].iter().chain(git_files) {
        let (Some(from), Some(to)) = (old.path(key), site.path(key)) else {
            continue;
        };
        if !from.holds_file() || to.is_there() {
            continue;
        }
        to.parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| write::copy(&from, &to))
            .map_err(|e| format!("{} cannot be written: {e}", shown(&to)))?;
    }
    crate::project::projects::remember(site.workspace())
}
