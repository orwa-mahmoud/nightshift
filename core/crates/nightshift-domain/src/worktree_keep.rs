//! Why a Builder's worktree stays, in words a person can read, and what moves each one on.

use std::fmt;

use crate::loop_guard::fingerprint;

/// What still needs a worktree after its work was merged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pending {
    Review,
    Decision,
    /// The competition took the work of this other Builder, named in words.
    NotTaken(String),
    Retry,
    /// The item's box is still open, so its checks are not behind it.
    Tick,
    /// This check failed the last time it ran for the item.
    Check(String),
    /// The same assignment is not merged yet in this other repository.
    Merge(String),
    /// This commit, where it is in words, was made there and is not on the branch that was merged.
    Astray(String),
    /// What the owner's preparation made for it could not be torn down yet.
    Teardown,
    /// The owner keeps merged worktrees: the setting is off.
    SetOff,
}

impl fmt::Display for Pending {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Review => f.write_str("a review is still pending"),
            Self::Decision => f.write_str("a decision is still pending"),
            Self::NotTaken(taken) => write!(
                f,
                "the competition took the work of {taken} and not this one, which stays for comparison"
            ),
            Self::Retry => f.write_str("its Builder stopped before the item was done"),
            Self::Tick => f.write_str("its item is not ticked yet"),
            Self::Check(command) => {
                write!(
                    f,
                    "the check `{command}` failed the last time it ran for this item"
                )
            }
            Self::Merge(repository) => {
                write!(f, "its work in {repository} is not merged yet")
            }
            Self::Astray(commit) => {
                write!(f, "commit {commit}, and not on the branch that is merged")
            }
            Self::Teardown => f.write_str(
                "what its preparation made is not torn down yet; the shift log says why",
            ),
            Self::SetOff => f.write_str("shift.autoRemoveMergedWorktrees is off"),
        }
    }
}

/// What the Coordinator decides about a worktree whose work is merged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// What becomes of changes that are not committed.
    Changes,
    /// Whether a program that is still at work there is stopped.
    Program,
}

impl Choice {
    /// Its word in the worktree's record.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Changes => "changes",
            Self::Program => "program",
        }
    }

    #[must_use]
    pub fn from_word(word: &str) -> Option<Self> {
        [Self::Changes, Self::Program]
            .into_iter()
            .find(|one| one.word() == word)
    }
}

/// Why a worktree stays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Keep {
    /// No readable record names a worktree, its branch and its repository.
    NotRecorded,
    /// The record belongs to the Coordinator, a Reviewer or a Judge.
    NotABuilders,
    /// It belongs to a project other than this one.
    Elsewhere,
    /// It is the checkout the repository itself lives in.
    OwnCheckout,
    /// It has the shift's own branch, which is the Coordinator's.
    ShiftBranch(String),
    /// The folder is a link, or not a worktree of the recorded repository.
    NotAWorktree,
    /// Git lists the worktree and its folder cannot be reached: the disk is away, the folder was
    /// moved, or nobody may read it. What it holds is not known.
    Unreachable(String),
    /// This Git command was begun there and is not finished.
    Unfinished(String),
    /// These processes, by name and id, have it as their folder or a file of it open.
    Occupied(Vec<String>),
    /// Another branch is checked out there, or none.
    OtherBranch {
        recorded: String,
        found: Option<String>,
    },
    /// Git's lock is on it, with the reason it was given.
    Locked(Option<String>),
    /// These still work in it or read it.
    InUse(Vec<String>),
    Waiting(Pending),
    /// This commit is not on the shift's branch.
    NotMerged {
        commit: String,
        into: String,
    },
    /// Changed and untracked files.
    Changed(Vec<String>),
    /// Files Git was told not to check, so it cannot say whether they changed.
    Unchecked(Vec<String>),
    /// Ignored files, or repositories inside it, that no tool is known to make again.
    Ignored(Vec<String>),
    /// Files copied in from the owner's checkout that no longer read as they do there.
    CopyChanged(Vec<String>),
    /// Git removes a worktree with submodules only by force, and what was committed only in one of
    /// them goes with it.
    Submodules(Vec<String>),
    /// Git or the file system could not answer.
    Unreadable(String),
}

