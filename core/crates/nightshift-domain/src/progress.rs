//! Whether a shift's work moved between two looks at it.
//!
//! A [`Snapshot`] is what one look saw: the items worked off, the evidence checkpoints, what the
//! agents wrote in each receipt, the snags and log lines they added, and the tip of every branch
//! the shift owns, one entry for each agent and repository. [`since`] compares two of them.
//! Only something new is progress: an entry that was not there before, or a commit the branch did
//! not hold. A source that could not be read is kept apart with its reason, so a failed look is
//! never taken for an idle agent.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde_json::{json, Map, Value};

use crate::punch::{self, ItemState};

/// How much of a digest tells two entries apart, in hex characters.
const DIGEST_LEN: usize = 16;

/// Where progress shows.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Source {
    /// The punch list's items that are no longer open.
    Items,
    /// The findings ledger's checkpoints.
    Checkpoints,
    /// The snag log's entries.
    Snags,
    /// The lines agents wrote in the shift log.
    Log,
    /// What the agents wrote in the receipt of this item, named by its id or its label.
    Receipt(String),
    /// The branch a shift or one of its agents works on in one repository.
    Branch {
        /// The shift or agent the branch belongs to.
        owner: String,
        /// The repository's name; empty for the only one.
        repository: String,
    },
}

const RECEIPT: &str = "receipt/";
const BRANCH: &str = "branch/";

impl Source {
    /// The name a saved snapshot keeps it under.
    fn key(&self) -> String {
        match self {
            Self::Items => "items".to_owned(),
            Self::Checkpoints => "checkpoints".to_owned(),
            Self::Snags => "snags".to_owned(),
            Self::Log => "log".to_owned(),
            Self::Receipt(item) => format!("{RECEIPT}{item}"),
            Self::Branch { owner, repository } => format!("{BRANCH}{owner}/{repository}"),
        }
    }

    fn parse(key: &str) -> Option<Self> {
        Some(match key {
            "items" => Self::Items,
            "checkpoints" => Self::Checkpoints,
            "snags" => Self::Snags,
            "log" => Self::Log,
            _ => {
                if let Some(item) = key.strip_prefix(RECEIPT) {
                    return Some(Self::Receipt(item.to_owned()));
                }
                let (owner, repository) = key.strip_prefix(BRANCH)?.split_once('/')?;
                Self::Branch {
                    owner: owner.to_owned(),
                    repository: repository.to_owned(),
                }
            }
        })
    }
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Items => f.write_str("the punch list"),
            Self::Checkpoints => f.write_str("the evidence checkpoints"),
            Self::Snags => f.write_str("the snag log"),
            Self::Log => f.write_str("the shift log"),
            Self::Receipt(item) => write!(f, "the receipt of item {item}"),
            Self::Branch { owner, repository } => {
                write!(f, "the commits of {owner}")?;
                if repository.is_empty() {
                    Ok(())
                } else {
                    write!(f, " in {repository}")
                }
            }
        }
    }
}

/// Where a branch stood.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tip {
    /// The branch's name; empty when the checkout is on none.
    pub branch: String,
    /// Its last commit; empty before the first one.
    pub commit: String,
    /// The commit its owner started from, when that is recorded.
    pub base: String,
}

impl Tip {
    /// Whether its owner committed anything since it started.
    fn begun(&self) -> bool {
        !self.base.is_empty() && !self.commit.is_empty() && self.commit != self.base
    }
}

/// What one look saw of a source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seen {
    /// The entries there, each by an id or a digest.
    Entries(BTreeSet<String>),
    Tip(Tip),
}

/// What one look at a shift's work saw.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub read: BTreeMap<Source, Seen>,
    /// The sources that could not be read in full, each with what failed and what to do.
    pub unread: BTreeMap<Source, String>,
}

impl Snapshot {
    /// This look with what `before` saw of the sources it could not read, so what happens while
    /// a source is out of reach still shows as new once it is back.
    #[must_use]
    pub fn carrying(mut self, before: &Self) -> Self {
        for source in self.unread.keys() {
            if let (false, Some(seen)) = (self.read.contains_key(source), before.read.get(source)) {
                self.read.insert(source.clone(), seen.clone());
            }
        }
        self
    }

