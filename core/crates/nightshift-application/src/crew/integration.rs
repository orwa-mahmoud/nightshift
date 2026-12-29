//! How far each Builder's work has come into the shift, repository by repository: what waits to
//! be merged, whether a review read exactly what is there now, and what still keeps a worktree.
//! All of it is read from Git and the records each time, so a merge made by hand counts the same.

mod reading;
mod release;

use crate::checkout::git::asked;
use crate::system::fs::OnDisk as _;
use std::collections::HashSet;
use std::fmt::Write as _;
use std::path::PathBuf;

use nightshift_domain::agent_line;
use nightshift_domain::builder_commits::Graph;
use nightshift_domain::morning_read::gate_commands;
use nightshift_domain::observed::Outcome;
use nightshift_domain::reading::Revision;
use nightshift_domain::shift_choices::gate_runs;

use crate::checkout::checkouts;
use crate::checkout::checkouts::Checkout;
use crate::checkout::git;
use crate::checkout::revision;
use crate::checkout::work_target::Worktree;
use crate::checkout::worktree_release;
use crate::checkout::worktree_release::Into;
use crate::crew::own_work;
use crate::crew::own_work::Side;
use crate::crew::review_rounds;
use crate::project::site::Site;
use crate::record::records;
use crate::shift::events;
use release::{outcome, Candidacy};

pub use reading::{
    is_same_work, open_findings, own_reviewed, receipt_base, reviewed, unread_findings,
    OpenFinding, Reviewed, Since,
};
pub use release::{chosen, releases, using, Release};

/// The field of a worktree's record that holds the shift's commit before its work was merged.
pub const BEFORE: &str = "before";

/// The field that holds the commit of a Builder merged without the review the plan asks for.
pub const UNREVIEWED: &str = "unreviewed";

/// One Builder's work in one repository.
#[derive(Debug, Clone)]
pub struct Part {
    /// The repository's name in a workspace; empty for a project's only one.
    pub repository: String,
    /// The Builder's worktree, its branch, and the commit it began at.
    pub path: PathBuf,
    pub branch: String,
    pub base: String,
    /// The shift's own checkout it is merged into, and the branch there.
    pub into: PathBuf,
    pub into_branch: String,
    /// Where Git is asked about both: that checkout, or the repository once it is gone.
    pub history: PathBuf,
    /// What the worktree holds now, or the branch when the worktree is gone.
    pub now: Revision,
    /// The commits the Builder made on its branch, merges left out.
    pub built: HashSet<String>,
    /// The commits it made that its branch does not hold.
    pub sides: Vec<Side>,
    /// Files in its worktree that Git ignores and that may exist nowhere else, as far as names
    /// tell; [`Part::look_through`] reads the folders too.
    pub private: Vec<String>,
    /// Whether the worktree stands on another commit than its branch's last one.
    pub elsewhere: bool,
    /// Whether the worktree holds changes that are not committed.
    pub dirty: bool,
    /// The Git command begun in the worktree and not finished.
    pub unfinished: Option<&'static str>,
    /// Why the worktree, which Git still lists, cannot be reached, so what it holds is not known.
    pub unreachable: Option<String>,
    /// Whether every commit is in the shift's branch.
    pub merged: bool,
    /// The worktree's record.
    pub record: PathBuf,
}

impl Part {
    /// Whether the Builder made anything here, committed or not.
    #[must_use]
    pub fn holds_work(&self) -> bool {
        !self.built.is_empty() || self.waits()
    }

    /// The commits that have to come onto its branch before its work can be merged.
    pub fn stray(&self) -> impl Iterator<Item = &Side> {
        self.sides.iter().filter(|s| !s.taken_back)
    }

    /// Whether something of it is still to be merged. A worktree that cannot be reached may hold
    /// edits, and they are all there is of a Builder that committed nothing.
    #[must_use]
    pub fn waits(&self) -> bool {
        self.dirty
            || !self.merged
            || self.unfinished.is_some()
            || self.unreachable.is_some() && self.built.is_empty()
            || self.stray().next().is_some()
    }

    /// Read the folders with the name of build output too, for files somebody keeps there.
    ///
    /// # Errors
    /// A folder cannot be read.
    pub fn look_through(&mut self) -> Result<(), String> {
        if let Some(w) = Worktree::read(&self.record)?.filter(|w| w.path.holds_folder()) {
            self.private = worktree_release::private_files(&w, Into::Files)?;
        }
        Ok(())
    }

    /// `name`, or `the work` in a project with one repository.
    #[must_use]
    pub fn name(&self) -> &str {
        if self.repository.is_empty() {
            "the work"
        } else {
            &self.repository
        }
    }
}