impl Keep {
    /// The contract's word for why it stays, which the app words in the person's language.
    #[must_use]
    pub fn key(&self) -> &'static str {
        match self {
            Self::InUse(_) | Self::Occupied(_) => "inUse",
            Self::NotMerged { .. }
            | Self::Waiting(Pending::Merge(_) | Pending::Astray(_) | Pending::Retry) => "notMerged",
            Self::Waiting(Pending::NotTaken(_)) => "notTaken",
            Self::Waiting(Pending::SetOff) => "setOff",
            Self::Waiting(_) => "notChecked",
            Self::Changed(_) | Self::Unchecked(_) | Self::Unfinished(_) => "changes",
            Self::Ignored(_) | Self::CopyChanged(_) | Self::Submodules(_) => "onlyThere",
            Self::Locked(_) => "locked",
            Self::OtherBranch { .. } | Self::ShiftBranch(_) => "otherBranch",
            Self::NotRecorded
            | Self::NotABuilders
            | Self::Elsewhere
            | Self::OwnCheckout
            | Self::NotAWorktree
            | Self::Unreachable(_)
            | Self::Unreadable(_) => "unknown",
        }
    }

    /// What the Coordinator decides about it; `None` when nothing there is its to decide.
    #[must_use]
    pub fn choice(&self) -> Option<Choice> {
        match self {
            Self::Changed(_) | Self::Unchecked(_) | Self::CopyChanged(_) | Self::Unfinished(_) => {
                Some(Choice::Changes)
            }
            Self::Occupied(_) => Some(Choice::Program),
            _ => None,
        }
    }

    /// What the Coordinator decides on there, one entry for each file, program or command; none when
    /// there is no [`Self::choice`].
    #[must_use]
    pub fn asks(&self) -> Vec<String> {
        let each = |what: &str, of: &[String]| -> Vec<String> {
            of.iter().map(|one| format!("{what}: {one}")).collect()
        };
        let mut all = match self {
            Self::Changed(files) => each("changed", files),
            Self::Unchecked(files) => each("unchecked", files),
            Self::CopyChanged(files) => each("copy", files),
            Self::Unfinished(command) => vec![format!("unfinished: {command}")],
            Self::Occupied(by) => by
                .iter()
                .map(|one| format!("program: {}", unnumbered(one)))
                .collect(),
            _ => Vec::new(),
        };
        if all.len() > SPELLED {
            let rest = all.split_off(SPELLED);
            let rest: Vec<&str> = rest.iter().map(String::as_str).collect();
            all.push(format!("rest: {}", fingerprint(&rest)));
        }
        all
    }

    /// The files it stays for, relative to it; none when it stays for something else.
    #[must_use]
    pub fn files(&self) -> &[String] {
        match self {
            Self::Changed(files)
            | Self::Unchecked(files)
            | Self::Ignored(files)
            | Self::CopyChanged(files)
            | Self::Submodules(files) => files,
            _ => &[],
        }
    }

    /// Whether this passes by itself as the shift goes on, so nobody has to act on it.
    #[must_use]
    pub fn passes(&self) -> bool {
        matches!(
            self,
            Self::InUse(_)
                | Self::Waiting(
                    Pending::Review
                        | Pending::Decision
                        | Pending::NotTaken(_)
                        | Pending::Retry
                        | Pending::Tick
                        | Pending::Merge(_)
                        | Pending::SetOff
                )
        )
    }
}

/// How many entries [`Keep::asks`] spells out before one stands for all the others.
const SPELLED: usize = 200;

/// `text` without its digits: a program that was started again has another number.
#[must_use]
pub fn unnumbered(text: &str) -> String {
    text.replace(|c: char| c.is_ascii_digit(), "")
}

/// Whether `asks` has an entry that is not among those `told` already.
#[must_use]
pub fn asks_anew(asks: &[String], told: &[String]) -> bool {
    let mut told: Vec<&String> = told.iter().collect();
    asks.iter()
        .any(|one| match told.iter().position(|known| *known == one) {
            Some(at) => {
                told.swap_remove(at);
                false
            }
            None => true,
        })
}

/// The branch that holds a commit which was on none, named by the commit's short form.
#[must_use]
pub fn kept_branch(short: &str) -> String {
    format!("kept-{short}")
}

/// Where a worktree is and what it was made for, as the commands that move it on name them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Place<'a> {
    pub path: &'a str,
    pub repository: &'a str,
    pub branch: &'a str,
    /// The shift that handed the work out, and the item.
    pub shift: &'a str,
    pub item: &'a str,
    /// The shift is filed, so no command of it looks at the worktree any more.
    pub filed: bool,
}

/// One word of a shell command.
fn quoted(word: &str) -> String {
    format!("\"{word}\"")
}

