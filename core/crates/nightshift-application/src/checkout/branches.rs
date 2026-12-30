//! The branches of a repository, their names compared as its disk and Git compare them. On a disk
//! that ignores case `Main` is the file of `main`, and on a Mac an accent written as one character
//! or as two names one file, so both spellings are one branch. Git itself only compares letters, and
//! would check that branch out a second time.

use crate::system::fs::OnDisk as _;
use crate::system::process::Run as _;
use std::path::{Path, PathBuf};

use nightshift_domain::branch_name::{folded, Problem};

use crate::checkout::git;

/// The folder of every branch among Git's references.
const HEADS: &str = "refs/heads/";
/// Git's own file, and its name in other letters: a disk that answers to both ignores case.
const HEAD_FILE: &str = "HEAD";
const HEAD_OTHERWISE: &str = "hEAD";
/// How a repository says its branches are kept in tables, whose names no disk folds.
const TABLES: &str = "reftable";

/// Which spellings the repository's disk takes for one name.
#[derive(Debug, Clone, Copy, Default)]
struct Folds {
    case: bool,
    form: bool,
}

impl Folds {
    fn of(top: &Path) -> Self {
        let kept = git::exchange(
            top,
            &["config", "--get", "extensions.refstorage"],
            b"",
            |c| c == 0,
        );
        if kept.is_ok_and(|(_, said)| String::from_utf8_lossy(&said).trim() == TABLES) {
            return Self::default();
        }
        let has = |name: &str| {
            git::common_dir(top)
                .is_some_and(|dir| crate::system::fs::metadata(dir.join(name)).is_ok())
        };
        Self {
            case: has(HEAD_FILE) && has(HEAD_OTHERWISE),
            form: cfg!(target_os = "macos"),
        }
    }

    /// What each of `names` is called on the disk: two names with one key are one branch.
    fn keys(self, top: &Path, names: &[&str]) -> Vec<String> {
        let composed = if self.form && names.iter().any(|n| !n.is_ascii()) {
            composed(top, names)
        } else {
            None
        };
        let names = composed.unwrap_or_else(|| names.iter().map(|n| (*n).to_owned()).collect());
        if self.case {
            names.iter().map(|n| folded(n)).collect()
        } else {
            names
        }
    }
}

/// `names` with each accent in the one form Git on a Mac keeps names in; `None` when Git did not
/// answer for every one.
fn composed(top: &Path, names: &[&str]) -> Option<Vec<String>> {
    // A command line holds so much, and a repository can have many branches.
    let mut out = Vec::new();
    for some in names.chunks(500) {
        let mut args = vec!["-c", "core.precomposeunicode=true", "rev-parse", "--"];
        args.extend(some);
        let (_, said) = git::exchange(top, &args, b"", |c| c == 0).ok()?;
        out.extend(
            String::from_utf8_lossy(&said)
                .lines()
                .skip(1)
                .map(str::to_owned),
        );
    }
    (out.len() == names.len()).then_some(out)
}

/// A repository's branches as they stood when it was asked.
pub struct Branches {
    top: PathBuf,
    folds: Folds,
    names: Vec<String>,
    keys: Vec<String>,
}

/// What Git `said` as it failed: the first line, which names the cause, and the last, which says what
/// Git gave up on.
fn first_and_last(said: &str) -> String {
    let mut lines = said.lines().map(str::trim).filter(|l| !l.is_empty());
    let first = lines.next().unwrap_or("git failed");
    lines
        .next_back()
        .map_or_else(|| first.to_owned(), |last| format!("{first}; {last}"))
}

impl Branches {
    /// The branches of the repository at `top`; none when it is not one.
    #[must_use]
    pub fn of(top: &Path) -> Self {
        let names: Vec<String> = git::exchange(
            top,
            &["for-each-ref", "--format=%(refname)", HEADS],
            b"",
            |c| c == 0,
        )
        .map_or_default(|(_, said)| {
            String::from_utf8_lossy(&said)
                .lines()
                .filter_map(|l| l.strip_prefix(HEADS))
                .map(str::to_owned)
                .collect()
        });
        let folds = Folds::of(top);
        let keys = folds.keys(top, &names.iter().map(String::as_str).collect::<Vec<_>>());
        Self {
            top: top.to_path_buf(),
            folds,
            names,
            keys,
        }
    }

