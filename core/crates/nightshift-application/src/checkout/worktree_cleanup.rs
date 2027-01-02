//! Taking a Builder's worktrees away once nothing needs them: its item is ticked, its work reviewed
//! and merged in every repository, and nobody reads or writes there any more. The setting
//! `shift.autoRemoveMergedWorktrees` turns it off. Each worktree's own record says when it was
//! removed or why it stays, and everything is read again right before Git removes one, so a cleanup
//! that was cut short or refused is simply tried again. A merge never depends on it.

use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use nightshift_domain::agent_line;
use nightshift_domain::policy::ShiftPolicy;
use nightshift_domain::punch::{self, ItemState};
use nightshift_domain::shift_records::agent_name_parts;
use nightshift_domain::worktree_keep::{self, Choice, Keep, Pending, Place};

use crate::checkout::checkouts;
use crate::checkout::made_again;
use crate::checkout::work_target::Worktree;
use crate::checkout::worktree_contents::Occupants;
use crate::checkout::worktree_release::{
    decide, remove, uncommitted, BuilderWorktree, Decision, Outcome, Standing,
};
use crate::crew::agents;
use crate::crew::competition;
use crate::crew::integration::{self, Release};
use crate::crew::resources;
use crate::project::site::Site;
use crate::record::decisions::ParkNotice;
use crate::record::records;
use crate::rules::rules_loader::{load, Strictness};
use crate::shift::shift_log;
use crate::system::clock;
use crate::system::disk_use;
use crate::system::lock::PidLock;
use crate::system::process;

/// The setting, in the rules' `shift` block and in the record of an ended shift.
pub const SETTING: &str = "autoRemoveMergedWorktrees";

/// The fields of a worktree's record: when it was removed, why it stays, and when it was last
/// looked at, in seconds. What moves a kept one on is beside the reason.
const REMOVED: &str = "removed";
const KEPT: &str = "kept";
const NEXT: &str = "next";
/// Why it stays, by the contract's word.
const WHY: &str = "why";
const LOOKED: &str = "looked";
/// What the Coordinator decides about it, by its word.
const CHOICE: &str = "choice";
/// The files or programs that decision is about, as JSON.
const ASKS: &str = "asks";
/// What the Coordinator was last told of, as [`ASKS`] has it.
const TOLD: &str = "told";

/// How long a worktree that stayed is left before the shift looks at it again.
const AGAIN_AFTER: i64 = 300;
/// How often the cleanup's own lock is tried, a fifth of a second apart: not at all twice while
/// the shift works, since the next look comes soon, and for a minute when the shift is filed.
const ONCE: u32 = 1;
const PATIENT: u32 = 300;

/// Whether merged worktrees go by themselves: the shift's own frozen choice, else the rules', else
/// yes.
///
/// # Errors
/// The shift's policy or the rules cannot be read, so the owner's choice is not known.
pub fn enabled(site: &Site) -> Result<bool, String> {
    let policy = site
        .path("shift-policy")
        .and_then(|p| crate::system::fs::read_to_string(p).ok());
    match ShiftPolicy::read(policy.as_deref()) {
        ShiftPolicy::Ok(snapshot) => {
            let frozen = snapshot
                .document
                .get("shift")
                .and_then(|block| block.get(SETTING)?.as_bool());
            if let Some(on) = frozen {
                return Ok(on);
            }
        }
        ShiftPolicy::Malformed(_) => {
            return Err(format!("{} cannot be read", site.name("shift-policy")))
        }
        ShiftPolicy::Absent => {
            let ended = site.path("ended").and_then(|e| records::field(&e, SETTING));
            if let Some(on) = ended {
                return Ok(on != "false");
            }
        }
    }
    if !site.path("rules").is_some_and(|r| r.holds_file()) {
        return Ok(true);
    }
    let rules = load(site, Strictness::Lenient, &ParkNotice)
        .map_err(|why| format!("{}: {why}", site.name("rules")))?;
    Ok(rules.get_in("shift", SETTING).as_deref() != Some("false"))
}

