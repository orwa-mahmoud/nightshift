//! A look at how far a shift's work has come, read from its own records, and the two looks it is
//! compared with: the one taken when its worker started and the one at its last stop attempt.
//!
//! What the shift owns comes from its records alone: the worktree record of the shift and of each
//! agent it handed an item to, the repositories its owner chose, and its punch list, ledger,
//! receipts and logs. No folder and no branch is searched for.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use nightshift_domain::progress::{self, Made, Progress, Seen, Snapshot, Source, Tip};
use nightshift_domain::{punch, repositories::Repository};

use crate::checkout::checkouts;
use crate::checkout::git;
use crate::checkout::repositories;
use crate::checkout::work_target::{self, Worktree};
use crate::checkout::worktree_cleanup;
use crate::crew::agents;
use crate::crew::reading;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::project::work_mode::WorkMode;
use crate::receipt::receipts;
use crate::system::clock;

/// One look at the work, and the repository each branch in it was read from.
#[derive(Debug, Clone, Default)]
pub struct Reading {
    pub snapshot: Snapshot,
    repositories: BTreeMap<Source, PathBuf>,
}

impl Reading {
    /// What moved from `before` to this look.
    #[must_use]
    pub fn since(&self, before: &Snapshot) -> Progress {
        progress::since(before, &self.snapshot, &|source, commit, other| {
            let Some(dir) = self.repositories.get(source) else {
                return Ok(false);
            };
            let args = ["merge-base", "--is-ancestor", other, commit];
            git::exchange(dir, &args, b"", |code| matches!(code, 0 | 1))
                .map(|(code, _)| code == 0)
                .map_err(|why| {
                    format!(
                        "its commits could not be compared: {why}; check the repository with: git -C {} fsck",
                        dir.display()
                    )
                })
        })
    }

    fn entries(&mut self, source: Source, read: Result<BTreeSet<String>, String>) {
        match read {
            Ok(all) => {
                self.snapshot.read.insert(source, Seen::Entries(all));
            }
            Err(why) => {
                self.snapshot.unread.insert(source, why);
            }
        }
    }

    fn tip(&mut self, source: Source, dir: &Path, tip: Result<Tip, String>) {
        match tip {
            Ok(tip) => {
                self.repositories.insert(source.clone(), dir.to_path_buf());
                self.snapshot.read.insert(source, Seen::Tip(tip));
            }
            Err(why) => {
                self.snapshot.unread.insert(source, why);
            }
        }
    }
}

/// Look at the work of the site's shift, its agents' included. For an agent's own site, only what
/// is its own: its item, its receipt and its branches, since the logs and the ledger are every
/// agent's.
#[must_use]
pub fn read(site: &Site) -> Reading {
    let mut out = Reading::default();
    let shift = site.selected_shift().unwrap_or_default();
    let item = site.layout().agent_field(&shift, "item");
    let list = records(site, &mut out, item.as_deref());
    read_receipts(site, &mut out, &list, item.as_deref());
    if work_target::work_mode(site) == Some(WorkMode::Artifact) {
        return out;
    }
    let mut owned = Vec::new();
    let own = checkouts::each(site);
    // What a Reviewer or a Judge reads is someone else's work.
    if own.is_empty() && reading::of(site).is_empty() {
        in_place(site, &shift, &mut out);
    }
    collect(&mut out, &mut owned, &shift, own, Standing::Looking);
    if !shift.is_empty() {
        for agent in agents::of(site, &shift) {
            let one = site.for_shift(&agent);
            let live = !one.path("ended").is_some_and(|e| is_plain_file(&e));
            let standing = if !live {
                Standing::Ended
            } else if agents::abandoned(site, &agent) {
                Standing::Abandoned
            } else {
                Standing::AtWork
            };
            collect(
                &mut out,
                &mut owned,
                &agent,
                checkouts::each(&one),
                standing,
            );
        }
    }
    branches(&mut out, owned);
    out
}