    fn key(&self, name: &str) -> String {
        self.folds
            .keys(&self.top, &[name])
            .pop()
            .unwrap_or_else(|| name.to_owned())
    }

    /// The branch `name` is, as the repository spells it; `None` when there is none.
    #[must_use]
    pub fn find(&self, name: &str) -> Option<&str> {
        if let Some(exact) = self.names.iter().find(|n| *n == name) {
            return Some(exact);
        }
        let key = self.key(name);
        let at = self.keys.iter().position(|k| *k == key)?;
        Some(&self.names[at])
    }

    /// Every branch, as the repository spells it.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.names.iter().map(String::as_str)
    }

    /// The branches that a folder still there has checked out, as the repository spells them.
    #[must_use]
    pub fn checked_out(&self) -> Vec<&str> {
        self.worktrees()
            .into_iter()
            .filter(|(at, on)| at.holds_folder() && !on.is_empty())
            .filter_map(|(_, on)| self.find(&on))
            .collect()
    }

    /// Each worktree Git lists, with the branch it has checked out; empty for none.
    fn worktrees(&self) -> Vec<(PathBuf, String)> {
        let listed = git::exchange(&self.top, &["worktree", "list", "--porcelain"], b"", |c| {
            c == 0
        })
        .map_or_default(|(_, said)| String::from_utf8_lossy(&said).into_owned());
        let mut out: Vec<(PathBuf, String)> = Vec::new();
        for line in listed.lines() {
            if let Some(path) = line.strip_prefix("worktree ") {
                out.push((PathBuf::from(path), String::new()));
            } else if let (Some(on), Some(last)) = (
                line.strip_prefix("branch ")
                    .and_then(|on| on.strip_prefix(HEADS)),
                out.last_mut(),
            ) {
                on.clone_into(&mut last.1);
            }
        }
        out
    }

    /// Whether a branch's name opens or continues `name`: Git keeps `a` as a file and `a/b` in a
    /// folder called `a`, so it cannot hold both.
    #[must_use]
    pub fn clash(&self, name: &str) -> bool {
        let key = self.key(name);
        let opens = |a: &str, b: &str| b.strip_prefix(a).is_some_and(|rest| rest.starts_with('/'));
        self.keys.iter().any(|k| opens(k, &key) || opens(&key, k))
    }

    /// Whether `a` and `b` are one branch here.
    #[must_use]
    pub fn same(&self, a: &str, b: &str) -> bool {
        a == b || self.key(a) == self.key(b)
    }

    /// Where `branch` is checked out, and whether Git still lists `wt` although its folder is gone.
    #[must_use]
    pub fn held(&self, branch: &str, wt: &Path) -> (Option<PathBuf>, bool) {
        let key = self.key(branch);
        let (mut holder, mut lost) = (None, false);
        for (at, on) in self.worktrees() {
            let is_there = at.holds_folder();
            lost |= crate::checkout::worktree_release::same(&at, wt) && !is_there;
            if is_there && !on.is_empty() && self.key(&on) == key {
                holder = Some(at);
            }
        }
        (holder, lost)
    }

    /// Adds the worktree `wt` on `branch`, a new one at the commit `from` when that is given. When
    /// the worktree is made and only the repository's own checkout hook failed, which Git runs last,
    /// the answer holds what the hook said.
    ///
    /// # Errors
    /// Git could not make it, in Git's own words.
    pub fn add_worktree(
        &self,
        wt: &Path,
        branch: &str,
        from: Option<&str>,
    ) -> Result<Option<String>, String> {
        let at = wt.display().to_string();
        let mut args = vec!["worktree", "add", "-q"];
        if self.held(branch, wt).1 {
            // Git still lists the folder that is gone.
            args.push("--force");
        }
        match from {
            Some(commit) => args.extend(["-b", branch, &at, commit]),
            None => args.extend([at.as_str(), branch]),
        }
        let was_there = git::holds_repository(wt);
        let out = git::command(&self.top, &args)
            .output()
            .map_err(|e| e.to_string())?;
        if out.status.success() {
            return Ok(None);
        }
        let said = String::from_utf8_lossy(&out.stderr);
        // Git takes back a worktree it could not finish, but not the branch it made for it.
        let is_made =
            !was_there && git::holds_repository(wt) && git::branch(wt).as_deref() == Some(branch);
        if is_made {
            let last = said.trim_end().lines().last().unwrap_or("git failed");
            return Ok(Some(last.to_owned()));
        }
        let mut why = first_and_last(&said);
        if let Some(commit) = from.filter(|_| self.find(branch).is_none()) {
            if let Err(e) = self.take_back(branch, commit) {
                why = format!("{why}; the new branch {branch} is still there: {e}");
            }
        }
        Err(why)
    }

    /// Deletes `branch`, made just now at `commit`, when it is there and still at that commit.
    fn take_back(&self, branch: &str, commit: &str) -> Result<(), String> {
        let name = format!("{HEADS}{branch}");
        if !git::succeeds(&self.top, &["show-ref", "--verify", "--quiet", &name]) {
            return Ok(());
        }
        git::exchange(&self.top, &["update-ref", "-d", &name, commit], b"", |c| {
            c == 0
        })
        .map(|_| ())
    }

    /// What keeps a shift from starting on `branch`; `None` when nothing does. The branch the
    /// checkout itself is on, written as it is there, is one a shift works on in that checkout.
    #[must_use]
    pub fn unusable(&self, branch: &str) -> Option<Problem> {
        if git::branch(&self.top).as_deref() == Some(branch) {
            return None;
        }
        if self.clash(branch) {
            return Some(Problem::Clash);
        }
        self.held(branch, Path::new("")).0.map(|_| Problem::Held)
    }
}