/// The work of the Builder `agent` in each of its repositories, beside the checkouts of `site`'s
/// shift.
///
/// # Errors
/// A record or a repository cannot be read, or the shift works nowhere the Builder does.
pub fn parts(site: &Site, agent: &str) -> Result<Vec<Part>, String> {
    let ours = checkouts::worked(site)?;
    checkouts::recorded(&site.for_shift(agent))?
        .into_iter()
        .map(|own| part(&ours, own))
        .collect()
}

/// The work in one worktree of a Builder, beside the checkout of its repository in `ours`.
fn part(ours: &[Checkout], own: Checkout) -> Result<Part, String> {
    let record = own.worktree.record().to_path_buf();
    let w = own.worktree;
    let into = ours
        .iter()
        .find(|c| c.repository == own.repository)
        .ok_or_else(|| {
            format!(
                "the shift has no checkout of {} to merge into",
                own.repository
            )
        })?;
    let into = &into.worktree;
    let tip = format!("refs/heads/{}", w.branch);
    let unreachable = worktree_release::unreachable(&w);
    let there = w.path.holds_folder() && unreachable.is_none();
    let dirty = there && worktree_release::dirty(&w)?;
    // The shift's branch outlives its worktree too.
    let (checkout, head) = if into.path.holds_folder() {
        (&into.path, "HEAD".to_owned())
    } else {
        (&into.checkout, format!("refs/heads/{}", into.branch))
    };
    if let Some(why) = worktree_release::out_of_reach(checkout) {
        return Err(format!("the repository {why}"));
    }
    if !git::succeeds(checkout, &["rev-parse", "--verify", "--quiet", &tip]) {
        return Err(format!("the branch {} is gone", w.branch));
    }
    let now = if there {
        revision::of(&w.path)?
    } else {
        Revision {
            commit: asked(checkout, &["rev-parse", &tip])?,
            tree: asked(checkout, &["rev-parse", &format!("{tip}^{{tree}}")])?,
        }
    };
    let branch = asked(checkout, &["rev-parse", &tip])?;
    let head = asked(checkout, &["rev-parse", &head])?;
    let until = format!("^{}", w.base);
    let mut range = vec!["rev-list", "--parents", &head, &branch];
    if !w.base.is_empty() {
        // An older record does not say where the branch began.
        range.push(&until);
    }
    let history = asked(checkout, &range)?;
    let made = own_work::log(&w.path).made();
    Ok(Part {
        built: Graph::parse(&history).built(&head, &branch, &made),
        sides: own_work::sides(&w, Some(&head))?,
        private: if there {
            worktree_release::private_files(&w, Into::Names)?
        } else {
            Vec::new()
        },
        unfinished: if there {
            git::unfinished(&w.path)?
        } else {
            None
        },
        unreachable,
        elsewhere: now.commit != branch,
        repository: own.repository,
        into_branch: into.branch.clone(),
        into: into.path.clone(),
        now,
        dirty,
        merged: git::contains(checkout, &head, &branch)?,
        history: checkout.clone(),
        path: w.path,
        branch: w.branch,
        base: w.base,
        record,
    })
}

/// The check of the punch list that failed the last time it ran for the item `label`, in the shift
/// or by its Builder `agent`, and did not pass in the shift since.
fn failed_check(site: &Site, agent: &str, label: &str, list: &str) -> Option<String> {
    let gates = gate_commands(list);
    if gates.is_empty() {
        return None;
    }
    let shift = gate_runs(&events::read(site).events, &gates);
    let theirs = gate_runs(&events::read(&site.for_shift(agent)).events, &gates);
    gates.into_iter().find(|gate| {
        let newest = theirs
            .iter()
            .chain(shift.iter().filter(|ran| ran.item == label))
            .filter(|ran| ran.gate == *gate)
            .max_by_key(|ran| ran.at);
        newest.is_some_and(|failed| {
            failed.outcome == Outcome::Failed
                && !shift.iter().any(|ran| {
                    ran.gate == *gate && ran.at >= failed.at && ran.outcome == Outcome::Passed
                })
        })
    })
}

/// Whether the plan asks for a review of `item`: its own `Review:` line names someone, or the
/// contract's does and the item's says nothing else.
#[must_use]
pub fn needs_review(site: &Site, item: &str) -> bool {
    !review_rounds::reviewers(site, item).numbers.is_empty()
}

/// How each repository of the Builder `agent` stands, a line for each one it left something in.
#[must_use]
pub fn lines(site: &Site, agent: &str) -> Vec<String> {
    standing_lines(site, agent, |p, _| {
        p.holds_work() || !p.private.is_empty() || !p.sides.is_empty()
    })
}

/// [`lines`] for what is still to be merged alone. A candidate the competition did not take is not.
#[must_use]
pub fn waiting(site: &Site, agent: &str) -> Vec<String> {
    standing_lines(site, agent, |p, outcome| {
        p.waits() && !matches!(outcome, Candidacy::Lost(_))
    })
}