/// The setting, in the rules' `disk` block, that keeps the worktree of a candidate that was not taken
/// after its shift is filed too.
const KEEPS_NOT_TAKEN: &str = "keepNotTaken";

/// Whether the project keeps the worktrees of candidates that were not taken once the shift is filed.
fn keeps_not_taken(site: &Site) -> Result<bool, String> {
    if !site.path("rules").is_some_and(|r| r.holds_file()) {
        return Ok(false);
    }
    let rules = load(site, Strictness::Lenient, &ParkNotice)
        .map_err(|why| format!("{}: {why}", site.name("rules")))?;
    Ok(rules.get_in(made_again::BLOCK, KEEPS_NOT_TAKEN).as_deref() == Some("true"))
}

/// The setting as a rule is named.
#[must_use]
pub fn rule() -> String {
    format!("shift.{SETTING}")
}

/// Why the worktree of `record` stayed when it was last looked at, by the contract's word.
#[must_use]
pub fn stayed(record: &Path) -> Option<String> {
    records::field(record, WHY).filter(|why| !why.is_empty())
}

/// The room the worktree at `path` takes, for a line that names one that stays; empty when it cannot
/// be read.
#[must_use]
pub fn room(path: &Path) -> String {
    match disk_use::of(&[path.to_path_buf()]) {
        Ok(bytes) => format!("; it takes {}", nightshift_domain::bytes::size(bytes)),
        Err(e) => {
            eprintln!("ns: the room {} takes is not known: {e}", path.display());
            String::new()
        }
    }
}

/// Whether Nightshift itself took this worktree away.
#[must_use]
pub fn removed(w: &Worktree) -> bool {
    !w.path.holds_folder() && records::field(w.record(), REMOVED).is_some()
}

/// When the cleanup looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    /// As the shift works: only at items that are ticked.
    Working,
    /// As the shift is filed: at every Builder's worktree there is.
    Filing,
    /// To say what would happen, changing nothing.
    Asked,
    /// To say what the owner could take away now, whatever the setting says.
    Offered,
    /// The owner chose this one to go, whatever the setting says.
    Chosen,
}

impl When {
    /// Whether nothing is changed.
    fn only_looks(self) -> bool {
        matches!(self, Self::Asked | Self::Offered)
    }

    /// Whether the owner decides about this worktree, and the setting does not.
    fn is_the_owners(self) -> bool {
        matches!(self, Self::Offered | Self::Chosen)
    }
}

/// What became of a worktree, or would.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fate {
    Removed,
    /// Somebody else removed it.
    Gone,
    Kept(Keep),
    Failed(String),
    /// What says whether it may go could not be read, so nothing is known of it.
    Unread(String),
}

/// One Builder's worktree that was looked at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Looked {
    pub agent: String,
    /// The repository's name in a workspace; empty for a project's only one.
    pub repository: String,
    pub path: PathBuf,
    pub branch: String,
    /// The repository's own checkout, which its worktrees are removed through.
    pub checkout: String,
    /// When it was looked at: a shift that is being filed has no command for it afterwards.
    pub when: When,
    /// The commit that was merged and the branch it is in; empty when they could not be read.
    pub commit: String,
    pub shift_branch: String,
    /// Its competition took another's work, so its own was never merged.
    pub not_taken: bool,
    pub fate: Fate,
}

impl Looked {
    /// What moves it on when it stays, with the commands to run.
    #[must_use]
    pub fn next(&self) -> Option<String> {
        let path = self.path.display().to_string();
        let parts = agent_name_parts(&self.agent);
        let at = Place {
            path: &path,
            repository: &self.checkout,
            branch: &self.branch,
            shift: parts.as_ref().map_or("", |(shift, _, _)| shift),
            item: parts.as_ref().map_or("", |(_, _, item)| item),
            filed: self.when == When::Filing,
        };
        match &self.fate {
            Fate::Removed | Fate::Gone => None,
            Fate::Kept(why) => Some(why.next(&at)),
            Fate::Failed(_) => Some(Keep::Unreadable(String::new()).next(&at)),
            Fate::Unread(_) => {
                Some("put right what could not be read, then archive or clean up again".to_owned())
            }
        }
    }

