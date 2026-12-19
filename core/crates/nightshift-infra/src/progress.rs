//! A look at how far a shift's work has come, read from its own records, and the two looks it is
//! compared with: the one taken when its worker started and the one at its last stop attempt.
//!
//! What the shift owns comes from its records alone: the worktree record of the shift and of each
//! agent it handed an item to, the repositories its owner chose, and its punch list, ledger,
//! receipts and logs. No folder and no branch is searched for.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use nightshift_domain::progress::{self, Progress, Seen, Snapshot, Source, Tip};
use nightshift_domain::{punch, repositories::Repository};

use crate::site::Site;
use crate::state_dir::is_plain_file;
use crate::work_mode::WorkMode;
use crate::work_target::{self, Worktree};
use crate::{clock, git, helpers, receipts, repositories};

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
    let item = site.layout().helper_field(&shift, "item");
    let list = records(site, &mut out, item.as_deref());
    read_receipts(site, &mut out, &list, item.as_deref());
    if work_target::work_mode(site) == Some(WorkMode::Artifact) {
        return out;
    }
    let mut owned = Vec::new();
    // An agent's record is its own whichever shift id it carries; a shift's may be left by an
    // earlier shift.
    let record = if item.is_some() {
        worktree(site)
    } else {
        work_target::recorded_worktree(site).and_then(|w| w.map(Worktree::on_branch).transpose())
    };
    match record {
        Ok(Some(worktree)) => owned.push(Owned::of(&shift, worktree, true)),
        Ok(None) => in_place(site, &shift, &mut out),
        Err(why) => {
            out.snapshot.unread.insert(branch(&shift, ""), why);
        }
    }
    if !shift.is_empty() {
        for agent in helpers::of(site, &shift) {
            let own = site.for_shift(&agent);
            let live = !own.path("ended").is_some_and(|e| is_plain_file(&e));
            match worktree(&own) {
                Ok(Some(worktree)) => owned.push(Owned::of(&agent, worktree, live)),
                Err(why) if live => {
                    out.snapshot.unread.insert(branch(&agent, ""), why);
                }
                _ => {}
            }
        }
    }
    branches(&mut out, owned);
    out
}

/// The worktree an agent is recorded to work in, when it has one.
fn worktree(agent: &Site) -> Result<Option<Worktree>, String> {
    let Some(record) = agent.path("shift-worktree") else {
        return Ok(None);
    };
    Worktree::read(&record)?
        .map(Worktree::on_branch)
        .transpose()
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
        let ledger = crate::evidence_compare::ledger_path(site)
            .map_or(Ok(None), |p| text_of(&p))
            .map(Option::unwrap_or_default);
        out.entries(
            Source::Checkpoints,
            ledger.map(|text| progress::checkpoints(&text).into_iter().collect()),
        );
        let snags = record(site, "snag-log").map(Option::unwrap_or_default);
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
    fs::read_to_string(path).map(Some).map_err(|e| {
        format!(
            "{} could not be read: {e}; make it a text file you may read",
            path.display()
        )
    })
}

/// A branch the shift owns, as a record names it.
struct Owned {
    source: Source,
    worktree: Worktree,
    /// Whether its owner is still at work: a worktree taken away after that is no loss.
    live: bool,
}

impl Owned {
    fn of(owner: &str, worktree: Worktree, live: bool) -> Self {
        Self {
            source: branch(owner, ""),
            worktree,
            live,
        }
    }

    /// The folder to ask for the branch: the repository the worktree was made from, which keeps
    /// the branch when the worktree is gone.
    fn repository(&self) -> &Path {
        if self.worktree.checkout.is_dir() {
            &self.worktree.checkout
        } else {
            &self.worktree.path
        }
    }

    /// What is wrong when the worktree of a live owner is not there.
    fn missing(&self) -> Option<String> {
        let w = &self.worktree;
        (self.live && !w.path.is_dir()).then(|| {
            let path = w.path.display();
            let back = if w.checkout.is_dir() {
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
}

/// Read every owned branch, asking each repository once.
fn branches(out: &mut Reading, owned: Vec<Owned>) {
    let mut by_repository: BTreeMap<PathBuf, Vec<Owned>> = BTreeMap::new();
    for one in owned {
        if let Some(why) = one.missing() {
            out.snapshot.unread.insert(one.source.clone(), why);
        }
        if one.repository().is_dir() {
            by_repository
                .entry(one.repository().to_path_buf())
                .or_default()
                .push(one);
        }
    }
    for (dir, all) in by_repository {
        let names: Vec<&str> = all.iter().map(|o| o.worktree.branch.as_str()).collect();
        let tips = tips(&dir, &names);
        for one in all {
            let branch = one.worktree.branch;
            let tip = tips.as_ref().map_err(Clone::clone).and_then(|tips| {
                let commit = tips.get(&branch).cloned().ok_or_else(|| {
                    format!(
                        "the branch {branch} is not in {}; bring it back with: git -C {} branch {branch} <commit>, or stop the agent that worked on it",
                        dir.display(),
                        dir.display()
                    )
                })?;
                Ok(Tip {
                    branch: branch.clone(),
                    commit,
                    base: one.worktree.base,
                })
            });
            // A finished agent's branch may be deleted once it is merged.
            if tip.is_ok() || one.live {
                out.tip(one.source, &dir, tip);
            }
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
                    out.tip(source(&name), &dir, head(&dir));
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
        Ok(dir) => out.tip(source(""), &dir, head(&dir)),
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

/// Where the checkout `dir` stands: its branch, if it is on one, and its last commit.
fn head(dir: &Path) -> Result<Tip, String> {
    let ask = |args: &[&str]| {
        git::exchange(dir, args, b"", |code| matches!(code, 0 | 1))
            .map(|(_, printed)| String::from_utf8_lossy(&printed).trim().to_owned())
            .map_err(|why| {
                format!(
                    "{why}; check the repository with: git -C {} status",
                    dir.display()
                )
            })
    };
    Ok(Tip {
        branch: ask(&["symbolic-ref", "--quiet", "--short", "HEAD"])?,
        commit: ask(&["rev-parse", "--verify", "--quiet", "HEAD"])?,
        base: String::new(),
    })
}

/// Keep the work as it stands at the launch of the worker that holds the lease `nonce`. Without
/// it the worker is never judged idle since its launch, so a failed write is only told.
pub fn mark_launch(site: &Site, nonce: &str) {
    let Some(file) = site.path("worker-mark") else {
        return;
    };
    if let Err(e) = crate::write::marker(
        &file,
        &format!("{nonce}\n{}\n", read(site).snapshot.render()),
    ) {
        eprintln!("nightshift: {} was not written: {e}", file.display());
    }
}

/// What moved since the worker that holds the lease `nonce` was launched, by the look `now`;
/// `None` when its launch is not on record.
#[must_use]
pub fn since_launch(site: &Site, nonce: &str, now: &Reading) -> Option<Progress> {
    let text = fs::read_to_string(site.path("worker-mark").filter(|f| is_plain_file(f))?).ok()?;
    let (holder, mark) = text.split_once('\n')?;
    (!nonce.is_empty() && holder == nonce)
        .then(|| Snapshot::parse(mark.trim_end()))?
        .map(|mark| now.since(&mark))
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
        let untold = unread
            .iter()
            .filter(|(source, why)| {
                before
                    .as_ref()
                    .is_none_or(|b| b.unread.get(*source) != Some(*why))
            })
            .map(|(source, why)| format!("{source} — {why}"))
            .collect();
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
        crate::write::marker(
            &file,
            &format!("{}\n{attempts}\n{at}", self.now.snapshot.render()),
        )
    }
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
