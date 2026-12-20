//! Why a Builder's worktree stays, in words a person can read, and which ignored files a build
//! makes again and so never hold one.

use std::fmt;

/// What still needs a worktree after its work was merged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pending {
    Review,
    Decision,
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
    /// Ignored files that no build makes again, as far as their names tell.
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
    /// Whether this passes by itself as the shift goes on, so nobody has to act on it.
    #[must_use]
    pub fn passes(&self) -> bool {
        matches!(
            self,
            Self::InUse(_)
                | Self::Waiting(
                    Pending::Review
                        | Pending::Decision
                        | Pending::Retry
                        | Pending::Tick
                        | Pending::Merge(_)
                        | Pending::SetOff
                )
        )
    }
}

/// How many files a sentence names before it counts the rest.
const NAMED: usize = 5;

fn named(files: &[String]) -> String {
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
                "it has submodules, which Git removes only by force ({}); make sure their commits are pushed, then remove it with git worktree remove --force",
                named(paths)
            ),
            Self::Unreadable(why) => write!(f, "its state could not be read: {why}"),
        }
    }
}

/// Folders that package managers, compilers and test tools fill and can fill again.
const BUILD_FOLDERS: [&str; 24] = [
    "target",
    "node_modules",
    "dist",
    "build",
    ".next",
    ".nuxt",
    ".output",
    ".svelte-kit",
    ".angular",
    ".astro",
    ".turbo",
    ".vite",
    ".parcel-cache",
    ".gradle",
    ".dart_tool",
    "__pycache__",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
    ".tox",
    ".venv",
    "coverage",
    ".nyc_output",
    ".eggs",
];

/// Files the same tools and the desktop write beside a person's own.
const BUILD_FILES: [&str; 5] = [
    ".DS_Store",
    "Thumbs.db",
    ".eslintcache",
    ".coverage",
    "next-env.d.ts",
];
const BUILD_ENDINGS: [&str; 2] = [".pyc", ".tsbuildinfo"];

/// Whether an ignored entry, as Git lists it (a folder ends in `/`), is build output. Only its own
/// name counts: a file listed by itself inside a `build` folder may be a person's.
#[must_use]
pub fn is_build_output(entry: &str) -> bool {
    let name = |path: &str| path.rsplit('/').next().unwrap_or_default().to_owned();
    if let Some(folder) = entry.strip_suffix('/') {
        return BUILD_FOLDERS.contains(&name(folder).as_str());
    }
    let file = name(entry);
    BUILD_FILES.contains(&file.as_str()) || BUILD_ENDINGS.iter().any(|end| file.ends_with(end))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_a_build_makes_again_is_build_output() {
        for entry in [
            "target/",
            "app/node_modules/",
            "src/__pycache__/",
            "a/b.pyc",
            ".DS_Store",
        ] {
            assert!(is_build_output(entry), "{entry}");
        }
        for entry in [
            ".env",
            ".env.local",
            "build/local.cfg",
            "dist/.env",
            "target/notes/",
            "data/",
            "target",
            "key.pem",
        ] {
            assert!(!is_build_output(entry), "{entry}");
        }
    }

    #[test]
    fn a_long_list_of_files_is_named_in_part_and_counted() {
        let files: Vec<String> = (1..=7).map(|n| format!("f{n}")).collect();
        let said = Keep::Ignored(files).to_string();
        assert!(said.ends_with("f1, f2, f3, f4, f5 and 2 more"), "{said}");
    }
}
