//! How far each Builder's work has come into the shift, repository by repository: what waits to
//! be merged, whether a review read exactly what is there now, and what still keeps a worktree.
//! All of it is read from Git and the records each time, so a merge made by hand counts the same.

use std::path::{Path, PathBuf};

use nightshift_domain::agent_line;
use nightshift_domain::morning_read::gate_commands;
use nightshift_domain::observed::Outcome;
use nightshift_domain::plan_records::{self, Review};
use nightshift_domain::punch::{self, ItemState};
use nightshift_domain::reading::{Read, Revision};
use nightshift_domain::shift_choices::gate_runs;
use nightshift_domain::shift_records::{agent_name, AgentRole};
use nightshift_domain::worktree_keep::Pending;

use crate::site::Site;
use crate::worktree_release::{only_copies_changed, Standing};
use crate::{agents, checkouts, competition, events, git, reading, receipts, records, revision};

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
    /// What the worktree holds now, or the branch when the worktree is gone.
    pub now: Revision,
    pub commits: usize,
    /// Whether the worktree holds changes that are not committed.
    pub dirty: bool,
    /// Whether every commit is in the shift's branch.
    pub merged: bool,
    /// The worktree's record.
    pub record: PathBuf,
}

impl Part {
    /// Whether the Builder made anything here, committed or not.
    #[must_use]
    pub fn holds_work(&self) -> bool {
        self.commits > 0 || self.dirty
    }