impl Place<'_> {
    fn git(&self, rest: &str) -> String {
        format!("`git -C {} {rest}`", quoted(self.path))
    }

    /// Git's own removal. It refuses while the worktree holds anything that is not committed and not
    /// ignored, and the branch stays.
    fn remove(&self, force: bool) -> String {
        let force = if force { "--force " } else { "" };
        format!(
            "`git -C {} worktree remove {force}{}`",
            quoted(self.repository),
            quoted(self.path)
        )
    }

    fn ns(&self, verb: &str, rest: &str) -> String {
        format!("`ns {verb} --shift {}{rest}`", self.shift)
    }

    fn of_item(&self, verb: &str) -> String {
        self.ns(verb, &format!(" --item {}", self.item))
    }

    /// What settles changes that are not committed.
    fn changed(&self) -> String {
        let list = self.git("status");
        if self.filed {
            return format!("{list} lists them; commit or take away each one");
        }
        format!(
            "{list} lists them; commit them there and merge them with {}, or discard them with `ns release-worktrees --worktree {}`, which names what goes",
            self.of_item("integrate"),
            quoted(self.path)
        )
    }

    fn again(&self) -> String {
        self.ns("release-worktrees", "")
    }
}

impl Pending {
    fn next(&self, at: &Place) -> String {
        match self {
            Self::Review => format!(
                "{} names what the review lacks and the way on",
                at.of_item("integrate")
            ),
            Self::Decision => format!(
                "{} shows where the competition stands",
                at.of_item("competition show")
            ),
            Self::Retry => format!("{} goes on with it", at.of_item("start-agent")),
            Self::Tick => "tick the item once its checks pass".to_owned(),
            Self::Check(_) => {
                "run that check again in the shift's checkout; it has to pass there".to_owned()
            }
            Self::Merge(_) => format!("{} merges it", at.of_item("integrate")),
            Self::Astray(_) => format!(
                "bring it onto {} with the command {} gives, or, when it is not needed, remove the worktree yourself with {}",
                at.branch,
                at.of_item("integrate"),
                at.remove(false)
            ),
            Self::Teardown => format!("put that right, then {} tries again", at.again()),
            Self::NotTaken(_) | Self::SetOff => format!(
                "remove it yourself when you need it no more, with {}; its branch stays",
                at.remove(false)
            ),
        }
    }
}

impl Keep {
    /// What moves a worktree kept for this on, with each command ready to run.
    #[must_use]
    pub fn next(&self, at: &Place) -> String {
        let first = |files: &[String]| {
            let inside = |file: &String| format!("{}/{file}", at.path);
            quoted(&files.first().map_or_else(|| at.path.to_owned(), inside))
        };
        match self {
            Self::Waiting(Pending::Astray(commit)) if at.filed => {
                let commit = commit.split(' ').next().unwrap_or_default();
                format!(
                    "keep it with {}, then remove the worktree yourself with {}",
                    at.git(&format!("branch {} {commit}", kept_branch(commit))),
                    at.remove(false)
                )
            }
            Self::Waiting(_)
            | Self::NotMerged { .. }
            | Self::InUse(_)
            | Self::Occupied(_)
            | Self::Unreadable(_)
                if at.filed =>
            {
                format!(
                    "the shift is filed, so remove it yourself when you need it no more, with {}; its branch stays",
                    at.remove(false)
                )
            }
            Self::Waiting(pending) => pending.next(at),
            Self::NotRecorded => {
                "bring its record back, or look at the folder and remove it yourself".to_owned()
            }
            Self::NotABuilders | Self::OwnCheckout | Self::ShiftBranch(_) => {
                "nothing has to be done; this cleanup never removes it".to_owned()
            }
            Self::Elsewhere => "clean it up from the project it belongs to".to_owned(),
            Self::NotAWorktree => format!(
                "look at the folder; `git -C {} worktree repair {}` links a worktree that lost its way to its repository",
                quoted(at.repository),
                quoted(at.path)
            ),
            Self::Unreachable(_) => format!(
                "bring the disk or the folder back; only when it was deleted for good, {} drops Git's record of it",
                at.remove(false)
            ),
            Self::Unfinished(command) => format!(
                "finish it with {}, or give it up with {}",
                at.git(&finish(command)),
                at.git(&give_up(command))
            ),
            Self::Occupied(_) => format!(
                "it goes once nothing works there any more, and {} looks at once",
                at.again()
            ),
            Self::OtherBranch { recorded, .. } => format!(
                "go back with {}",
                at.git(&format!("checkout {recorded}"))
            ),
            Self::Locked(_) => format!(
                "unlock it with `git -C {} worktree unlock {}`",
                quoted(at.repository),
                quoted(at.path)
            ),
            Self::InUse(_) => format!("{} shows when it has ended", at.ns("status", "")),
            Self::NotMerged { .. } => format!(
                "{} merges it; when it is not wanted, remove the worktree yourself with {} and its branch stays",
                at.of_item("integrate"),
                at.remove(false)
            ),
            Self::Changed(_) => at.changed(),
            Self::Unchecked(files) => {
                let file = quoted(files.first().map_or("", String::as_str));
                format!(
                    "have Git check it again with {} and {}",
                    at.git(&format!("update-index --no-skip-worktree -- {file}")),
                    at.git(&format!("update-index --no-assume-unchanged -- {file}"))
                )
            }
            Self::Ignored(_) => format!(
                "copy what you need out of it, then remove the worktree with {}",
                at.remove(false)
            ),
            Self::CopyChanged(files) => format!(
                "take over what you need of it, then delete that copy with `rm {}`",
                first(files)
            ),
            Self::Submodules(_) => format!(
                "make sure their commits are pushed, then remove it with {}",
                at.remove(true)
            ),
            Self::Unreadable(_) => format!(
                "put right what it names, then {} looks again",
                at.again()
            ),
        }
    }
}

