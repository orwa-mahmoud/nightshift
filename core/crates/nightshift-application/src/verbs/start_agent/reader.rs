//! Starting a Reviewer or a Judge: it reads the work where it is, in a checkout it borrows, with a
//! session and a record of its own and no checkout or branch.

use std::path::{Path, PathBuf};

use nightshift_domain::reading::Read;
use nightshift_domain::run_records::{agent_run_name, AgentRole};
use nightshift_infra::site::Site;
use nightshift_infra::{agents, checkouts, integration, judging, reading, review_record};

use super::{remove, Agent};

/// What a reader in `role` reads, and the role with its review's number: a review that was cut
/// short goes on in its own record while the work is as it was, and any other is a new one.
pub(super) fn plan(
    parent: &Site,
    shift: &str,
    item: &str,
    receipt: &str,
    role: AgentRole,
) -> Result<(AgentRole, Vec<Read>), String> {
    let AgentRole::Review(_) = role else {
        return Ok((role, reading::for_judge(parent, shift, item)?));
    };
    let reads = reading::for_review(parent, shift, item, receipt)?;
    let number = match reading::reviews(parent, shift, item).last() {
        None => 1,
        Some(&last) => {
            let name = agent_run_name(shift, AgentRole::Review(last), item);
            let before = reading::of(&parent.for_shift(&name));
            let decided = review_record::page(parent, receipt, last).verdict.is_some();
            let goes_on = agents::busy(parent, &name)
                || !decided && !reading::finished(parent, &name) && unchanged(&before, &reads);
            last + u32::from(!goes_on)
        }
    };
    Ok((AgentRole::Review(number), reads))
}

/// Whether the same checkouts hold the same files.
fn unchanged(before: &[Read], now: &[Read]) -> bool {
    !before.is_empty()
        && before.len() == now.len()
        && before
            .iter()
            .zip(now)
            .all(|(a, b)| a.path == b.path && a.revision.same_files(&b.revision))
}

/// The Builder still writing in one of `reads`, so nobody can read it yet.
pub(super) fn writer<'a>(parent: &Site, shift: &str, reads: &'a [Read]) -> Option<&'a str> {
    reads
        .iter()
        .map(|r| r.owner.as_str())
        .find(|owner| *owner != shift && agents::busy(parent, owner))
}

/// The agents reading the checkouts of the agent `name`, which must not change meanwhile.
pub(super) fn readers_of(parent: &Site, shift: &str, name: &str) -> Vec<String> {
    let own = checkouts::recorded(&parent.for_shift(name)).unwrap_or_default();
    let paths: Vec<&Path> = own.iter().map(|c| c.worktree.path.as_path()).collect();
    reading::readers(parent, shift, &paths)
}

impl Agent<'_> {
    /// Record what the reader reads, with a page for what a review finds, and say where it is.
    pub(super) fn borrow(&self) -> Result<PathBuf, u8> {
        let unwritten = |e: std::io::Error| {
            self.undo();
            super::super::refuse(
                &format!("reading the record of what it reads was not written: {e}"),
                Some("check that .nightshift/ is writable, then run this again"),
            )
        };
        let folder = reading::borrow(&self.site, &self.reads).map_err(unwritten)?;
        if let Some(number) = self.review() {
            review_record::open(
                &self.parent,
                (&self.receipt, &self.label),
                number,
                &self.who(),
                &self.reads,
            )
            .map_err(unwritten)?;
        }
        for line in self.places() {
            super::ok(&format!("reading {line}"));
        }
        Ok(folder)
    }

    /// Which review of its item this is; `None` for an agent that makes none.
    pub(super) fn review(&self) -> Option<u32> {
        match self.role {
            AgentRole::Review(n) => Some(n),
            _ => None,
        }
    }

    /// The page its review is written to.
    fn review_page(&self) -> Option<PathBuf> {
        Some(review_record::file(
            &self.parent,
            &self.receipt,
            self.review()?,
        ))
    }

    /// Takes the page of a review that never started back.
    pub(super) fn drop_page(&self) {
        if let Some(page) = self.review_page() {
            remove(&page);
            if let Some(dir) = page.parent() {
                super::remove_empty(dir);
            }
        }
    }

    /// Each checkout it reads: where, whose, and at which commit.
    fn places(&self) -> Vec<String> {
        self.reads
            .iter()
            .map(|r| {
                let name = if r.repository.is_empty() {
                    String::new()
                } else {
                    format!("{}: ", r.repository)
                };
                let since = checkouts::recorded(&self.parent.for_shift(&r.owner))
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|_| r.owner != self.shift())
                    .find(|c| c.repository == r.repository)
                    .map_or_default(|c| {
                        let base: String = c.worktree.base.chars().take(7).collect();
                        format!(", its changes start after {base}")
                    });
                format!(
                    "{name}{} at commit {}, the work of {}{since}",
                    r.path,
                    r.revision.short(),
                    r.owner
                )
            })
            .collect()
    }

    /// What a Reviewer is told.
    pub(super) fn review_prompt(&self, snags: &str) -> String {
        let (name, item, shift) = (&self.name, &self.o.item, self.shift());
        let begin = if self.resume {
            ", resuming that review"
        } else {
            ""
        };
        let page = self.review_page().unwrap_or_default();
        // A custom agent is started with nothing that names its project or its run.
        let reach = if self.o.custom.is_empty() {
            String::new()
        } else {
            judging::reach(self.parent.workspace(), name)
        };
        let open: Vec<String> = integration::open_findings(
            &self.parent,
            (&shift, self.reads.first().map_or("", |r| &r.owner), item),
        )
        .iter()
        .map(|o| format!("{}.{} {}", o.review, o.finding.number, o.finding.what))
        .collect();
        let earlier = if open.is_empty() {
            String::new()
        } else {
            format!(" Check each finding still open from an earlier review, and record again one that still stands: {}.", open.join("; "))
        };
        format!(
            "Nightshift reviewer: you are run {name}, the reviewer of item {item} of the shift {shift}{begin}, as the Helpers section of the nightshift skill says. Read the item with ns punch-list item {item}, its receipt and any evidence, and the changes that made it, where they are: {}. Include staged, unstaged and new files. Those checkouts belong to others: change no file in them, and do not commit, switch branch, stash or clean there. Record each finding with `ns review finding --item {item}{reach} --what \"<the problem and where>\"`, adding --serious when the work must not go in with it, and append it to the shift's snag log, {snags}. Anything else worth saying goes on the review's page, {}.{earlier} When you have read it all, also when you found nothing, give the verdict with `ns review finish --item {item}{reach}`: without it the review counts for nothing. Then stop.",
            self.places().join("; "),
            page.display()
        )
    }

    /// What a Judge is told of where the candidates are.
    pub(super) fn judge_places(&self) -> String {
        self.places().join("; ")
    }
}