/// Add the worktrees `who` has on record, one for each repository, or why one cannot be read
/// while it is at work.
fn collect(
    out: &mut Reading,
    owned: &mut Vec<Owned>,
    who: &str,
    worktrees: Vec<(String, Result<Worktree, String>)>,
    standing: Standing,
) {
    for (repository, read) in worktrees {
        match read {
            Ok(worktree) => owned.push(Owned {
                source: branch(who, &repository),
                standing: if worktree_cleanup::removed(&worktree) {
                    Standing::Ended
                } else {
                    standing
                },
                worktree,
            }),
            Err(why) if standing != Standing::Ended => {
                out.snapshot.unread.insert(branch(who, &repository), why);
            }
            Err(_) => {}
        }
    }
}

/// The branch `owner` works on in `repository`, empty for the only one.
fn branch(owner: &str, repository: &str) -> Source {
    Source::Branch {
        owner: owner.to_owned(),
        repository: repository.to_owned(),
    }
}

/// The punch list, ledger and logs. Gives back the punch list's text.
fn records(site: &Site, out: &mut Reading, item: Option<&str>) -> String {
    let list = record(site, "punch-list").and_then(|text| {
        text.ok_or_else(|| {
            format!(
                "{} is not there; bring it back from the shift's records, or stop the shift",
                site.name("punch-list")
            )
        })
    });
    out.entries(
        Source::Items,
        list.as_deref()
            .map(|text| progress::items(text, item))
            .map_err(Clone::clone),
    );
    if item.is_none() {
        let ledger = crate::receipt::evidence_compare::ledger_path(site)
            .map_or(Ok(None), |p| text_of(&p))
            .map(Option::unwrap_or_default);
        out.entries(
            Source::Checkpoints,
            ledger.map(|text| progress::latest_checkpoints(&text)),
        );
        let snags = site.path("snag-log").map_or(Ok(None), |log| {
            // A log that is no plain file is said to be so.
            text_of(&log)?;
            crate::record::snags::text(&log)
                .map_err(|e| format!("{} cannot be read: {e}", log.display()))
        });
        let snags = snags.map(Option::unwrap_or_default);
        out.entries(Source::Snags, snags.map(|text| progress::snags(&text)));
        out.entries(Source::Log, log_lines(site));
    }
    list.unwrap_or_default()
}

/// The shift-log lines agents wrote.
fn log_lines(site: &Site) -> Result<BTreeSet<String>, String> {
    let log = record(site, "shift-log")?.unwrap_or_default();
    let own = record(site, "shift-log-own")?.unwrap_or_default();
    let own = own.lines().map(str::to_owned).collect();
    Ok(progress::log_lines(&log, &own))
}

/// The receipt of each item that has one, or of `item` alone.
fn read_receipts(site: &Site, out: &mut Reading, list: &str, item: Option<&str>) {
    for i in punch::items(list) {
        if i.label.is_empty() || item.is_some_and(|id| id != i.id) {
            continue;
        }
        let id = (!i.id.is_empty()).then_some(i.id.as_str());
        let file = receipts::path(site, &i.label, id);
        let text = text_of(&file).map(Option::unwrap_or_default);
        out.entries(
            Source::Receipt(id.unwrap_or(&i.label).to_owned()),
            text.map(|t| progress::receipt(&t)),
        );
    }
}

/// The text of the record `key`; `None` when there is none yet.
fn record(site: &Site, key: &str) -> Result<Option<String>, String> {
    site.path(key).map_or(Ok(None), |path| text_of(&path))
}

/// The text of `path`; `None` when nothing is there.
fn text_of(path: &Path) -> Result<Option<String>, String> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Ok(m) if !m.file_type().is_file() => {
            return Err(format!(
                "{} is not a regular file; put the record back in its place",
                path.display()
            ));
        }
        _ => {}
    }
    crate::shift::punch_file::read(path).map(Some).map_err(|e| {
        format!(
            "{} could not be read: {e}; make it a text file you may read",
            path.display()
        )
    })
}

