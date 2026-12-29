//! What may leave: each worktree of an agent whose work is merged, reviewed and used by nobody.

use std::path::{Path, PathBuf};

use nightshift_domain::punch::ItemState;
use nightshift_domain::shift_records::{agent_name, AgentRole};
use nightshift_domain::worktree_keep::Pending;
use nightshift_domain::{agent_line, punch};

use super::reading::{open_findings, receipt_base, reviewed, unread_findings};
use super::{failed_check, needs_review, parts, Part, UNREVIEWED};
use crate::checkout::worktree_release::Standing;
use crate::crew::agents;
use crate::crew::competition;
use crate::crew::reading;
use crate::crew::review_rounds;
use crate::project::site::Site;
use crate::record::records;

/// The agents of `shift` at work in `paths` or reading them now.
#[must_use]
pub fn using(site: &Site, shift: &str, agent: &str, paths: &[&Path]) -> Vec<String> {
    let mut all = reading::readers(site, shift, paths);
    if agents::busy(site, agent) {
        all.insert(0, agent.to_owned());
    }
    all
}

/// One worktree of a Builder as cleanup asks about it.
#[derive(Debug, Clone)]
pub struct Release {
    pub record: PathBuf,
    /// Its last commit, which must be in `shift_branch` before it goes.
    pub commit: String,
    pub shift_branch: String,
    pub standing: Standing,
    /// The competition took another Builder's work, and all of that is merged.
    pub settled: bool,
}

/// What the worktrees of one agent still wait for, as far as it is the same for each.
struct Needs {
    outcome: Candidacy,
    /// Whose work the competition took instead.
    left: Option<String>,
    ticked: bool,
    /// The item's work has to be reviewed.
    reviewing: bool,
    /// A review left findings that stand.
    found: bool,
    failed: Option<String>,
}

impl Needs {
    /// What still needs the worktree of `p`, one of `all` the agent has.
    fn pending(
        &self,
        site: &Site,
        (shift, agent, item): (&str, &str, &str),
        p: &Part,
        all: &[Part],
    ) -> Vec<Pending> {
        let mut pending: Vec<Pending> = p
            .sides
            .iter()
            .map(|s| Pending::Astray(format!("{} is {}", s.short(), s.place())))
            .collect();
        if !self.ticked && agents::abandoned(site, agent) {
            pending.push(Pending::Retry);
        }
        if self.outcome == Candidacy::Open {
            pending.push(Pending::Decision);
        }
        // Of a competition only what was taken, or merged all the same, has to be reviewed.
        let wants = self.reviewing
            && p.holds_work()
            && (p.merged || matches!(self.outcome, Candidacy::None | Candidacy::Taken));
        let waived = records::field(&p.record, UNREVIEWED).as_ref() == Some(&p.now.commit);
        let read = reviewed(site, (shift, agent, item), p).is_read();
        if wants && (self.found || !read && !waived) {
            pending.push(Pending::Review);
        }
        pending.extend(
            all.iter()
                .filter(|other| other.repository != p.repository && other.waits())
                .map(|other| Pending::Merge(other.repository.clone())),
        );
        pending.extend(self.failed.clone().map(Pending::Check));
        if !self.ticked {
            pending.push(Pending::Tick);
        }
        if let Some(taken) = &self.left {
            pending = vec![Pending::NotTaken(taken.clone())];
        }
        pending
    }
}

/// Each worktree of the agent `agent`, with who uses it and what still needs it: a review or a
/// verdict to come, the item's tick, a check that failed, or the merge of the same work in another
/// repository.
///
/// # Errors
/// As [`parts`], or a commit cannot be compared.
pub fn releases(site: &Site, agent: &str) -> Result<Vec<Release>, String> {
    let shift = site.selected_shift().unwrap_or_default();
    let role = competition::role_of(&site.for_shift(agent));
    let (builder, item) = role.map_or_default(|(role, _, item)| (!role.reads_only(), item));
    let all = parts(site, agent)?;
    // One that was not taken has nothing more to wait for, unless its work is in the shift all the
    // same.
    let outcome = outcome(site, agent, &item);
    let left = match &outcome {
        Candidacy::Lost(taken) if all.iter().any(|p| !p.merged) => Some(agent_line::words(taken)),
        _ => None,
    };
    let settled = match &outcome {
        Candidacy::Lost(taken) if left.is_some() => {
            let taken = parts(site, taken)?;
            !taken.is_empty() && taken.iter().all(|p| p.merged)
        }
        _ => false,
    };
    let list = crate::shift::punch_file::text(site);
    let line = punch::items(&list).into_iter().find(|i| i.id == item);
    let label = line.as_ref().map_or_default(|i| i.label.clone());
    let ticked = line.is_some_and(|i| i.state == ItemState::Ticked);
    let reviewing = needs_review(site, &item);
    let about = (&*shift, agent, &*item);
    // A vote settles the work with the findings that were outvoted still standing.
    let found = reviewing
        && !review_rounds::reviewers(site, &item).vote_settles()
        && !(open_findings(site, about).is_empty() && unread_findings(site, about).is_empty());
    let needs = Needs {
        outcome,
        left,
        ticked,
        reviewing,
        found,
        failed: failed_check(site, agent, &label, &list),
    };
    all.iter()
        .map(|p| {
            let pending = needs.pending(site, (&shift, agent, &item), p, &all);
            // A reader's record names the place the worktree has when nothing is moving it.
            let own =
                records::field(&p.record, "path").map_or_else(|| p.path.clone(), PathBuf::from);
            let mut in_use_by = using(site, &shift, agent, &[&p.path, &own]);
            // A process the system could not answer for may still be there.
            if in_use_by.is_empty() && !agents::surely_ended(site, agent) {
                in_use_by.push(agent.to_owned());
            }
            let in_use_by = in_use_by.iter().map(|a| agent_line::words(a)).collect();
            Ok(Release {
                record: p.record.clone(),
                commit: p.now.commit.clone(),
                shift_branch: p.into_branch.clone(),
                standing: Standing {
                    builder,
                    in_use_by,
                    pending,
                    not_taken: false,
                },
                settled,
            })
        })
        .collect()
}

/// How the work of a Builder stands in a competition of its item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Candidacy {
    /// It is in none.
    None,
    /// No verdict is given yet.
    Open,
    Taken,
    /// The work of this other Builder was taken.
    Lost(String),
}

pub(super) fn outcome(site: &Site, agent: &str, item: &str) -> Candidacy {
    let role = competition::role_of(&site.for_shift(agent));
    if !matches!(role, Some((AgentRole::Candidate(_), _, _))) {
        return Candidacy::None;
    }
    match chosen(site, item) {
        None => Candidacy::Open,
        Some(taken) if taken == agent => Candidacy::Taken,
        Some(taken) => Candidacy::Lost(taken),
    }
}

/// The Builder of the candidate that the competition of `item` took; `None` while nothing was.
#[must_use]
pub fn chosen(site: &Site, item: &str) -> Option<String> {
    let record = competition::load(&competition::file(site, &receipt_base(site, item)));
    let taken = u32::try_from(record.chosen()?.take).ok()?;
    let shift = site.selected_shift().unwrap_or_default();
    Some(agent_name(&shift, AgentRole::Candidate(taken), item))
}