/// The branch the worktree at `path` is on now, when the one its record names is there no more: a
/// branch renamed with Git itself. The worktree's own files are read first, so nearly every call
/// asks Git nothing.
#[must_use]
pub fn renamed(path: &Path, recorded: &str) -> Option<String> {
    let link = crate::system::fs::read_to_string(path.join(git::GIT_FOLDER)).ok()?;
    let own = path.join(link.trim_end().strip_prefix("gitdir: ")?);
    let head = crate::system::fs::read_to_string(own.join(HEAD_FILE)).ok()?;
    let now = head.trim_end().strip_prefix("ref: ")?.strip_prefix(HEADS)?;
    // A table's worktree keeps a word of its own there, which no branch can be called.
    let now = if now == ".invalid" {
        git::branch(path)?
    } else {
        now.to_owned()
    };
    if recorded.is_empty() || now == recorded {
        return None;
    }
    let all = Branches::of(path);
    (all.find(recorded) != Some(recorded) && all.find(&now) == Some(now.as_str())).then_some(now)
}

#[cfg(test)]
mod tests {
    use super::Branches;
    use crate::checkout::git;

    #[test]
    fn a_worktree_git_cannot_finish_leaves_no_branch_and_says_why() {
        let scratch =
            crate::project::scratch::Scratch::new(&std::env::temp_dir()).expect("a folder");
        let top = scratch.path().join("repo");
        std::fs::create_dir(&top).expect("the repository's folder");
        let run = |args: &[&str]| {
            let who = ["-c", "user.name=T", "-c", "user.email=t@example.invalid"];
            assert!(git::succeeds(&top, &[&who, args].concat()), "{args:?}");
        };
        run(&["init", "-q"]);
        std::fs::write(top.join(".gitattributes"), "big filter=store\n").expect("written");
        std::fs::write(top.join("big"), "data\n").expect("written");
        run(&["add", "."]);
        run(&["commit", "-q", "-m", "one"]);
        // A store of large files that cannot be reached, as Git LFS without a connection.
        run(&["config", "filter.store.required", "true"]);
        run(&[
            "config",
            "filter.store.smudge",
            "echo no connection >&2; false",
        ]);
        let head = git::head(&top).expect("a commit");
        let why = Branches::of(&top)
            .add_worktree(&scratch.path().join("wt"), "shift/one", Some(&head))
            .expect_err("Git cannot check the file out");
        assert!(why.contains("no connection"), "{why}");
        assert_eq!(Branches::of(&top).find("shift/one"), None);
    }
}