fn standing_lines(
    site: &Site,
    agent: &str,
    shown: impl Fn(&Part, &Candidacy) -> bool,
) -> Vec<String> {
    let shift = site.selected_shift().unwrap_or_default();
    let item = site.layout().agent_field(agent, "item").unwrap_or_default();
    let outcome = outcome(site, agent, &item);
    let found = match parts(site, agent) {
        Ok(found) => found,
        Err(why) => {
            return vec![format!(
                "{}: its work could not be read: {why}",
                agent_line::title(agent)
            )]
        }
    };
    found
        .iter()
        .filter(|p| shown(p, &outcome))
        .map(|p| standing_line(site, (&shift, agent, &item), &outcome, p))
        .collect()
}

/// How the work in one repository of the Builder `agent` stands.
fn standing_line(
    site: &Site,
    (shift, agent, item): (&str, &str, &str),
    outcome: &Candidacy,
    p: &Part,
) -> String {
    let mut line = agent_line::title(agent);
    if !p.repository.is_empty() {
        line.push(' ');
        line.push_str(&p.repository);
    }
    put!(
        line,
        ": branch {} at {}, {} commit(s)",
        p.branch,
        p.now.short(),
        p.built.len()
    );
    if p.dirty {
        line.push_str(", uncommitted changes");
    }
    if let Some(command) = p.unfinished {
        put!(line, ", git {command} not finished");
    }
    if let Some(why) = &p.unreachable {
        put!(line, ", its folder cannot be reached: {why}");
    }
    for side in &p.sides {
        let word = if side.taken_back { " (taken back)" } else { "" };
        put!(line, ", commit {} {}{word}", side.short(), side.place());
    }
    if !p.private.is_empty() {
        put!(line, ", files Git ignores: {}", p.private.join(", "));
    }
    match outcome {
        Candidacy::Open if !p.merged => {
            line.push_str(", waits for the verdict of its competition");
        }
        Candidacy::Lost(taken) if !p.merged => put!(
            line,
            ", not taken: the competition took the work of {}, and this stays for comparison",
            agent_line::words(taken)
        ),
        _ if p.waits() => put!(line, ", to merge into {}", p.into_branch),
        _ => put!(line, ", merged into {}", p.into_branch),
    }
    match reviewed(site, (shift, agent, item), p) {
        Reviewed::No => {}
        Reviewed::As(reader) => put!(line, ", reviewed by {}", agent_line::words(&reader)),
        Reviewed::NoVerdict(reader) => put!(
            line,
            ", read by {} with no verdict",
            agent_line::words(&reader)
        ),
        Reviewed::Changed(reader, at) => {
            put!(
                line,
                ", changed since {} read it at {}",
                agent_line::words(&reader),
                at.short()
            );
        }
        Reviewed::Waits { missing, of } => {
            put!(line, ", waits for {} of its {of} Reviewers", missing.len());
        }
        Reviewed::AsAll { of, votes: None } => put!(line, ", reviewed by its {of} Reviewers"),
        Reviewed::AsAll {
            votes: Some(votes), ..
        } => put!(line, ", reviewed: {votes}"),
        Reviewed::Against(votes) => put!(line, ", voted against: only {votes}"),
        Reviewed::Unclear(why) => put!(line, ", {why}"),
        Reviewed::Spent(rounds) => put!(
            line,
            ", had its {rounds} rounds of review, and the Coordinator settles the rest"
        ),
    }
    line
}

/// The commit the shift's checkout stood on before the work of `part` was merged, when it was
/// merged here.
#[must_use]
pub fn before(part: &Part) -> Option<String> {
    records::field(&part.record, BEFORE)
}

/// The checkouts of the shift that work on `item` changed: where its Builder's work was merged,
/// conflicts settled there included, and where the shift itself moved since its last tick.
///
/// # Errors
/// A repository cannot be read.
pub fn touched(site: &Site, parts: &[Part]) -> Result<Vec<(String, PathBuf)>, String> {
    let mut out = Vec::new();
    for c in checkouts::worked(site)? {
        let path = &c.worktree.path;
        let differs = |from: &str| -> Result<bool, String> {
            if from.is_empty() {
                return Ok(false);
            }
            git::exchange(path, &["diff", "--quiet", from, "HEAD"], b"", |c| {
                matches!(c, 0 | 1)
            })
            .map(|(code, _)| code == 1)
        };
        let of = parts.iter().find(|p| p.repository == c.repository);
        let merged = match of {
            Some(p) if !p.built.is_empty() => {
                differs(&before(p).unwrap_or_else(|| p.base.clone()))?
            }
            _ => false,
        };
        if merged || differs(&c.ticked())? || revision::dirty(path)? {
            out.push((c.repository, c.worktree.path));
        }
    }
    Ok(out)
}