    /// Whether it is still there for a reason somebody has to look into.
    #[must_use]
    pub fn needs_attention(&self) -> bool {
        match &self.fate {
            Fate::Removed | Fate::Gone => false,
            Fate::Kept(why) => !why.passes(),
            Fate::Failed(_) | Fate::Unread(_) => true,
        }
    }
}

impl std::fmt::Display for Looked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let verb = match &self.fate {
            Fate::Removed => "removed",
            Fate::Gone => "already gone:",
            Fate::Kept(_) | Fate::Failed(_) => "kept",
            Fate::Unread(_) => "could not look at",
        };
        write!(
            f,
            "{verb} the worktree of {}",
            agent_line::words(&self.agent)
        )?;
        if !self.repository.is_empty() {
            write!(f, " in {}", self.repository)?;
        }
        write!(f, ", {}: ", self.path.display())?;
        let commit: String = self.commit.chars().take(7).collect();
        match &self.fate {
            Fate::Removed | Fate::Gone if self.not_taken => write!(
                f,
                "its competition took another one's work; its own at {commit} is on its branch {}, which stays",
                self.branch
            ),
            Fate::Removed | Fate::Gone => write!(
                f,
                "its work at {commit} is in {}, and its branch {} stays",
                self.shift_branch, self.branch
            ),
            Fate::Kept(why) => why.fmt(f),
            Fate::Failed(why) => write!(f, "it could not be removed: {why}"),
            Fate::Unread(why) => f.write_str(why),
        }?;
        self.next().map_or(Ok(()), |next| write!(f, "; {next}"))
    }
}

/// The Builders of the site's shift, candidates' included, each with whether its item is ticked.
pub(crate) fn builders(site: &Site) -> Vec<(String, bool)> {
    let shift = site.selected_shift().unwrap_or_default();
    let all = agents::of(site, &shift);
    if all.is_empty() {
        return Vec::new();
    }
    let items = punch::items(&crate::shift::punch_file::text(site));
    all.into_iter()
        .filter_map(|name| {
            let (role, _, item) = competition::role_of(&site.for_shift(&name))?;
            let ticked = items
                .iter()
                .any(|i| i.id == item && i.state == ItemState::Ticked);
            (!role.reads_only()).then_some((name, ticked))
        })
        .collect()
}

/// The worktree records of `agent` whose worktree is not known to be removed.
pub(crate) fn standing(site: &Site, agent: &str) -> Vec<(String, PathBuf)> {
    checkouts::records(&site.for_shift(agent))
        .into_iter()
        .filter(|(_, record)| {
            Worktree::read(record)
                .ok()
                .flatten()
                .is_some_and(|w| !removed(&w))
        })
        .collect()
}

/// How the worktree of `record` stands now, the owner's setting first.
fn stands(site: &Site, agent: &str, record: &Path, when: When) -> Result<Release, String> {
    let on = when.is_the_owners() || enabled(site)?;
    let mut found = integration::releases(site, agent)?
        .into_iter()
        .find(|r| r.record == record)
        .ok_or("its record names it no more")?;
    if !on {
        found.standing.pending.insert(0, Pending::SetOff);
    }
    let compared = matches!(found.standing.pending.as_slice(), [Pending::NotTaken(_)]);
    if when == When::Filing && found.settled && compared && !keeps_not_taken(site)? {
        // Nobody compares the candidates any more once the shift is filed.
        found.standing.pending.clear();
        found.standing.not_taken = true;
    }
    Ok(found)
}

/// Look at one worktree, and take it away when nothing needs it and `when` allows a change.
pub(crate) fn look(
    site: &Site,
    agent: &str,
    repository: &str,
    record: &Path,
    when: When,
) -> Looked {
    look_beside(site, agent, repository, record, when, &Occupants::default())
}