    /// The snapshot on one line.
    #[must_use]
    pub fn render(&self) -> String {
        let read: Map<String, Value> = self
            .read
            .iter()
            .map(|(source, seen)| {
                let value = match seen {
                    Seen::Entries(all) => json!(all),
                    Seen::Tip(t) => {
                        json!({"branch": t.branch, "commit": t.commit, "base": t.base})
                    }
                };
                (source.key(), value)
            })
            .collect();
        let unread: Map<String, Value> = self
            .unread
            .iter()
            .map(|(source, why)| (source.key(), json!(why)))
            .collect();
        json!({"read": read, "unread": unread}).to_string()
    }

    /// The snapshot a line holds; `None` when the line holds none.
    #[must_use]
    pub fn parse(line: &str) -> Option<Self> {
        let value: Value = serde_json::from_str(line).ok()?;
        let mut out = Self::default();
        for (key, seen) in value.get("read")?.as_object()? {
            let seen = if let Some(all) = seen.as_array() {
                Seen::Entries(
                    all.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect(),
                )
            } else {
                let field = |name: &str| seen[name].as_str().unwrap_or_default().to_owned();
                Seen::Tip(Tip {
                    branch: field("branch"),
                    commit: field("commit"),
                    base: field("base"),
                })
            };
            out.read.insert(Source::parse(key)?, seen);
        }
        for (key, why) in value.get("unread")?.as_object()? {
            out.unread
                .insert(Source::parse(key)?, why.as_str()?.to_owned());
        }
        Some(out)
    }
}

/// What moved between two looks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Progress {
    /// The sources that hold something new.
    pub advanced: BTreeSet<Source>,
    /// The sources that could not be read or compared, each with what failed and what to do.
    pub unread: BTreeMap<Source, String>,
    /// A source was read for the first time after looks that could not read it.
    first_read: bool,
}

impl Progress {
    /// Whether anything moved.
    #[must_use]
    pub fn moved(&self) -> bool {
        !self.advanced.is_empty()
    }

    /// Whether nothing moved and every source was there to say so.
    #[must_use]
    pub fn proven_still(&self) -> bool {
        !self.moved() && self.unread.is_empty() && !self.first_read
    }

    /// Whether `shift` itself moved: an item worked off or a commit on its own branches, which
    /// its agents, at work on their own, do not make.
    #[must_use]
    pub fn moved_by(&self, shift: &str) -> bool {
        self.advanced.iter().any(|source| match source {
            Source::Items => true,
            Source::Branch { owner, .. } => owner == shift,
            _ => false,
        })
    }
}

/// Whether the history of a commit holds another one, in the repository of a source: asked as
/// `(source, commit, other)`.
pub type Holds<'a> = dyn Fn(&Source, &str, &str) -> Result<bool, String> + 'a;

/// What moved from `before` to `now`.
#[must_use]
pub fn since(before: &Snapshot, now: &Snapshot, holds: &Holds<'_>) -> Progress {
    let mut out = Progress {
        unread: now.unread.clone(),
        ..Progress::default()
    };
    for (source, seen) in &now.read {
        let was = before.read.get(source);
        if was.is_none() && before.unread.contains_key(source) {
            out.first_read = true;
            continue;
        }
        match moved(source, was, seen, holds) {
            Ok(true) => {
                out.advanced.insert(source.clone());
            }
            Ok(false) => {}
            Err(why) => {
                out.unread.insert(source.clone(), why);
            }
        }
    }
    out
}

fn moved(
    source: &Source,
    was: Option<&Seen>,
    now: &Seen,
    holds: &Holds<'_>,
) -> Result<bool, String> {
    match (was, now) {
        (Some(Seen::Entries(was)), Seen::Entries(now)) => Ok(!now.is_subset(was)),
        (_, Seen::Entries(now)) => Ok(!now.is_empty()),
        (Some(Seen::Tip(was)), Seen::Tip(now)) => tip_moved(source, was, now, holds),
        (_, Seen::Tip(now)) => Ok(now.begun()),
    }
}

/// Whether a branch holds a commit it did not: a branch moved back to an older commit, or a
/// checkout switched to another line of work, holds none.
fn tip_moved(source: &Source, was: &Tip, now: &Tip, holds: &Holds<'_>) -> Result<bool, String> {
    if now.commit.is_empty() || now.commit == was.commit {
        return Ok(false);
    }
    if was.branch == now.branch {
        return Ok(was.commit.is_empty() || !holds(source, &was.commit, &now.commit)?);
    }
    if !now.base.is_empty() {
        return Ok(now.begun());
    }
    Ok(!was.commit.is_empty() && holds(source, &now.commit, &was.commit)?)
}

