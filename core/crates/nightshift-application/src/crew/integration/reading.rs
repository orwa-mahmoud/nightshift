//! What a review of a part read, and what changed since: by the item's own Builder, or by others.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use nightshift_domain::punch;
use nightshift_domain::reading::{Read, Revision};
use nightshift_domain::review_page::{Finding, Verdict};
use nightshift_domain::shift_records::{agent_name, AgentRole};

use super::{parts, Part};
use crate::checkout::checkouts::Checkout;
use crate::checkout::git;
use crate::checkout::git::asked;
use crate::checkout::revision;
use crate::crew::agents;
use crate::crew::competition;
use crate::crew::reading;
use crate::crew::review_record;
use crate::project::site::Site;
use crate::receipt::receipts;

/// What the reviews of a Builder's or the Coordinator's work say of it as it stands now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reviewed {
    /// No Reviewer read it.
    No,
    /// This Reviewer read exactly what is there, and gave its verdict.
    As(String),
    /// It changed since this Reviewer read it at that commit.
    Changed(String, Revision),
    /// This Reviewer read it last, and its review has no verdict.
    NoVerdict(String),
}

/// One review that read the work of `owner` in `repository`.
struct Round {
    reader: String,
    read: Read,
    verdict: Option<Verdict>,
}

/// The reviews of `item` that read work in `repository` as `about` says, the last first.
fn rounds(
    site: &Site,
    (shift, item): (&str, &str),
    repository: &str,
    about: impl Fn(&Read) -> bool,
) -> Vec<Round> {
    let base = receipt_base(site, item);
    reading::reviews(site, shift, item)
        .into_iter()
        .rev()
        .filter_map(|n| {
            let read = reading::of_review(site, shift, item, n)
                .into_iter()
                .find(|r| r.repository == repository && about(r))?;
            Some(Round {
                reader: agent_name(shift, AgentRole::Review(n), item),
                read,
                verdict: review_record::page(site, &base, n).verdict,
            })
        })
        .collect()
}

/// The verdict of `rounds` on the work, where `same` says whether a review read what is there now.
/// A review with no verdict counts for nothing, and is named when no other one settles it.
fn standing(rounds: Vec<Round>, same: impl Fn(&Read) -> bool) -> Reviewed {
    let mut open = None;
    for round in rounds {
        if round.verdict.is_none() {
            open.get_or_insert(round.reader);
        } else if same(&round.read) {
            return Reviewed::As(round.reader);
        } else {
            return open.map_or_else(
                || Reviewed::Changed(round.reader, round.read.revision),
                Reviewed::NoVerdict,
            );
        }
    }
    open.map_or(Reviewed::No, Reviewed::NoVerdict)
}

/// What the reviews of `part`, the work of `agent` on `item`, say of it now. One that read the
/// shift's own checkout read the work too, when all of it was merged there by then.
#[must_use]
pub fn reviewed(site: &Site, (shift, agent, item): (&str, &str, &str), part: &Part) -> Reviewed {
    let merged = |read: &Read| {
        read.owner == shift
            && !part.dirty
            && git::contains(&part.history, &read.revision.commit, &part.now.commit) == Ok(true)
    };
    let rounds = rounds(site, (shift, item), &part.repository, |read| {
        read.owner == agent || merged(read)
    });
    standing(rounds, |read| {
        read.owner == shift || read.revision.same_files(&part.now)
    })
}

/// What changed in the shift's checkout since a review read it there, as far as it concerns what was
/// read: the item's own work is what the shift had changed by then.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Since {
    /// The commits that changed the files the review read, short and with their subjects.
    pub changed: Vec<String>,
    /// Those files whose changes since are not committed.
    pub edits: Vec<String>,
    /// The commits of the shift that touched none of those files, which count for other items.
    pub beside: Vec<String>,
    /// The one other item that Builders made every commit of `changed` for, where that is on record.
    pub item: Option<String>,
}

/// The shift's checkout of one repository, asked what happened there since a review.
struct Watched<'a> {
    dir: &'a Path,
    /// The commit the shift began at; empty when no record says it.
    base: &'a str,
    /// The commits that Builders of other items made there, each with its item.
    others: &'a HashMap<String, String>,
}

fn paths(text: &str) -> HashSet<String> {
    text.split('\0')
        .filter(|p| !p.is_empty())
        .map(str::to_owned)
        .collect()
}