/// What the records say of the one who works on a branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Standing {
    /// The shift or agent whose own work is looked at.
    Looking,
    /// One of the shift's agents, with no ending on record.
    AtWork,
    /// An agent with no ending on record, whose worker ran and is gone.
    Abandoned,
    /// An agent that ended: its worktree and branch may be taken away, which is no loss.
    Ended,
}

/// A branch the shift owns, as a record names it.
struct Owned {
    source: Source,
    worktree: Worktree,
    standing: Standing,
}

impl Owned {
    /// The folder to ask for the branch: the repository the worktree was made from, which keeps
    /// the branch when the worktree is gone.
    fn repository(&self) -> &Path {
        if self.worktree.checkout.holds_folder() {
            &self.worktree.checkout
        } else {
            &self.worktree.path
        }
    }

    /// Whether the agent left for good: its worktree is gone, and its branch or its worker too. A
    /// folder that could not be looked for is not one that is gone.
    fn gone(&self, has_branch: bool) -> bool {
        crate::system::fs::metadata(&self.worktree.path)
            .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
            && match self.standing {
                Standing::Looking | Standing::Ended => false,
                Standing::AtWork => !has_branch,
                Standing::Abandoned => true,
            }
    }

    /// What is wrong when the worktree of an owner still at work is not there.
    fn missing(&self) -> Option<String> {
        let w = &self.worktree;
        (self.standing != Standing::Ended && !w.path.holds_folder()).then(|| {
            let path = w.path.display();
            let back = if w.checkout.holds_folder() {
                format!(
                    " with: git -C {} worktree add --force {path} {}",
                    w.checkout.display(),
                    w.branch
                )
            } else {
                String::new()
            };
            format!("the worktree {path} is not there; bring it back{back}, or stop the agent that worked in it")
        })
    }

    /// Where the worktree itself stands, whatever is checked out there; `None` when it is not
    /// there. Every commit made in it is its owner's, so nobody's name is asked.
    fn checked_out(&self) -> Result<Option<Tip>, String> {
        let dir = &self.worktree.path;
        if !git::holds_repository(dir) {
            return Ok(None);
        }
        let mut tip = head(dir)?;
        tip.made = made(dir, &tip, &self.worktree.base, None)?;
        Ok(Some(tip))
    }

    /// What is told once of an agent that left for good, its branch there or not.
    fn gone_note(&self, has_branch: bool) -> String {
        let Worktree { path, branch, .. } = &self.worktree;
        let path = path.display();
        let rest = if has_branch {
            format!("its branch {branch} is still followed")
        } else {
            format!("its branch {branch} is gone too")
        };
        format!("its worktree {path} is gone with no ending on record, and {rest}; it no longer holds back the stall count. Start the item again if its work is missing")
    }

    /// What is told once when the worktree, standing at `here`, is not on the recorded branch.
    fn elsewhere_note(&self, here: &Tip) -> Option<String> {
        let Worktree { path, branch, .. } = &self.worktree;
        if self.standing == Standing::Ended || here.commit.is_empty() || here.branch == *branch {
            return None;
        }
        let on = if here.branch.is_empty() {
            "no branch".to_owned()
        } else {
            format!("the branch {}", here.branch)
        };
        Some(format!("its worktree {} is on {on}, and its record names {branch}; the commits made there count, and have to be brought to {branch} to be integrated", path.display()))
    }

