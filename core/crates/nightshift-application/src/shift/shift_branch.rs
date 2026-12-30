//! How a shift's branch gets its name: the one the owner gave, or the Coordinator's, which it gives
//! before the first commit. Until then the branch has the shift's own default name, so a shift whose
//! Coordinator never names it works all the same.

use crate::system::fs::OnDisk as _;
use std::path::Path;

use crate::checkout::branches::Branches;
use crate::checkout::checkouts;
use crate::checkout::checkouts::Checkout;
use crate::checkout::git;
use crate::checkout::work_target::Worktree;
use crate::project::site::Site;
use crate::record::records;

/// The fields of the record of how the branch is named.
const BY: &str = "by";
const INSTRUCTION: &str = "instruction";
const NAMED: &str = "named";

const OWNER: &str = "owner";
const COORDINATOR: &str = "coordinator";

/// Who gave a shift's branch its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NamedBy {
    Person,
    Coordinator,
    /// Nobody: it has the shift's own default name.
    Default,
}

impl NamedBy {
    /// The contract's key for it.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Person => "person",
            Self::Coordinator => "coordinator",
            Self::Default => "default",
        }
    }
}

/// Who named the branch, and what the person said about naming it, from the choice's record and
/// the branch's. A shift from before the choice was kept names its branch only when a person did.
#[must_use]
pub fn named_by(choice: &Path, branch: &Path) -> (NamedBy, Option<String>) {
    let instruction = records::field(choice, INSTRUCTION).filter(|i| !i.is_empty());
    let by = match records::field(choice, BY).as_deref() {
        Some(COORDINATOR) if records::field(choice, NAMED).is_none() => NamedBy::Default,
        Some(COORDINATOR) => NamedBy::Coordinator,
        Some(_) => NamedBy::Person,
        None if branch.holds_file() => NamedBy::Person,
        None => NamedBy::Default,
    };
    (by, instruction)
}

fn of(site: &Site) -> Option<(NamedBy, Option<String>)> {
    Some(named_by(
        &site.path("branch-choice")?,
        &site.path("shift-branch")?,
    ))
}

fn keep(site: &Site, fields: &[(&str, &str)]) -> std::io::Result<()> {
    let file = site
        .path("branch-choice")
        .ok_or_else(|| std::io::Error::other("this layout keeps no choice of branch"))?;
    if let Some(dir) = file.parent() {
        crate::system::fs::create_dir_all(dir)?;
    }
    let text = fields
        .iter()
        .fold(String::new(), |out, (k, v)| out + k + "=" + v + "\n");
    crate::system::write::replace(&file, &text)
}

/// Keep that the owner named the branch.
///
/// # Errors
/// The record cannot be written.
pub fn by_owner(site: &Site) -> std::io::Result<()> {
    keep(site, &[(BY, OWNER)])
}

/// Keep that the name is the Coordinator's to give, and what the owner said about it. A branch that
/// has its name keeps it, and an empty `instruction` leaves the one already kept; false when so.
///
/// # Errors
/// The record cannot be written.
pub fn by_coordinator(site: &Site, instruction: &str) -> std::io::Result<bool> {
    let (by, kept) = of(site).unwrap_or((NamedBy::Default, None));
    if by != NamedBy::Default {
        return Ok(false);
    }
    let said = nightshift_domain::line_ends::one_line(instruction);
    let said = if said.is_empty() {
        kept.unwrap_or_default()
    } else {
        said
    };
    keep(site, &[(BY, COORDINATOR), (INSTRUCTION, &said)]).map(|()| true)
}

/// Why the branch keeps the name it has now, whoever asks: one the owner named may have been there
/// before the shift.
#[must_use]
pub fn settled(site: &Site) -> Option<String> {
    let own = checkouts::recorded(site).unwrap_or_default();
    let Some(first) = own.first() else {
        return Some("this shift works in the checkout itself, on the branch that is there".into());
    };
    let name = &first.worktree.branch;
    if matches!(of(site), Some((NamedBy::Person, _))) {
        return Some(format!("the owner named it {name}"));
    }
    if own.iter().any(|c| {
        let w = &c.worktree;
        git::head(&w.path).is_none_or(|head| head != w.base)
    }) {
        return Some(format!("there are commits on {name} already"));
    }
    let agents = site
        .selected_shift()
        .is_some_and(|shift| !crate::crew::agents::of(site, &shift).is_empty());
    agents.then(|| format!("agents work on branches made from {name} already"))
}

/// Whether the worktrees `own` are on the branch `name` already, whatever their records say: somebody
/// renamed the branch with Git, or made another from it and went on there.
#[must_use]
pub fn is_on(own: &[Checkout], name: &str) -> bool {
    let holds = |w: &Worktree, commit: &str| git::contains(&w.checkout, name, commit) == Ok(true);
    !own.is_empty()
        && own.iter().all(|c| {
            let w = &c.worktree;
            if w.branch == name {
                return true;
            }
            let all = Branches::of(&w.checkout);
            if all.find(name) != Some(name) {
                return false;
            }
            if all.find(&w.branch) == Some(&w.branch) {
                git::branch(&w.path).as_deref() == Some(name) && holds(w, &w.branch)
            } else {
                // Its folder may be gone too: the branch that has its first commit is the one named.
                holds(w, &w.base)
            }
        })
}

