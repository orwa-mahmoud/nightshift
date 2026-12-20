//! Which commits a Builder made, read from the history its branch shares with the shift's and from
//! the log Git keeps of every commit its worktree stood on.

use std::collections::{HashMap, HashSet};

/// The commits past the one a Builder began at, each with its parents.
#[derive(Debug, Default)]
pub struct Graph {
    parents: HashMap<String, Vec<String>>,
}

impl Graph {
    /// Reads what `git rev-list --parents` prints.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let parents = text
            .lines()
            .filter_map(|line| {
                let mut words = line.split_whitespace().map(str::to_owned);
                Some((words.next()?, words.collect()))
            })
            .collect();
        Self { parents }
    }

    /// The branch's own line: the commits reached from `tip` by first parents alone.
    fn line(&self, tip: &str) -> HashSet<&str> {
        let mut out = HashSet::new();
        let mut at = self.parents.get_key_value(tip);
        while let Some((commit, parents)) = at {
            if !out.insert(commit.as_str()) {
                break;
            }
            at = parents.first().and_then(|p| self.parents.get_key_value(p));
        }
        out
    }

    /// Every commit reached from `from`.
    fn reached(&self, from: &str) -> HashSet<&str> {
        let mut out = HashSet::new();
        let mut next = vec![from];
        while let Some(at) = next.pop() {
            let Some((commit, parents)) = self.parents.get_key_value(at) else {
                continue;
            };
            if out.insert(commit.as_str()) {
                next.extend(parents.iter().map(String::as_str));
            }
        }
        out
    }

    /// What the shift's branch at `shift` holds that the Builder whose branch is at `tip` did not
    /// make: the Coordinator's own commits, and those other Builders' merges brought in.
    fn of_others(&self, shift: &str, tip: &str) -> HashSet<&str> {
        let (ours, theirs) = (self.line(shift), self.line(tip));
        let mut out = HashSet::new();
        for commit in &ours {
            let (first, merged) = match self.parents[*commit].as_slice() {
                [first, merged @ ..] if !merged.is_empty() => (first, merged),
                _ => {
                    out.insert(*commit);
                    continue;
                }
            };
            let before = self.reached(first);
            for parent in merged {
                let parent = parent.as_str();
                if !theirs.contains(parent) || ours.contains(parent) {
                    out.extend(self.reached(parent).difference(&before));
                }
            }
        }
        out
    }

    /// The commits the Builder whose branch is at `tip` made, merges left out. `made` are those its
    /// worktree's own log says were made there, whatever the shift's history looks like.
    #[must_use]
    pub fn built(&self, shift: &str, tip: &str, made: &HashSet<String>) -> HashSet<String> {
        let others = self.of_others(shift, tip);
        self.reached(tip)
            .into_iter()
            .filter(|c| self.parents[*c].len() < 2)
            .filter(|c| made.contains(*c) || !others.contains(c))
            .map(str::to_owned)
            .collect()
    }
}

/// The commits a worktree stood on, the last first, each with what was done.
#[derive(Debug, Default)]
pub struct Log(Vec<(String, String)>);

/// What became of a commit the worktree left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fate {
    /// The worktree is on it, or went elsewhere and left it as it was.
    Left,
    /// It was taken back with a reset.
    TakenBack,
    /// It was amended or rebased, so another commit holds its work.
    Replaced,
}

/// What opens the log's words for a step that makes a commit.
const MAKES: [&str; 6] = ["commit", "cherry-pick", "revert", "merge", "pull", "am"];