impl Watched<'_> {
    /// The files that differ between two trees; with `known` only those the first one has.
    fn differ(&self, from: &str, to: &str, known: bool) -> Result<HashSet<String>, String> {
        let mut args = vec!["diff-tree", "-r", "-z", "--name-only", "--no-renames"];
        if known {
            args.push("--diff-filter=a");
        }
        args.extend([from, to]);
        asked(self.dir, &args).map(|said| paths(&said))
    }

    /// Whether the merge `commit` only brought in what Builders of other items made of `files`,
    /// exactly as Git merges it by itself.
    fn is_others(&self, commit: &str, files: &HashSet<String>) -> bool {
        let of = |args: &[&str]| -> Result<String, String> {
            let mut all = args.to_vec();
            all.push("--");
            all.extend(files.iter().map(String::as_str));
            asked(self.dir, &all)
        };
        let brought = of(&[
            "--literal-pathspecs",
            "log",
            "--full-history",
            "--no-merges",
            "--format=%H",
            &format!("{commit}^1..{commit}"),
        ]);
        // Anything the merge commit itself says differently is the one's who made it.
        let by_hand = of(&[
            "--literal-pathspecs",
            "show",
            "--remerge-diff",
            "--name-only",
            "--format=",
            commit,
        ]);
        matches!((brought, by_hand), (Ok(brought), Ok(by_hand))
            if by_hand.is_empty()
                && !brought.is_empty()
                && brought.lines().all(|c| self.others.contains_key(c)))
    }

    /// The one other item that everything `commit` brought in was built for.
    fn item_of(&self, commit: &str) -> Option<&String> {
        let range = format!("{commit}^1..{commit}");
        let brought = asked(self.dir, &["rev-list", "--no-merges", &range]).ok()?;
        let mut items = brought.lines().map(|c| self.others.get(c));
        let first = items.next()??;
        items.all(|one| one == Some(first)).then_some(first)
    }

    /// What happened since a review read the checkout as `read`; `now` is the tree of every file in
    /// it, edits that are not committed included.
    fn since(&self, read: &Revision, now: &Revision) -> Result<Since, String> {
        let mut changed = self.differ(&read.tree, &now.tree, self.base.is_empty())?;
        if !self.base.is_empty() {
            let own = self.differ(self.base, &read.tree, false)?;
            changed.retain(|file| own.contains(file));
        }
        let range = format!("{}..HEAD", read.commit);
        let steps = asked(
            self.dir,
            &[
                "log",
                "--first-parent",
                "--reverse",
                "--format=%H%x09%P%x09%h %s",
                &range,
            ],
        )?;
        let mut out = Since::default();
        let mut items: Vec<Option<&String>> = Vec::new();
        for step in steps.lines() {
            let mut cells = step.splitn(3, '\t');
            let (Some(commit), Some(parents), Some(said)) =
                (cells.next(), cells.next(), cells.next())
            else {
                continue;
            };
            let parent = parents.split(' ').next().unwrap_or_default();
            let merge = parents.contains(' ');
            let touched = self.differ(parent, commit, false)?;
            let touched: HashSet<String> = touched.intersection(&changed).cloned().collect();
            if touched.is_empty() {
                if !merge {
                    out.beside.push(said.to_owned());
                }
                continue;
            }
            // The commit of the edits that were read is no change of them.
            if self
                .differ(&read.tree, commit, false)?
                .is_disjoint(&changed)
            {
                out.changed.clear();
                items.clear();
            } else if !(merge && self.is_others(commit, &touched)) {
                out.changed.push(said.to_owned());
                items.push(self.item_of(commit));
            }
        }
        items.dedup();
        if let [Some(one)] = items.as_slice() {
            out.item = Some((*one).clone());
        }
        let edits = self.differ("HEAD", &now.tree, false)?;
        let mut edits: Vec<String> = edits.intersection(&changed).cloned().collect();
        edits.sort();
        if !edits.is_empty()
            && !self
                .differ(&read.tree, &now.tree, false)?
                .is_disjoint(&changed)
        {
            out.edits = edits;
        }
        Ok(out)
    }
}