/// Put the name each worktree's branch has now in the shift's records, where Git renamed it since.
///
/// # Errors
/// A record cannot be read or written.
pub fn keep_up(site: &Site) -> Result<(), String> {
    let mut now = None;
    for (_, record) in checkouts::records(site) {
        let Some(w) = Worktree::read(&record)? else {
            continue;
        };
        if w.branch.is_empty() || records::field(&record, "branch").as_ref() == Some(&w.branch) {
            continue;
        }
        records::set(&record, "branch", &w.branch)
            .map_err(|e| format!("{} was not written: {e}", record.display()))?;
        now = Some(w.branch);
    }
    match now {
        Some(name) if of(site).is_some_and(|(by, _)| by == NamedBy::Person) => {
            keep_name(site, &name, NamedBy::Person)
        }
        Some(name) => keep_name(site, &name, NamedBy::Coordinator),
        None => Ok(()),
    }
}

/// Keep that the shift's worktrees are on `name`, as [`is_on`] found them.
///
/// # Errors
/// A record cannot be written.
pub fn record(site: &Site, own: &[Checkout], name: &str) -> Result<(), String> {
    for c in own {
        let file = c.worktree.record();
        records::set(file, "branch", name)
            .map_err(|e| format!("{} was not written: {e}", file.display()))?;
    }
    keep_name(site, name, NamedBy::Coordinator)
}

/// Give the branch the name `name`, which `by` chose, in each repository the shift works in, and in
/// its records. The caller has checked that each can take it.
///
/// # Errors
/// Git did not rename it, or a record cannot be written; every repository then has its old name.
pub fn rename(site: &Site, name: &str, by: NamedBy) -> Result<(), String> {
    let own = checkouts::recorded(site)?;
    let move_to = |top: &Path, from: &str, to: &str| {
        git::exchange(top, &["branch", "-m", "--", from, to], &[], |c| c == 0).map(drop)
    };
    let mut done = Vec::new();
    for c in &own {
        let w = &c.worktree;
        let renamed = move_to(&w.checkout, &w.branch, name).and_then(|()| {
            done.push(c);
            records::set(w.record(), "branch", name)
                .map_err(|e| format!("{} was not written: {e}", w.record().display()))
        });
        if let Err(why) = renamed {
            for back in done {
                let w = &back.worktree;
                if let Err(e) = move_to(&w.checkout, name, &w.branch) {
                    eprintln!("name-branch: {} is still called {name}: {e}", w.branch);
                    continue;
                }
                if let Err(e) = records::set(w.record(), "branch", &w.branch) {
                    eprintln!("name-branch: {} was not written: {e}", w.record().display());
                }
            }
            return Err(why);
        }
    }
    keep_name(site, name, by)
}

/// Keep here the branch `name` that a shift from another clone works on, which has its name.
///
/// # Errors
/// A record cannot be written.
pub fn take(site: &Site, name: &str) -> Result<(), String> {
    keep_name(site, name, NamedBy::Coordinator)
}

/// Keep with the shift that its branch is `name`, and who gave it.
fn keep_name(site: &Site, name: &str, by: NamedBy) -> Result<(), String> {
    let kept = |e: std::io::Error| format!("the name could not be kept with the shift: {e}");
    if site.path("branch-choice").is_none() || site.parent_shift().is_some() {
        // An agent's branch is named after its item, and nobody chooses it.
        return Ok(());
    }
    let said = of(site).and_then(|(_, said)| said).unwrap_or_default();
    let branch = site
        .path("shift-branch")
        .ok_or("this layout keeps no branch record")?;
    if let Some(dir) = branch.parent() {
        crate::system::fs::create_dir_all(dir).map_err(kept)?;
    }
    crate::system::write::replace(&branch, &format!("{name}\n")).map_err(kept)?;
    crate::checkout::shared_shift::keep_branch(site).map_err(kept)?;
    if by == NamedBy::Person {
        return by_owner(site).map_err(kept);
    }
    keep(
        site,
        &[(BY, COORDINATOR), (INSTRUCTION, &said), (NAMED, "yes")],
    )
    .map_err(kept)
}

/// What the Coordinator is told about the branch it has still to name; `None` when there is nothing
/// to name. `ns` is how it calls the command.
#[must_use]
pub fn ask(site: &Site, ns: &str) -> Option<String> {
    let choice = site.path("branch-choice")?;
    let (NamedBy::Default, said) = of(site)? else {
        return None;
    };
    if records::field(&choice, BY).is_none() || settled(site).is_some() {
        return None;
    }
    let now = checkouts::recorded(site)
        .ok()?
        .first()?
        .worktree
        .branch
        .clone();
    let said = said.map_or_else(String::new, |s| {
        format!(" The owner said about the name: \"{s}\".")
    });
    Some(format!(
        "Before the first commit and before starting any agent, name this shift's branch, now {now}: choose a short name from the plan that follows how this repository names its branches, and run {ns} name-branch --name <name>.{said} If it cannot be named, go on with {now}."
    ))
}