/// As [`look`], one of several looks that ask once who works in their folders.
pub(crate) fn look_beside(
    site: &Site,
    agent: &str,
    repository: &str,
    record: &Path,
    when: When,
    occupants: &Occupants,
) -> Looked {
    let field = |name| records::field(record, name).unwrap_or_default();
    let mut looked = Looked {
        agent: agent.to_owned(),
        repository: repository.to_owned(),
        path: field("path").into(),
        branch: field("branch"),
        checkout: field("checkout"),
        when,
        commit: String::new(),
        shift_branch: String::new(),
        not_taken: false,
        fate: Fate::Gone,
    };
    let found = match stands(site, agent, record, when) {
        Ok(found) => found,
        Err(why) => {
            looked.fate = Fate::Unread(why);
            return looked;
        }
    };
    let w = BuilderWorktree {
        workspace: site.workspace(),
        record,
        commit: &found.commit,
        shift_branch: &found.shift_branch,
    };
    looked.fate = match decide(&w, &found.standing, occupants) {
        Decision::AlreadyRemoved => Fate::Gone,
        // Once the shift is filed its owner removes it, and has to know first what only it holds.
        Decision::Keep(why @ (Keep::Waiting(_) | Keep::NotMerged { .. }))
            if when == When::Filing =>
        {
            Fate::Kept(uncommitted(&w).unwrap_or(why))
        }
        Decision::Keep(why) => Fate::Kept(why),
        Decision::Remove { .. } if when.only_looks() => Fate::Removed,
        // The owner's teardown may need the folder it prepared.
        Decision::Remove { .. } if resources::release(&site.for_shift(agent)).is_err() => {
            Fate::Kept(Keep::Waiting(Pending::Teardown))
        }
        Decision::Remove { .. } => {
            let now = || -> Result<Standing, String> {
                stands(site, agent, record, when).map(|r| r.standing)
            };
            match remove(&w, &now).outcome {
                Outcome::Removed => Fate::Removed,
                Outcome::AlreadyRemoved => Fate::Gone,
                Outcome::Kept(why) => Fate::Kept(why),
                Outcome::Failed(why) => Fate::Failed(why),
            }
        }
    };
    looked.not_taken = found.standing.not_taken;
    looked.commit = found.commit;
    looked.shift_branch = found.shift_branch;
    looked
}

/// Write what came of `looked` into its worktree's record; `why` says why it stays, and is empty for
/// one that went.
fn keep(record: &Path, looked: &Looked, why: &str) -> std::io::Result<()> {
    let (key, choice) = match &looked.fate {
        Fate::Kept(why) => (why.key(), why.choice()),
        _ => ("", None),
    };
    let asks = match &looked.fate {
        Fate::Kept(why) if choice.is_some() => serde_json::to_string(&why.asks())?,
        _ => String::new(),
    };
    let next = looked.next().unwrap_or_default();
    let at = clock::epoch_now().to_string();
    let now = clock::local_now(clock::Precision::Second);
    let mut fields = vec![
        (KEPT, why),
        (NEXT, next.as_str()),
        (WHY, key),
        (CHOICE, choice.map_or("", Choice::word)),
        (ASKS, asks.as_str()),
        (LOOKED, at.as_str()),
    ];
    if why.is_empty() {
        fields.push((REMOVED, now.as_str()));
    }
    records::set_each(record, &fields)
}

/// Whether two reasons to stay are one: a program that was started again has another number.
fn alike(one: &str, other: &str) -> bool {
    one == other
        || one.starts_with(worktree_keep::OCCUPIED)
            && worktree_keep::unnumbered(one) == worktree_keep::unnumbered(other)
}

/// What the Coordinator has to decide about a worktree and was not told of.
pub(crate) struct Untold {
    pub choice: Choice,
    /// Why the worktree stays, in words.
    pub why: String,
    /// What [`told`] notes once it is said.
    pub asks: String,
}