    /// Put where the owner stands in `out`, given the last commit of its branch in the
    /// repository `dir`, if the branch is there.
    fn read(self, out: &mut Reading, dir: &Path, held: Result<Option<String>, String>) {
        let has_branch = matches!(held, Ok(Some(_)));
        let gone = held.is_ok() && self.gone(has_branch);
        let seen = &mut out.snapshot;
        if gone {
            let note = self.gone_note(has_branch);
            seen.notes.insert(self.source.clone(), note);
        } else if let Some(why) = self.missing() {
            seen.unread.insert(self.source.clone(), why);
        }
        let here = match self.checked_out() {
            Ok(here) => here.unwrap_or_default(),
            Err(why) => {
                if self.standing != Standing::Ended {
                    seen.unread.insert(self.source.clone(), why);
                }
                Tip::default()
            }
        };
        if let Some(note) = self.elsewhere_note(&here) {
            seen.notes.insert(self.source.clone(), note);
        }
        let branch = self.worktree.branch;
        // A branch deleted or renamed under its worktree: what is checked out there is the work.
        let commit = held.and_then(|commit| {
            commit
                .or_else(|| (!here.commit.is_empty()).then_some(here.commit))
                .ok_or_else(|| {
                    format!(
                        "the branch {branch} is not in {}; bring it back with: git -C {} branch {branch} <commit>, or stop the agent that worked on it",
                        dir.display(),
                        dir.display()
                    )
                })
        });
        if commit.is_err() && (gone || self.standing == Standing::Ended) {
            return;
        }
        let tip = commit.map(|commit| Tip {
            branch,
            commit,
            base: self.worktree.base,
            made: here.made,
        });
        out.tip(self.source, dir, tip);
    }
}

/// Read every owned branch, asking each repository for its branches once.
fn branches(out: &mut Reading, owned: Vec<Owned>) {
    let mut by_repository: BTreeMap<PathBuf, Vec<Owned>> = BTreeMap::new();
    for one in owned {
        if one.repository().holds_folder() {
            by_repository
                .entry(one.repository().to_path_buf())
                .or_default()
                .push(one);
        } else if let Some(why) = one.missing() {
            out.snapshot.unread.insert(one.source, why);
        }
    }
    for (dir, all) in by_repository {
        let names: Vec<&str> = all.iter().map(|o| o.worktree.branch.as_str()).collect();
        let tips = tips(&dir, &names);
        for one in all {
            let held = match &tips {
                Ok(tips) => Ok(tips.get(&one.worktree.branch).cloned()),
                Err(why) => Err(why.clone()),
            };
            one.read(out, &dir, held);
        }
    }
}

/// The last commit of each branch of `names` that the repository `dir` has.
fn tips(dir: &Path, names: &[&str]) -> Result<BTreeMap<String, String>, String> {
    let refs: Vec<String> = names.iter().map(|n| format!("refs/heads/{n}")).collect();
    let mut args = vec!["for-each-ref", "--format=%(objectname) %(refname)"];
    args.extend(refs.iter().map(String::as_str));
    let (_, printed) = git::exchange(dir, &args, b"", |code| code == 0).map_err(|why| {
        format!(
            "{why}; check the repository with: git -C {} status",
            dir.display()
        )
    })?;
    Ok(String::from_utf8_lossy(&printed)
        .lines()
        .filter_map(|l| l.split_once(" refs/heads/"))
        .map(|(commit, name)| (name.to_owned(), commit.to_owned()))
        .collect())
}

/// Read the checkouts a shift without a worktree of its own works in: the repositories its owner
/// chose, or the one work target.
fn in_place(site: &Site, shift: &str, out: &mut Reading) {
    let source = |repository: &str| branch(shift, repository);
    if work_target::work_mode(site) == Some(WorkMode::Workspace) {
        match repositories::selected(site) {
            Ok(all) => {
                for Repository { name, path } in all {
                    let dir = site.workspace().join(path);
                    out.tip(source(&name), &dir, in_checkout(&dir));
                }
            }
            Err(why) => {
                out.snapshot.unread.insert(
                    source(""),
                    format!("{}; run Setup to choose them again", why.join("; ")),
                );
            }
        }
        return;
    }
    match work_target::owner_work_target(site) {
        Ok(dir) => out.tip(source(""), &dir, in_checkout(&dir)),
        Err(_) => {
            out.snapshot.unread.insert(
                source(""),
                format!(
                    "the work target of {} could not be found; run Setup to record it again",
                    site.workspace().display()
                ),
            );
        }
    }
}