/// The rest of the Git command that finishes `command`.
fn finish(command: &str) -> String {
    match command {
        "bisect" => "bisect reset".to_owned(),
        "merge" => "commit --no-edit".to_owned(),
        other => format!("{other} --continue"),
    }
}

fn give_up(command: &str) -> String {
    match command {
        "bisect" => "bisect reset".to_owned(),
        other => format!("{other} --abort"),
    }
}

/// How the reason opens that names the programs in a worktree.
pub const OCCUPIED: &str = "still the working folder of";

/// How many files a sentence names before it counts the rest.
const NAMED: usize = 5;

/// `files` in a sentence: the first few, and how many more there are.
#[must_use]
pub fn named(files: &[String]) -> String {
    let shown = files
        .iter()
        .take(NAMED)
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(", ");
    match files.len().saturating_sub(NAMED) {
        0 => shown,
        more => format!("{shown} and {more} more"),
    }
}

impl fmt::Display for Keep {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotRecorded => f.write_str("no record names it as a Builder's worktree"),
            Self::NotABuilders => f.write_str("it is not a Builder's worktree"),
            Self::Elsewhere => f.write_str("it belongs to another project"),
            Self::OwnCheckout => f.write_str("it is the repository's own checkout"),
            Self::ShiftBranch(branch) => write!(f, "it holds the shift's own branch {branch}"),
            Self::NotAWorktree => {
                f.write_str("the folder is not a worktree of the recorded repository")
            }
            Self::Unreachable(why) => write!(f, "its folder cannot be reached: {why}"),
            Self::Unfinished(command) => write!(f, "git {command} is not finished there"),
            Self::Occupied(by) => write!(f, "{OCCUPIED} {}", named(by)),
            Self::OtherBranch {
                recorded,
                found: Some(found),
            } => write!(f, "it is on branch {found}, not the recorded {recorded}"),
            Self::OtherBranch {
                recorded,
                found: None,
            } => write!(f, "it is on no branch, not the recorded {recorded}"),
            Self::Locked(None) => f.write_str("it is locked in Git"),
            Self::Locked(Some(why)) => write!(f, "it is locked in Git: {why}"),
            Self::InUse(by) => write!(f, "still used by {}", named(by)),
            Self::Waiting(pending) => pending.fmt(f),
            Self::NotMerged { commit, into } => write!(f, "commit {commit} is not in {into}"),
            Self::Changed(files) => {
                write!(
                    f,
                    "it holds changes that are not committed: {}",
                    named(files)
                )
            }
            Self::Unchecked(files) => write!(
                f,
                "it holds files Git was told not to check for changes: {}",
                named(files)
            ),
            Self::Ignored(files) => write!(
                f,
                "it holds ignored files that may exist nowhere else: {}",
                named(files)
            ),
            Self::CopyChanged(files) => write!(
                f,
                "it holds copied files that differ from those in your checkout: {}",
                named(files)
            ),
            Self::Submodules(paths) => write!(
                f,
                "it has submodules, which Git removes only by force: {}",
                named(paths)
            ),
            Self::Unreadable(why) => write!(f, "its state could not be read: {why}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_list_of_files_is_named_in_part_and_counted() {
        let files: Vec<String> = (1..=7).map(|n| format!("f{n}")).collect();
        let said = Keep::Ignored(files).to_string();
        assert!(said.ends_with("f1, f2, f3, f4, f5 and 2 more"), "{said}");
    }

    #[test]
    fn every_command_names_where_it_runs() {
        let at = Place {
            path: "/w/a b",
            repository: "/r",
            branch: "later-builder-aa11",
            shift: "later",
            item: "aa11",
            filed: false,
        };
        let submodules = Keep::Submodules(vec!["sub".into()]).next(&at);
        assert!(
            submodules.ends_with("`git -C \"/r\" worktree remove --force \"/w/a b\"`"),
            "{submodules}"
        );
        let merge = Keep::NotMerged {
            commit: "c".into(),
            into: "later".into(),
        };
        assert!(merge
            .next(&at)
            .starts_with("`ns integrate --shift later --item aa11`"));
        let filed = Place { filed: true, ..at };
        assert!(
            !merge.next(&filed).contains("ns "),
            "{}",
            merge.next(&filed)
        );
    }
}