/// What the Coordinator has to decide about the worktree of `record`; `None` when there is nothing
/// to decide, or it was told of each file or program in it already.
pub(crate) fn untold(record: &Path) -> Option<Untold> {
    let choice = Choice::from_word(&records::field(record, CHOICE)?)?;
    let why = records::field(record, KEPT)?;
    let asks = records::field(record, ASKS).unwrap_or_default();
    let told = records::field(record, TOLD).unwrap_or_default();
    let list = |text: &str| serde_json::from_str::<Vec<String>>(text).ok();
    let known = match (list(&asks), list(&told)) {
        (Some(asks), Some(told)) => !worktree_keep::asks_anew(&asks, &told),
        // A record of an earlier release has the reason in words.
        _ => alike(&told, &why),
    };
    (!known).then(|| Untold {
        choice,
        asks: if asks.is_empty() { why.clone() } else { asks },
        why,
    })
}

/// Note that the Coordinator was told what the worktree of `record` `asks`.
pub(crate) fn told(record: &Path, asks: &str) -> std::io::Result<()> {
    records::set(record, TOLD, asks)
}

/// Keep what came of `looked` in its worktree's record, and say it in the shift log when it is
/// news: a worktree that went, or one that stays for a reason that does not pass by itself.
pub(crate) fn note(site: &Site, record: &Path, looked: &Looked) {
    if matches!(looked.fate, Fate::Unread(_)) {
        // Nothing is known of the worktree, so its record says no more than that it was looked at.
        if let Err(e) = records::set(record, LOOKED, &clock::epoch_now().to_string()) {
            eprintln!("ns: {} was not written: {e}", record.display());
        }
        return;
    }
    let why = match &looked.fate {
        Fate::Removed | Fate::Gone => String::new(),
        Fate::Kept(why) => why.to_string().replace('\n', " "),
        Fate::Failed(why) | Fate::Unread(why) => why.replace('\n', " "),
    };
    let news = !alike(&records::field(record, KEPT).unwrap_or_default(), &why);
    if let Err(e) = keep(record, looked, &why) {
        eprintln!("ns: {} was not written: {e}", record.display());
    }
    if why.is_empty() || news && looked.needs_attention() {
        shift_log::note(site, &looked.to_string());
    }
    if why.is_empty() && !looked.repository.is_empty() {
        if let Some(folder) = looked.path.parent().filter(|dir| dir.holds_folder()) {
            checkouts::clear_folder(folder);
        }
    }
}

/// What came of a cleanup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Swept {
    /// What became of each worktree looked at.
    Looked(Vec<Looked>),
    /// Another cleanup of this shift is at work, and looks at the same worktrees.
    Busy,
}

/// What a cleanup says when another one is at work.
pub const BUSY: &str = "another cleanup of this shift's worktrees is at work and sees to them";

/// Look at the Builders' worktrees of the site's shift and take away the ones nothing needs any
/// more.
///
/// # Errors
/// The layout has no place for the cleanup's lock.
pub fn sweep(site: &Site, when: When) -> Result<Swept, String> {
    let _held = if when.only_looks() {
        None
    } else {
        match lock(site, when)? {
            Some(held) => Some(held),
            None => return Ok(Swept::Busy),
        }
    };
    Ok(Swept::Looked(look_at_all(site, when)))
}

/// The cleanup's own lock; `None` while another one holds it.
pub(crate) fn lock(site: &Site, when: When) -> Result<Option<PidLock>, String> {
    let tries = if when == When::Working { ONCE } else { PATIENT };
    let lock = site
        .path("worktree-cleanup")
        .ok_or("this layout has no place for the cleanup's lock")?;
    Ok(PidLock::acquire(&lock, tries))
}

/// The Builder of the site's shift whose worktree is at `path`, the repository it is of and its
/// record.
#[must_use]
pub fn at(site: &Site, path: &Path) -> Option<(String, String, PathBuf)> {
    let held =
        |record: &PathBuf| records::field(record, "path").is_some_and(|p| Path::new(&p) == path);
    of_builders(site)
        .into_iter()
        .find(|(_, _, record)| held(record))
}