/// What the read-only `git -C <dir> <args>` printed; nothing when it has no answer.
fn ask(dir: &Path, args: &[&str]) -> Result<String, String> {
    git::exchange(dir, args, b"", |code| matches!(code, 0 | 1))
        .map(|(_, printed)| String::from_utf8_lossy(&printed).trim().to_owned())
        .map_err(|why| {
            format!(
                "{why}; check the repository with: git -C {} status",
                dir.display()
            )
        })
}

/// Where the checkout `dir` stands: its branch, if it is on one, and its last commit.
fn head(dir: &Path) -> Result<Tip, String> {
    Ok(Tip {
        branch: ask(dir, &["symbolic-ref", "--quiet", "--short", "HEAD"])?,
        commit: ask(dir, &["rev-parse", "--verify", "--quiet", "HEAD"])?,
        ..Tip::default()
    })
}

/// Where a checkout the shift shares with people stands. The commits made there are told apart
/// by the name they were made under: the one Git gives a commit made there now. Without such a
/// name nobody's can be told apart, and all of them count.
fn in_checkout(dir: &Path) -> Result<Tip, String> {
    let mut tip = head(dir)?;
    let name = git::committer_email(dir);
    tip.made = made(dir, &tip, "", name.as_deref())?;
    Ok(tip)
}

/// How far back in the moves of HEAD the last commit made in a checkout is looked for.
const MOVES: &str = "200";

/// The last commit made in the checkout `dir`, which stands at `tip`, by `name`, or by anyone
/// without one, as the history of its HEAD tells it: a commit is made in the same second, under
/// the same name, as the first move of HEAD to it. `base` is never one.
fn made(dir: &Path, tip: &Tip, base: &str, name: Option<&str>) -> Result<Made, String> {
    if tip.commit.is_empty() {
        return Ok(Made::default());
    }
    let moves = ask(
        dir,
        &[
            "log",
            "--walk-reflogs",
            "--no-show-signature",
            "--date=unix",
            "--max-count",
            MOVES,
            "--format=%H%x09%ct%x09%ce%x09%gd%x09%ge",
            "HEAD",
        ],
    )?;
    let mut out = Made::default();
    let mut older = moves.lines();
    while let Some(line) = older.next() {
        let mut fields = line.split('\t');
        let mut field = || fields.next().unwrap_or_default();
        let (commit, made_at, made_by, reached_at, reached_by) =
            (field(), field(), field(), field(), field());
        let Some(at) = reached_at
            .split_once("@{")
            .and_then(|(_, at)| at.trim_end_matches('}').parse::<i64>().ok())
        else {
            continue;
        };
        out.looked = out.looked.max(at);
        if made_at.parse() == Ok(at)
            && made_by == reached_by
            && name.is_none_or(|name| name == made_by)
            && commit != base
            && !older.clone().any(|l| l.starts_with(commit))
        {
            commit.clone_into(&mut out.commit);
            out.at = at;
            break;
        }
    }
    Ok(out)
}

/// Keep the work as it stands at the launch of the worker that holds the lease `nonce`. Without
/// it the worker is never judged idle since its launch, so a failed write is only told.
pub fn mark_launch(site: &Site, nonce: &str) {
    let Some(file) = site.path("worker-mark") else {
        return;
    };
    if let Err(e) = crate::system::write::marker(
        &file,
        &format!("{nonce}\n{}\n", read(site).snapshot.render()),
    ) {
        eprintln!("nightshift: {} was not written: {e}", file.display());
    }
}

/// What moved since the worker that holds the lease `nonce` was launched, by the look `now`;
/// `None` when its launch is not on record. A line in the shift log alone is no work: every worker
/// is asked to leave one as it ends, so it says nothing of whether that worker could do anything.
#[must_use]
pub fn since_launch(site: &Site, nonce: &str, now: &Reading) -> Option<Progress> {
    let text = fs::read_to_string(site.path("worker-mark").filter(|f| is_plain_file(f))?).ok()?;
    let (holder, mark) = text.split_once('\n')?;
    (!nonce.is_empty() && holder == nonce)
        .then(|| Snapshot::parse(mark.trim_end()))?
        .map(|mark| {
            let mut progress = now.since(&mark);
            progress.advanced.remove(&Source::Log);
            progress
        })
}