/// A short digest of `text`.
#[must_use]
pub fn digest(text: &str) -> String {
    let mut hex = punch::digest_bytes(text.as_bytes());
    hex.truncate(DIGEST_LEN);
    hex
}

/// The items of a punch list that are no longer open, by id, or by a digest of the label for one
/// without an id; only `item` when it is named.
#[must_use]
pub fn items(list: &str, item: Option<&str>) -> BTreeSet<String> {
    punch::items(list)
        .into_iter()
        .filter(|i| i.state != ItemState::Open && item.is_none_or(|id| id == i.id))
        .map(|i| {
            if i.id.is_empty() {
                digest(&i.label)
            } else {
                i.id
            }
        })
        .collect()
}

/// The ids of a findings ledger's checkpoints, in its order.
#[must_use]
pub fn checkpoints(ledger: &str) -> Vec<String> {
    ledger
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|v| v.get("domain").and_then(Value::as_str) == Some("checkpoint"))
        .filter_map(|v| {
            v.get("id")
                .map(|i| i.as_str().map_or_else(|| i.to_string(), str::to_owned))
        })
        .collect()
}

/// What the agents wrote in a receipt, as one entry; none when it holds only what the runtime
/// writes. Where its links lead is left out: the runtime points them anew when a receipt is
/// renamed.
#[must_use]
pub fn receipt(text: &str) -> BTreeSet<String> {
    let written = crate::receipt_sessions::model_lines(text);
    let mut words = String::with_capacity(written.len());
    let mut rest = written.as_str();
    while let Some(at) = rest.find("](") {
        words.push_str(&rest[..at + 2]);
        rest = &rest[at + 2..];
        rest = &rest[rest.find([')', '\n']).unwrap_or(rest.len())..];
    }
    words.push_str(rest);
    words
        .split_whitespace()
        .next()
        .map(|_| digest(&words))
        .into_iter()
        .collect()
}

/// The entries of a snag log, each by what it says before its disposition.
#[must_use]
pub fn snags(text: &str) -> BTreeSet<String> {
    crate::inbox::read(text)
        .keys()
        .iter()
        .map(|key| digest(key))
        .collect()
}