/// Take away the worktree at `path` of the site's shift, which the owner chose; `None` when no
/// Builder of the shift has it.
///
/// # Errors
/// Another cleanup of the shift holds its lock too long.
pub fn take_one(site: &Site, path: &Path) -> Result<Option<Looked>, String> {
    let Some((agent, repository, record)) = at(site, path) else {
        return Ok(None);
    };
    let _held = lock(site, When::Chosen)?.ok_or(BUSY)?;
    let looked = look(site, &agent, &repository, &record, When::Chosen);
    note(site, &record, &looked);
    Ok(Some(looked))
}

/// Every worktree of the site's Builders that is not known to be removed: whose it is, the repository
/// it is of and its record.
pub(crate) fn of_builders(site: &Site) -> Vec<(String, String, PathBuf)> {
    let mut out = Vec::new();
    for (agent, _) in builders(site) {
        for (repository, record) in standing(site, &agent) {
            out.push((agent.clone(), repository, record));
        }
    }
    out
}

/// What becomes of each worktree of the site's Builders that this is the time to look at.
fn look_at_all(site: &Site, when: When) -> Vec<Looked> {
    let mut out = Vec::new();
    for (agent, ticked) in builders(site) {
        if when == When::Working && !ticked {
            continue;
        }
        for (repository, record) in standing(site, &agent) {
            let looked = look(site, &agent, &repository, &record, when);
            if !when.only_looks() {
                note(site, &record, &looked);
            }
            out.push(looked);
        }
    }
    out
}

/// Start a cleanup beside the work when a ticked item still has a worktree that was not looked at
/// lately, or with `last` one that stands at all. It runs on its own, so no hook waits for it.
pub fn start(site: &Site, last: bool) {
    if site.parent_shift().is_some() {
        return;
    }
    let now = clock::epoch_now();
    let due: Vec<PathBuf> = builders(site)
        .into_iter()
        .filter(|(_, ticked)| *ticked)
        .flat_map(|(agent, _)| standing(site, &agent))
        .map(|(_, record)| record)
        .filter(|record| {
            let looked = records::field(record, LOOKED).and_then(|t| t.parse::<i64>().ok());
            last || looked.is_none_or(|at| now - at >= AGAIN_AFTER)
        })
        .collect();
    if due.is_empty() || enabled(site) != Ok(true) {
        return;
    }
    // Noted first, so the next call does not start another.
    for record in &due {
        if let Err(e) = records::set(record, LOOKED, &now.to_string()) {
            eprintln!("ns: {} was not written: {e}", record.display());
            return;
        }
    }
    let Ok(exe) = crate::system::env::current_exe() else {
        return;
    };
    let argv = [
        exe.display().to_string(),
        VERB.to_owned(),
        "--project".to_owned(),
        site.workspace().display().to_string(),
        "--shift".to_owned(),
        site.selected_shift().unwrap_or_default(),
    ];
    if let Err(e) = process::detach(site.workspace(), None, &argv, &[]) {
        eprintln!("ns: the cleanup of merged worktrees was not started: {e}");
    }
}

/// The command that cleans up.
pub const VERB: &str = "release-worktrees";

/// One line for each worktree of `agent` that was removed or looked at and kept.
#[must_use]
pub fn lines(site: &Site, agent: &str) -> Vec<String> {
    checkouts::records(&site.for_shift(agent))
        .into_iter()
        .filter_map(|(repository, record)| {
            let field = |name| records::field(&record, name);
            let who = agent_line::words(agent);
            let place = if repository.is_empty() {
                who
            } else {
                format!("{who} in {repository}")
            };
            let there = field("path").is_some_and(|p| Path::new(&p).holds_folder());
            if let (false, Some(at)) = (there, field(REMOVED)) {
                let branch = field("branch").unwrap_or_default();
                return Some(format!("{place}: removed {at}, branch {branch} stays"));
            }
            let path = field("path").unwrap_or_default();
            let next = field(NEXT).map_or_else(String::new, |next| format!("; {next}"));
            Some(format!("{place}: kept, {}: {path}{next}", field(KEPT)?))
        })
        .collect()
}