/// The stop attempts a shift made without moving, kept in its `stall` file: the look at its last
/// stop attempt on the first line, the attempts on the second, and when it last moved on the
/// third.
#[derive(Debug, Clone)]
pub struct Stops {
    pub now: Reading,
    /// What moved since the last stop attempt.
    pub progress: Progress,
    /// The stop attempts since the shift last moved, this one included. An attempt whose look
    /// was incomplete is not counted.
    pub attempts: u64,
    /// When the shift was last seen to move, in epoch seconds; `None` before that.
    pub moved_at: Option<i64>,
    /// What could not be read and was not told at the last attempt.
    pub untold: Vec<String>,
    /// What else is worth telling once and was not told at the last attempt.
    pub notes: Vec<String>,
    /// Whether this attempt may be held against the shift: nothing moved, and everything was
    /// there to say so.
    pub stuck: bool,
}

impl Stops {
    /// Look at the work at a stop attempt.
    #[must_use]
    pub fn at(site: &Site) -> Self {
        let (before, attempts, moved_at) = last_stop(site);
        let mut now = read(site);
        let progress = before
            .as_ref()
            .map_or_else(Progress::default, |b| now.since(b));
        let unread = if before.is_some() {
            &progress.unread
        } else {
            &now.snapshot.unread
        };
        let untold = told_first(unread, before.as_ref().map(|b| &b.unread));
        let notes = told_first(&now.snapshot.notes, before.as_ref().map(|b| &b.notes));
        // The first look has nothing to compare with, and counts as the first attempt.
        let stuck = if before.is_some() {
            progress.proven_still()
        } else {
            unread.is_empty()
        };
        // What could not be compared is told once, like what could not be read.
        now.snapshot.unread.extend(progress.unread.clone());
        if let Some(b) = &before {
            now.snapshot = std::mem::take(&mut now.snapshot).carrying(b);
        }
        let attempts = if progress.moved() || before.is_none() {
            1
        } else if stuck {
            attempts + 1
        } else {
            attempts
        };
        Self {
            moved_at: if progress.moved() {
                Some(clock::epoch_now())
            } else {
                moved_at
            },
            attempts,
            untold,
            notes,
            stuck,
            progress,
            now,
        }
    }

    /// Keep this look as the last stop attempt's, with `attempts` counted.
    ///
    /// # Errors
    /// The record could not be written.
    pub fn keep(&self, site: &Site, attempts: u64) -> std::io::Result<()> {
        let Some(file) = site.path("stall") else {
            return Ok(());
        };
        let at = self.moved_at.map_or_default(|at| format!("{at}\n"));
        crate::system::write::marker(
            &file,
            &format!("{}\n{attempts}\n{at}", self.now.snapshot.render()),
        )
    }
}

/// The lines of `now` that `before` did not hold, each with what it is about.
fn told_first(
    now: &BTreeMap<Source, String>,
    before: Option<&BTreeMap<Source, String>>,
) -> Vec<String> {
    now.iter()
        .filter(|(source, what)| before.is_none_or(|b| b.get(*source) != Some(*what)))
        .map(|(source, what)| format!("{source} — {what}"))
        .collect()
}

/// The look at the last stop attempt, its count and when the shift last moved.
fn last_stop(site: &Site) -> (Option<Snapshot>, u64, Option<i64>) {
    let text = site
        .path("stall")
        .filter(|p| is_plain_file(p))
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default();
    let mut lines = text.lines();
    let before = lines.next().and_then(Snapshot::parse);
    let attempts = lines.next().and_then(|n| n.parse().ok()).unwrap_or(0);
    (before, attempts, lines.next().and_then(|n| n.parse().ok()))
}

/// What the last stop attempt could not read, each with what to do about it.
#[must_use]
pub fn unread(site: &Site) -> Vec<String> {
    last_stop(site).0.map_or_default(|s| {
        s.unread
            .iter()
            .map(|(source, why)| format!("{source} — {why}"))
            .collect()
    })
}