impl Log {
    /// Reads what `git reflog show --format=%H%x09%gs` prints.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        Self(
            text.lines()
                .filter_map(|l| l.split_once('\t'))
                .map(|(commit, what)| (commit.to_owned(), what.to_owned()))
                .collect(),
        )
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The commits that were made in the worktree.
    #[must_use]
    pub fn made(&self) -> HashSet<String> {
        let makes = |what: &str| {
            let done = what.split(':').next().unwrap_or_default();
            let verb = done.split(' ').next().unwrap_or_default();
            let rebased =
                verb == "rebase" && !done.contains("(start)") && !done.contains("(abort)");
            !what.ends_with("Fast-forward") && (MAKES.contains(&verb) || rebased)
        };
        self.0
            .iter()
            .filter(|(_, what)| makes(what))
            .map(|(commit, _)| commit.clone())
            .collect()
    }

    /// What became of `commit` after the worktree last stood on it.
    #[must_use]
    pub fn fate(&self, commit: &str) -> Fate {
        let at = self.0.iter().position(|(c, _)| c == commit);
        let next = at.and_then(|n| self.0.get(n.checked_sub(1)?));
        match next.map(|(_, what)| what.as_str()) {
            Some(what) if what.starts_with("reset") => Fate::TakenBack,
            Some(what) if what.starts_with("rebase") || what.starts_with("commit (amend)") => {
                Fate::Replaced
            }
            _ => Fate::Left,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn built(graph: &str, shift: &str, tip: &str, made: &[&str]) -> Vec<String> {
        let made = made.iter().map(|c| (*c).to_owned()).collect();
        let mut all: Vec<String> = Graph::parse(graph)
            .built(shift, tip, &made)
            .into_iter()
            .collect();
        all.sort();
        all
    }

    #[test]
    fn a_builder_that_caught_up_with_the_shift_made_only_its_own_commits() {
        // c1 is the Coordinator's, b1 another Builder's, merged as m1. This Builder made a1, was
        // merged as m2, caught up as u1 and made a2.
        let graph = "c1 base\nb1 base\nm1 c1 b1\na1 base\nm2 m1 a1\nu1 a1 m2\na2 u1\n";
        assert_eq!(built(graph, "m2", "a2", &[]), ["a1", "a2"]);
        // Merged again, and before anything of it was merged.
        let merged = format!("{graph}m3 m2 a2\n");
        assert_eq!(built(&merged, "m3", "a2", &[]), ["a1", "a2"]);
        assert_eq!(
            built("c1 base\na1 base\nu1 a1 c1\n", "c1", "u1", &[]),
            ["a1"]
        );
    }

    #[test]
    fn a_branch_moved_up_to_the_shift_takes_none_of_its_commits() {
        // Nothing of its own yet, then one commit on top.
        let graph = "c1 base\nb1 base\nm1 c1 b1\n";
        assert_eq!(built(graph, "m1", "m1", &[]), Vec::<String>::new());
        assert_eq!(built(&format!("{graph}a1 m1\n"), "m1", "a1", &[]), ["a1"]);
        // Moved into the shift without a merge, its own log still says who made it.
        assert_eq!(built("a1 base\n", "a1", "a1", &["a1"]), ["a1"]);
    }

    #[test]
    fn work_the_builder_merged_from_its_own_side_branch_is_its_own() {
        let graph = "a1 base\ns1 base\nu1 a1 s1\nc1 base\n";
        assert_eq!(built(graph, "c1", "u1", &[]), ["a1", "s1"]);
    }

    #[test]
    fn the_log_of_a_worktree_says_what_was_made_there_and_what_became_of_it() {
        let log = Log::parse(
            "f\tcheckout: moving from d to main\nd\tcommit: on no branch\nb\tcheckout: moving from main to b\nb\treset: moving to HEAD~1\nc\tcommit: taken back\nb\tcommit (amend): better\na\tcommit: first\nz\tmerge later: Fast-forward\n",
        );
        let mut made: Vec<String> = log.made().into_iter().collect();
        made.sort();
        assert_eq!(made, ["a", "b", "c", "d"]);
        assert_eq!(log.fate("d"), Fate::Left);
        assert_eq!(log.fate("c"), Fate::TakenBack);
        assert_eq!(log.fate("a"), Fate::Replaced);
        assert_eq!(log.fate("f"), Fate::Left, "where it stands");
    }
}