    /// Whether something of it is still to be merged.
    #[must_use]
    pub fn waits(&self) -> bool {
        self.dirty || !self.merged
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

fn ask(dir: &Path, args: &[&str]) -> Result<String, String> {
    git::exchange(dir, args, b"", |code| code == 0)
        .map(|(_, out)| String::from_utf8_lossy(&out).trim().to_owned())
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
        .map(|own| {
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
            let there = w.path.is_dir();
            let dirty = there && revision::dirty(&w.path)? && !only_copies_changed(&w)?;
            // The shift's branch outlives its worktree too.
            let (asked, head) = if into.path.is_dir() {
                (&into.path, "HEAD".to_owned())
            } else {
                (&into.checkout, format!("refs/heads/{}", into.branch))
            };
            let now = if there {
                revision::of(&w.path)?
            } else {
                Revision {
                    commit: ask(asked, &["rev-parse", &tip])?,
                    tree: ask(asked, &["rev-parse", &format!("{tip}^{{tree}}")])?,
                }
            };
            let range = format!("{}..{tip}", w.base);
            let count = ask(asked, &["rev-list", "--count", &range])?;
            Ok(Part {
                repository: own.repository,
                into_branch: into.branch.clone(),
                into: into.path.clone(),
                now,
                commits: count.parse().unwrap_or(0),
                dirty,
                merged: git::contains(asked, &head, &tip)?,
                path: w.path,
                branch: w.branch,
                base: w.base,
                record,
            })
        })
        .collect()
}

/// What the last finished review, or judging, of a Builder's work says of it as it stands now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reviewed {
    /// Nobody read it.
    No,
    /// This reader read exactly what is there.
    As(String),
    /// It changed since this reader read it at that commit.
    Changed(String, Revision),
}

/// The readers of `item` that finished, the last first: its reviews, then its Judges.
fn finished(site: &Site, shift: &str, item: &str) -> Vec<String> {
    let mut all: Vec<String> = reading::reviews(site, shift, item)
        .into_iter()
        .rev()
        .map(|n| agent_name(shift, AgentRole::Review(n), item))
        .collect();
    all.extend(
        competition::agents(site, shift, item, true)
            .into_iter()
            .rev()
            .map(|j| j.agent),
    );
    all.retain(|name| reading::finished(site, name));
    all
}

/// What the last reader of `part`, the work of `agent` on `item`, says of it now.
#[must_use]
pub fn reviewed(site: &Site, (shift, agent, item): (&str, &str, &str), part: &Part) -> Reviewed {
    let of = |reader: &String| -> Option<Read> {
        reading::of(&site.for_shift(reader))
            .into_iter()
            .find(|r| r.owner == agent && r.repository == part.repository)
    };
    finished(site, shift, item)
        .into_iter()
        .find_map(|reader| of(&reader).map(|read| (reader, read)))
        .map_or(Reviewed::No, |(reader, read)| {
            if read.revision.same_files(&part.now) {
                Reviewed::As(reader)
            } else {
                Reviewed::Changed(reader, read.revision)
            }
        })
}

/// Whether nothing of a review of `part` is still to come: a reader read these files, or the
/// shift's own checkout once they were merged, or the Coordinator merged them without one.
fn settled(site: &Site, whose: (&str, &str, &str), part: &Part) -> Result<bool, String> {
    if matches!(reviewed(site, whose, part), Reviewed::As(_))
        || records::field(&part.record, UNREVIEWED).as_ref() == Some(&part.now.commit)
    {
        return Ok(true);
    }
    let (shift, _, item) = whose;
    for reader in finished(site, shift, item) {
        for read in reading::of(&site.for_shift(&reader)) {
            if read.owner == shift
                && read.repository == part.repository
                && part.into.is_dir()
                && git::contains(&part.into, &read.revision.commit, &part.now.commit)?
            {
                return Ok(true);
            }
        }
    }
    Ok(false)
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
    let plan = plan_records::plan("", &crate::punch_file::text(site), None);
    let own = plan
        .items
        .iter()
        .find(|i| i.id.as_deref() == Some(item))
        .and_then(|i| i.roles.review.clone());
    matches!(own.or(plan.roles.review), Some(Review::Seat(_)))
}

/// The agents of `shift` at work in `paths` or reading them now.
#[must_use]
pub fn using(site: &Site, shift: &str, agent: &str, paths: &[&Path]) -> Vec<String> {
    let mut all = reading::readers(site, shift, paths);
    if agents::busy(site, agent) {
        all.insert(0, agent.to_owned());
    }
    all
}

/// How each repository of the Builder `agent` stands, a line for each one it made something in.
#[must_use]
pub fn lines(site: &Site, agent: &str) -> Vec<String> {
    let shift = site.selected_shift().unwrap_or_default();
    let item = site.layout().agent_field(agent, "item").unwrap_or_default();
    parts(site, agent)
        .unwrap_or_default()
        .iter()
        .filter(|p| p.holds_work())
        .map(|p| {
            let changes = if p.dirty { ", uncommitted changes" } else { "" };
            let state = if p.waits() {
                format!("to merge into {}", p.into_branch)
            } else {
                format!("merged into {}", p.into_branch)
            };
            let review = match reviewed(site, (&shift, agent, &item), p) {
                Reviewed::No => String::new(),
                Reviewed::As(reader) => format!(", reviewed by {}", agent_line::words(&reader)),
                Reviewed::Changed(reader, at) => {
                    format!(
                        ", changed since {} read it at {}",
                        agent_line::words(&reader),
                        at.short()
                    )
                }
            };
            let name = if p.repository.is_empty() {
                String::new()
            } else {
                format!(" {}", p.repository)
            };
            format!(
                "{}{name}: branch {} at {}, {} commit(s){changes}, {state}{review}",
                agent_line::title(agent),
                p.branch,
                p.now.short(),
                p.commits
            )
        })
        .collect()
}

/// One worktree of a Builder as cleanup asks about it.
#[derive(Debug, Clone)]
pub struct Release {
    pub record: PathBuf,
    /// Its last commit, which must be in `shift_branch` before it goes.
    pub commit: String,
    pub shift_branch: String,
    pub standing: Standing,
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
    let (builder, candidate, item) = match role {
        Some((role, _, item)) => (
            !role.reads_only(),
            matches!(role, AgentRole::Candidate(_)),
            item,
        ),
        None => (false, false, String::new()),
    };
    let all = parts(site, agent)?;
    let list = crate::punch_file::text(site);
    let line = punch::items(&list).into_iter().find(|i| i.id == item);
    let label = line.as_ref().map_or_default(|i| i.label.clone());
    let judged = !candidate || chosen(site, &item, &label);
    let ticked = line.is_some_and(|i| i.state == ItemState::Ticked);
    let reviewing = needs_review(site, &item);
    let failed = failed_check(site, agent, &label, &list);
    all.iter()
        .map(|p| {
            let mut pending = Vec::new();
            if !ticked && agents::abandoned(site, agent) {
                pending.push(Pending::Retry);
            }
            if p.holds_work() && reviewing && !settled(site, (&shift, agent, &item), p)? {
                pending.push(Pending::Review);
            }
            if !judged {
                pending.push(Pending::Decision);
            }
            pending.extend(
                all.iter()
                    .filter(|other| other.repository != p.repository && other.waits())
                    .map(|other| Pending::Merge(other.repository.clone())),
            );
            pending.extend(failed.clone().map(Pending::Check));
            if !ticked {
                pending.push(Pending::Tick);
            }
            let mut in_use_by = using(site, &shift, agent, &[&p.path]);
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
                },
            })
        })
        .collect()
}

/// Whether the competition of `item` has a verdict that stands.
fn chosen(site: &Site, item: &str, label: &str) -> bool {
    let base = receipts::base(site, label, Some(item));
    competition::load(&competition::file(site, &base))
        .chosen()
        .is_some()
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
            Some(p) if p.commits > 0 => differs(&before(p).unwrap_or_else(|| p.base.clone()))?,
            _ => false,
        };
        if merged || differs(&c.ticked())? || revision::dirty(path)? {
            out.push((c.repository, c.worktree.path));
        }
    }
    Ok(out)
}
