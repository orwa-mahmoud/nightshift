//! How far each Builder's work has come into the shift, repository by repository: what waits to
//! be merged, whether a review read exactly what is there now, and what still keeps a worktree.
//! All of it is read from Git and the records each time, so a merge made by hand counts the same.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use nightshift_domain::agent_line;
use nightshift_domain::builder_commits::Graph;
use nightshift_domain::morning_read::gate_commands;
use nightshift_domain::observed::Outcome;
use nightshift_domain::plan_records::review_wanted;
use nightshift_domain::punch::{self, ItemState};
use nightshift_domain::reading::{Read, Revision};
use nightshift_domain::review_page::{Finding, Verdict};
use nightshift_domain::shift_choices::gate_runs;
use nightshift_domain::shift_records::{agent_name, AgentRole};
use nightshift_domain::worktree_keep::Pending;

use crate::checkouts::Checkout;
use crate::own_work::{self, Side};
use crate::site::Site;
use crate::work_target::Worktree;
use crate::worktree_release::{self, Into, Standing};
use crate::{
    agents, checkouts, competition, events, git, reading, receipts, records, review_record,
    revision,
};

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
        if let Some(w) = Worktree::read(&self.record)?.filter(|w| w.path.is_dir()) {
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
    let there = w.path.is_dir() && unreachable.is_none();
    let dirty = there && worktree_release::dirty(&w)?;
    // The shift's branch outlives its worktree too.
    let (asked, head) = if into.path.is_dir() {
        (&into.path, "HEAD".to_owned())
    } else {
        (&into.checkout, format!("refs/heads/{}", into.branch))
    };
    if let Some(why) = worktree_release::out_of_reach(asked) {
        return Err(format!("the repository {why}"));
    }
    if !git::succeeds(asked, &["rev-parse", "--verify", "--quiet", &tip]) {
        return Err(format!("the branch {} is gone", w.branch));
    }
    let now = if there {
        revision::of(&w.path)?
    } else {
        Revision {
            commit: ask(asked, &["rev-parse", &tip])?,
            tree: ask(asked, &["rev-parse", &format!("{tip}^{{tree}}")])?,
        }
    };
    let branch = ask(asked, &["rev-parse", &tip])?;
    let head = ask(asked, &["rev-parse", &head])?;
    let until = format!("^{}", w.base);
    let mut range = vec!["rev-list", "--parents", &head, &branch];
    if !w.base.is_empty() {
        // An older record does not say where the branch began.
        range.push(&until);
    }
    let history = ask(asked, &range)?;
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
        merged: git::contains(asked, &head, &branch)?,
        history: asked.clone(),
        path: w.path,
        branch: w.branch,
        base: w.base,
        record,
    })
}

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
        ask(self.dir, &args).map(|said| paths(&said))
    }

    /// Whether the merge `commit` only brought in what Builders of other items made of `files`,
    /// exactly as Git merges it by itself.
    fn is_others(&self, commit: &str, files: &HashSet<String>) -> bool {
        let of = |args: &[&str]| -> Result<String, String> {
            let mut all = args.to_vec();
            all.push("--");
            all.extend(files.iter().map(String::as_str));
            ask(self.dir, &all)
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
        let brought = ask(self.dir, &["rev-list", "--no-merges", &range]).ok()?;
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
        let steps = ask(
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
fn receipt_base(site: &Site, item: &str) -> String {
    let label = punch::items(&crate::punch_file::text(site))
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
    review_wanted(&crate::punch_file::text(site), item)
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
    }
    line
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
        let read = matches!(reviewed(site, (shift, agent, item), p), Reviewed::As(_));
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
    let list = crate::punch_file::text(site);
    let line = punch::items(&list).into_iter().find(|i| i.id == item);
    let label = line.as_ref().map_or_default(|i| i.label.clone());
    let ticked = line.is_some_and(|i| i.state == ItemState::Ticked);
    let reviewing = needs_review(site, &item);
    let about = (&*shift, agent, &*item);
    let found = reviewing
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
                },
            })
        })
        .collect()
}

/// How the work of a Builder stands in a competition of its item.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Candidacy {
    /// It is in none.
    None,
    /// No verdict is given yet.
    Open,
    Taken,
    /// The work of this other Builder was taken.
    Lost(String),
}

fn outcome(site: &Site, agent: &str, item: &str) -> Candidacy {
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