/// The lines of a shift log that agents wrote: the ones whose digest is not among the runtime's
/// own, `own`.
#[must_use]
pub fn log_lines(text: &str, own: &BTreeSet<String>) -> BTreeSet<String> {
    text.lines()
        .map(str::trim_end)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(digest)
        .filter(|d| !own.contains(d))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn branch(owner: &str, repository: &str) -> Source {
        Source::Branch {
            owner: owner.to_owned(),
            repository: repository.to_owned(),
        }
    }

    fn tip(branch: &str, commit: &str, base: &str) -> Seen {
        Seen::Tip(Tip {
            branch: branch.to_owned(),
            commit: commit.to_owned(),
            base: base.to_owned(),
        })
    }

    fn entries(all: &[&str]) -> Seen {
        Seen::Entries(all.iter().map(|e| (*e).to_owned()).collect())
    }

    fn look(read: Vec<(Source, Seen)>) -> Snapshot {
        Snapshot {
            read: read.into_iter().collect(),
            unread: BTreeMap::new(),
        }
    }

    /// History in which a commit holds every one named before it in the alphabet, except `x`,
    /// which stands alone, and `?`, which Git cannot find.
    fn history(_: &Source, commit: &str, other: &str) -> Result<bool, String> {
        if [commit, other].contains(&"?") {
            return Err("git could not say".to_owned());
        }
        Ok(commit != "x" && other != "x" && other <= commit)
    }

    #[test]
    fn a_commit_in_any_owned_repository_is_progress_of_that_branch_alone() {
        let (api, web) = (branch("night", "api"), branch("night", "web"));
        let before = look(vec![
            (api.clone(), tip("s", "a", "a")),
            (web.clone(), tip("s", "a", "a")),
        ]);
        let now = look(vec![
            (api, tip("s", "a", "a")),
            (web.clone(), tip("s", "b", "a")),
        ]);
        let p = since(&before, &now, &history);
        assert_eq!(p.advanced, BTreeSet::from([web]));
        assert!(since(&now, &now, &history).proven_still());
    }

    #[test]
    fn a_branch_moved_back_or_a_checkout_switched_away_is_no_new_commit() {
        let at = |branch_name: &str, commit: &str| {
            look(vec![(branch("night", ""), tip(branch_name, commit, ""))])
        };
        assert!(since(&at("s", "c"), &at("s", "a"), &history).proven_still());
        assert!(since(&at("s", "c"), &at("other", "x"), &history).proven_still());
        assert!(since(&at("s", "c"), &at("s", "x"), &history).moved());
        assert!(since(&at("s", "c"), &at("next", "d"), &history).moved());
        assert!(since(&at("s", ""), &at("s", "a"), &history).moved());
        let lost = since(&at("s", "?"), &at("s", "a"), &history);
        assert!(!lost.moved() && !lost.proven_still(), "{lost:?}");
    }

    #[test]
    fn an_agent_that_just_started_is_progress_only_once_it_committed() {
        let before = look(vec![]);
        let started = look(vec![(branch("night-builder-ab12", ""), tip("b", "a", "a"))]);
        assert!(since(&before, &started, &history).proven_still());
        let committed = look(vec![(branch("night-builder-ab12", ""), tip("b", "b", "a"))]);
        let p = since(&before, &committed, &history);
        assert!(p.moved() && !p.moved_by("night"));
        assert!(p.moved_by("night-builder-ab12"));
    }

    #[test]
    fn a_source_out_of_reach_proves_nothing_and_what_it_gained_shows_once_it_is_back() {
        let before = look(vec![(Source::Snags, entries(&["one"]))]);
        let mut lost = look(vec![]);
        lost.unread.insert(Source::Snags, "no permission".into());
        let p = since(&before, &lost, &history);
        assert!(!p.moved() && !p.proven_still());
        let kept = lost.clone().carrying(&before);
        let back = look(vec![(Source::Snags, entries(&["one", "two"]))]);
        assert!(since(&kept, &back, &history).moved());
        // Never read before: nothing to compare with, so neither moved nor still.
        let p = since(&lost, &back, &history);
        assert!(!p.moved() && !p.proven_still());
    }

    #[test]
    fn a_saved_look_reads_back_as_it_was() {
        let mut s = look(vec![
            (Source::Items, entries(&["ab12"])),
            (
                Source::Receipt("3. Fix a/b".into()),
                entries(&["0011223344556677"]),
            ),
            (branch("night", "web"), tip("feat/x", "b", "a")),
            (Source::Log, entries(&[])),
        ]);
        s.unread
            .insert(Source::Checkpoints, "a \"quoted\" reason".into());
        assert_eq!(Snapshot::parse(&s.render()), Some(s));
        assert_eq!(Snapshot::parse("3:abc:none"), None);
    }

    #[test]
    fn only_what_an_agent_wrote_changes_a_receipt() {
        let written = "# 1. Fix it\n\nThe parser [test](./01-fix-ab12/a.png) passes.\n";
        let drawn = "# 1. Fix it now\n\nRenamed from 1. Fix it on 2026-12-20.\n\n<!-- nightshift:nav -->\n[x](y)\n<!-- /nightshift:nav -->\n\n<!-- usage -->\n**Tokens:** 5\n<!-- /usage -->\n\nThe parser [test](./01-fix-it-now-ab12/a.png) passes.\n\n<!-- commands -->\n## What ran\n\n| `ls` |\n<!-- /commands -->\n\n<!-- item: 1. Fix it now -->\n";
        assert_eq!(receipt(written), receipt(drawn));
        assert_ne!(receipt(written), receipt(&format!("{written}More.\n")));
        assert!(receipt("# 1. Fix it\n\n<!-- usage -->\nx\n<!-- /usage -->\n").is_empty());
    }

    #[test]
    fn the_runtimes_own_log_lines_are_left_out() {
        let text = "# Shift Log\n10:00 · watchman armed\n10:01 · cycle 1 · 3 found\n";
        let own = BTreeSet::from([digest("10:00 · watchman armed")]);
        assert_eq!(
            log_lines(text, &own),
            BTreeSet::from([digest("10:01 · cycle 1 · 3 found")])
        );
    }

    #[test]
    fn a_disposition_is_no_new_snag() {
        let open = snags("# Snags\n\n- Broken link\n");
        assert_eq!(
            open,
            snags("# Snags\n\n- Broken link · fixed in abc · 2026-12-20\n")
        );
        assert!(open.is_subset(&snags("# Snags\n\n- Broken link\n- Slow page\n")));
    }
}
