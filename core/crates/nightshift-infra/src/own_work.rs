//! What a Builder's worktree holds that its own branch does not: commits on another branch or on
//! none, changed files, and files Git ignores that no build makes again. Git names none of these
//! when only the branch is asked, and removing the worktree would lose them.

use std::collections::HashSet;
use std::path::Path;

use nightshift_domain::builder_commits::{Fate, Log};

use crate::work_target::Worktree;
use crate::worktree_release::Into;
use crate::{git, worktree_release};

/// A commit made in the worktree that neither its own branch nor the shift's holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Side {
    pub commit: String,
    /// The branch that holds it; `None` when no branch does.
    pub branch: Option<String>,
    /// The Builder took it back with a reset, so nothing waits to be merged; only its worktree's
    /// own log still names it.
    pub taken_back: bool,
}

impl Side {
    #[must_use]
    pub fn short(&self) -> &str {
        self.commit.get(..7).unwrap_or(&self.commit)
    }

    /// Where it is, for a person to read.
    #[must_use]
    pub fn place(&self) -> String {
        self.branch
            .as_ref()
            .map_or_else(|| "on no branch".to_owned(), |b| format!("on branch {b}"))
    }
}

fn ask(dir: &Path, args: &[&str]) -> Result<String, String> {
    git::exchange(dir, args, b"", |code| code == 0)
        .map(|(_, out)| String::from_utf8_lossy(&out).trim().to_owned())
}

fn lines(text: &str) -> impl Iterator<Item = String> + '_ {
    text.lines().map(str::to_owned)
}

/// The log of the commits the worktree `dir` stood on; empty when Git keeps none.
#[must_use]
pub fn log(dir: &Path) -> Log {
    let args = ["reflog", "show", "--format=%H%x09%gs", "HEAD"];
    Log::parse(&ask(dir, &args).unwrap_or_default())
}

/// The branches of the repository at `dir` that hold `commit`, the one checked out there first.
fn holding(dir: &Path, commit: &str) -> Result<Vec<String>, String> {
    let said = ask(
        dir,
        &[
            "for-each-ref",
            "--contains",
            commit,
            "--format=%(refname:short)",
            "refs/heads",
        ],
    )?;
    let mut all: Vec<String> = lines(&said).collect();
    let here = git::branch(dir);
    all.sort_by_key(|b| Some(b) != here.as_ref());
    Ok(all)
}

/// Whether a commit on the branch of `w`, past the one it began at, holds the same files as `commit`.
fn again(w: &Worktree, commit: &str) -> Result<bool, String> {
    let tree = ask(&w.path, &["rev-parse", &format!("{commit}^{{tree}}")])?;
    let range = format!("{}..refs/heads/{}", w.base, w.branch);
    let trees = ask(&w.path, &["log", "--format=%T", &range])?;
    Ok(trees.lines().any(|t| t == tree))
}

/// The last commits made in the worktree of `w` that its branch does not hold, and neither does
/// the shift's own at the commit `shift`. One that was amended or rebased is held by the commit that
/// took its place, and so is one taken back whose files were committed again.
///
/// # Errors
/// Git cannot answer.
pub fn sides(w: &Worktree, shift: Option<&str>) -> Result<Vec<Side>, String> {
    if !w.path.is_dir() {
        return Ok(Vec::new());
    }
    let log = log(&w.path);
    let mut made = log.made();
    if log.is_empty() {
        made.extend(git::head(&w.path));
    }
    if made.is_empty() {
        return Ok(Vec::new());
    }
    let branch = format!("refs/heads/{}", w.branch);
    let mut args = vec!["rev-list", "--ignore-missing"];
    args.extend(made.iter().map(String::as_str));
    args.push("--not");
    if git::succeeds(&w.path, &["rev-parse", "--verify", "--quiet", &branch]) {
        args.push(&branch);
    }
    args.extend(shift);
    if !w.base.is_empty() {
        args.push(&w.base);
    }
    let outside: HashSet<String> = lines(&ask(&w.path, &args)?)
        .filter(|c| made.contains(c))
        .collect();
    if outside.is_empty() {
        return Ok(Vec::new());
    }
    let mut args = vec!["merge-base", "--independent"];
    args.extend(outside.iter().map(String::as_str));
    let mut out = Vec::new();
    for commit in lines(&ask(&w.path, &args)?) {
        let fate = log.fate(&commit);
        let branch = holding(&w.path, &commit)?.into_iter().next();
        let gone = branch.is_none();
        if gone && (fate == Fate::Replaced || fate == Fate::TakenBack && again(w, &commit)?) {
            continue;
        }
        out.push(Side {
            taken_back: fate == Fate::TakenBack && branch.is_none(),
            commit,
            branch,
        });
    }
    // The ones that would be lost come first.
    out.sort_by(|a, b| (a.branch.is_some(), &a.commit).cmp(&(b.branch.is_some(), &b.commit)));
    Ok(out)
}

/// Whether the worktree of `w` holds anything a Builder could have made: a change, a file only it
/// has, a Git command it did not finish, or a commit, on its branch, on another or on none. What
/// cannot be read counts.
#[must_use]
pub fn any(w: &Worktree) -> bool {
    if worktree_release::unreachable(w).is_some() {
        return true;
    }
    if w.path.is_dir() {
        let clean = matches!(git::unfinished(&w.path), Ok(None))
            && matches!(worktree_release::dirty(w), Ok(false))
            && worktree_release::private_files(w, Into::Files).is_ok_and(|files| files.is_empty())
            && sides(w, None).is_ok_and(|sides| sides.is_empty());
        if !clean {
            return true;
        }
    }
    let tip = format!("refs/heads/{}", w.branch);
    let args = ["rev-parse", "--verify", "--quiet", &tip];
    w.checkout.is_dir()
        && git::exchange(&w.checkout, &args, b"", |code| matches!(code, 0 | 1))
            .map(|(_, out)| String::from_utf8_lossy(&out).trim().to_owned())
            .map_or(true, |tip| !tip.is_empty() && tip != w.base)
}

/// One word of a shell command.
fn word(path: &Path) -> String {
    format!("\"{}\"", path.display())
}

/// The command that puts `side` on the branch of `w`, its own work kept.
#[must_use]
pub fn bring_back(w: &Worktree, side: &Side) -> String {
    let tip = format!("refs/heads/{}", w.branch);
    let dir = word(&w.path);
    let ahead = git::contains(&w.path, &side.commit, &tip).unwrap_or(false);
    let there = git::head(&w.path).as_deref() == Some(side.commit.as_str());
    let (branch, commit) = (&w.branch, side.short());
    if ahead && there {
        return format!("git -C {dir} checkout -B {branch}");
    }
    // A person may let Git merge by fast-forward only, which `--ff` leaves aside for this once.
    let merge = format!("git -C {dir} merge --ff --no-edit {commit}");
    if git::branch(&w.path).as_deref() == Some(branch) {
        merge
    } else {
        format!("git -C {dir} checkout {branch}; {merge}")
    }
}