/// What the reviews say of what the Coordinator built itself for `item` in the shift's `checkout`,
/// and what happened there since the last verdict. The item is what the shift had changed when the
/// review read it, so later commits that leave those files alone are another item's, as are other
/// Builders' merges. After a verdict that asked for changes every commit counts as one.
///
/// # Errors
/// The checkout cannot be read.
pub fn own_reviewed(
    site: &Site,
    (shift, item): (&str, &str),
    checkout: &Checkout,
) -> Result<(Reviewed, Since), String> {
    let dir = &checkout.worktree.path;
    let now = revision::of(dir)?;
    let rounds = rounds(site, (shift, item), &checkout.repository, |read| {
        read.owner == shift
    });
    let Some(last) = rounds.iter().find(|r| r.verdict.is_some()) else {
        return Ok((standing(rounds, |_| false), Since::default()));
    };
    let others = built_by_others(site, shift, item, &checkout.repository);
    let watched = Watched {
        dir,
        base: &checkout.worktree.base,
        others: &others,
    };
    let since = watched.since(&last.read.revision, &now);
    let returned = last.verdict == Some(Verdict::ChangesRequested);
    // What was read may be gone from Git by now; then nothing says that it is the same.
    let comparable = since.is_ok();
    let mut since = since.unwrap_or_default();
    if returned {
        let beside = std::mem::take(&mut since.beside);
        since.changed.extend(beside);
    }
    let same = comparable && since.changed.is_empty() && since.edits.is_empty();
    let reviewed = standing(rounds, |read| read.revision.same_files(&now) || same);
    Ok((reviewed, since))
}

/// The commits that the Builders of every other item of `shift` made in `repository`, each with its
/// item.
fn built_by_others(
    site: &Site,
    shift: &str,
    item: &str,
    repository: &str,
) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for agent in agents::of(site, shift) {
        let Some((role, _, of)) = competition::role_of(&site.for_shift(&agent)) else {
            continue;
        };
        if role.reads_only() || of == item {
            continue;
        }
        // One whose branch is gone vouches for nothing.
        for part in parts(site, &agent).unwrap_or_default() {
            if part.repository == repository {
                out.extend(part.built.into_iter().map(|commit| (commit, of.clone())));
            }
        }
    }
    out
}

/// The receipt's name of `item` in the shift of `site`.
pub(super) fn receipt_base(site: &Site, item: &str) -> String {
    let label = punch::items(&crate::shift::punch_file::text(site))
        .into_iter()
        .find(|i| i.id == item)
        .map_or_default(|i| i.label);
    receipts::base(site, &label, Some(item))
}

/// A finding nobody settled, and the review it is of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenFinding {
    pub review: u32,
    pub finding: Finding,
}

/// The open findings of the reviews of `item` that read the work of `owner`, or the shift's own
/// checkout, which that work goes into.
#[must_use]
pub fn open_findings(site: &Site, (shift, owner, item): (&str, &str, &str)) -> Vec<OpenFinding> {
    let base = receipt_base(site, item);
    about(site, (shift, owner, item), &base)
        .into_iter()
        .flat_map(|review| {
            review_record::page(site, &base, review)
                .findings
                .into_iter()
                .filter(|f| !f.settled)
                .map(move |finding| OpenFinding { review, finding })
        })
        .collect()
}

/// The lines under the findings of those reviews that cannot be read as a finding, each with the
/// number of its review and the page it is on.
#[must_use]
pub fn unread_findings(
    site: &Site,
    (shift, owner, item): (&str, &str, &str),
) -> Vec<(u32, PathBuf, String)> {
    let base = receipt_base(site, item);
    about(site, (shift, owner, item), &base)
        .into_iter()
        .flat_map(|review| {
            let page = review_record::file(site, &base, review);
            review_record::page(site, &base, review)
                .unread
                .into_iter()
                .map(move |line| (review, page.clone(), line))
        })
        .collect()
}

/// The reviews of `item`, whose receipt is `base`, that read the work of `owner`, or the shift's own
/// checkout, which that work goes into.
fn about(site: &Site, (shift, owner, item): (&str, &str, &str), base: &str) -> Vec<u32> {
    review_record::pages(site, base)
        .iter()
        .filter_map(|page| review_record::number(page))
        .filter(|n| {
            let reads = reading::of_review(site, shift, item, *n);
            reads.is_empty() || reads.iter().any(|r| r.owner == owner || r.owner == shift)
        })
        .collect()
}
