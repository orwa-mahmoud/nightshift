//! Starting a Reviewer or a Judge: it reads the work where it is, in a checkout it borrows, with a
//! session and a record of its own and no checkout or branch.

use std::path::{Path, PathBuf};

use crate::checkout::checkouts;
use crate::checkout::revision;
use crate::crew::agents;
use crate::crew::integration;
use crate::crew::reading;
use crate::crew::review_record;
use crate::crew::review_rounds::{self, Next};
use crate::project::site::Site;
use nightshift_domain::agent_line;
use nightshift_domain::reading::Read;
use nightshift_domain::reviewers::Agreement;
use nightshift_domain::shift_records::AgentRole;

use super::worktrees::remove;
use super::Agent;

/// What a reader reads, and which review it is when it makes one.
pub(super) struct Plan {
    pub role: AgentRole,
    pub reads: Vec<Read>,
    /// `None` for a Judge.
    pub next: Option<Next>,
}

fn unread(why: &str) -> u8 {
    super::super::refuse(
        &format!("reading {why}"),
        Some("bring back or commit what it names, then run this again"),
    )
}

/// The review that is asked for next of the item whose receipt is `receipt`, and what it reads.
fn next(parent: &Site, of: (&str, &str), receipt: &str) -> Result<(Next, Vec<Read>), u8> {
    let who = review_rounds::reviewers(parent, of.1);
    if let Err(unknown) = &who.agreement {
        return Err(super::super::refuse(
            &format!("review {unknown}"),
            Some("write it that way in the plan's `Reviewing:` line, then run this again"),
        ));
    }
    if let Err(unknown) = &who.limits {
        return Err(super::super::refuse(
            &format!("review {unknown}"),
            Some("write it that way in the plan's `Review rounds:` line, then run this again"),
        ));
    }
    let (next, reads) =
        review_rounds::next(parent, of, receipt, &who).map_err(|why| unread(&why))?;
    if let Some(hard) = who.spent_at(next.turn.round) {
        let item = of.1;
        return Err(super::super::refuse(
            &format!("review item {item} had its {hard} rounds of review, the most its plan allows"),
            Some(&format!(
                "settle what is left yourself: fix each open finding or leave it as it is, say which with `ns review set-aside --item {item} --review <n> --finding <n> --why \"<reason>\"`, then run `ns integrate --item {item}`"
            )),
        ));
    }
    Ok((next, reads))
}

/// Whose turn it is to review `item`, before that turn is taken. Work that cannot be read now is
/// refused then.
pub(super) fn turn(parent: &Site, item: &str, receipt: &str) -> usize {
    let who = review_rounds::reviewers(parent, item);
    let shift = parent.selected_shift().unwrap_or_default();
    review_rounds::next(parent, (&shift, item), receipt, &who)
        .map_or(1, |(next, _)| next.turn.reviewer)
}

/// What a reader in `role` reads now. A review is Reviewer `reviewer`'s, whose agent is settled.
pub(super) fn plan(
    parent: &Site,
    of: (&str, &str),
    receipt: &str,
    (role, reviewer): (AgentRole, usize),
) -> Result<Plan, u8> {
    let AgentRole::Review(_) = role else {
        return Ok(Plan {
            role,
            reads: reading::for_judge(parent, of.0, of.1).map_err(|why| unread(&why))?,
            next: None,
        });
    };
    let (next, reads) = next(parent, of, receipt)?;
    if next.turn.reviewer != reviewer {
        return Err(super::super::refuse(
            &format!("review another start took the turn of Reviewer {reviewer} meanwhile"),
            Some("run this again for the next Reviewer"),
        ));
    }
    Ok(Plan {
        role: AgentRole::Review(next.number),
        reads,
        next: Some(next),
    })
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
                Some(&super::super::write_again(&self.site)),
            )
        };
        for r in self.reads.iter().filter(|r| r.owner == self.shift()) {
            if matches!(revision::dirty(Path::new(&r.path)), Ok(true)) {
                println!(
                    "warn reading {} holds edits that are not committed; commit the item before its review, so the next item's edits stay apart from what is read",
                    r.path
                );
            }
        }
        let folder = reading::borrow(&self.site, &self.reads).map_err(unwritten)?;
        if let Some(next) = self.next {
            let of = review_rounds::reviewers(&self.parent, &self.o.item)
                .numbers
                .len();
            review_record::open(
                &self.parent,
                (&self.receipt, &self.label),
                (next.number, next.turn, of),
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
        self.next.map(|next| next.number)
    }

    /// Which of several Reviewers this is, and what their verdicts come to; empty for one alone.
    fn among_reviewers(&self) -> String {
        let who = review_rounds::reviewers(&self.parent, &self.o.item);
        let (Some(next), Ok(way), true) = (self.next, &who.agreement, who.are_several()) else {
            return String::new();
        };
        let comes_to = match way {
            Agreement::Coordinator => "Each finding is then fixed, or set aside by the Coordinator with a reason.",
            Agreement::Majority => "You vote with your verdict: the work is taken when more than half of you approve, and a finding of yours that is open is a vote against it.",
            Agreement::Everyone => "You vote with your verdict: the work is taken when all of you approve, and a finding of yours that is open is a vote against it.",
        };
        format!(
            " You are Reviewer {} of {} in round {} of this item's review. Read the work for yourself, without the pages of the others' reviews in this round. {comes_to}",
            next.turn.reviewer,
            who.numbers.len(),
            next.turn.round
        )
    }

    /// What the plan has a Reviewer told once the item is past its soft limit of rounds; empty before.
    fn wrap_up(&self) -> String {
        let who = review_rounds::reviewers(&self.parent, &self.o.item);
        self.next
            .and_then(|next| who.wrap_up(next.turn.round))
            .map_or_default(|said| format!(" {said}"))
    }

    /// Whether review `number` of the item was made in a round before this one.
    fn is_of_earlier_round(&self, number: u32) -> bool {
        let page = review_record::page(&self.parent, &self.receipt, number);
        self.next
            .is_some_and(|next| page.turn_of(number).round < next.turn.round)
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

    /// Whose work a checkout holds: the shift's own, or the agent's that made it.
    fn owner_words(&self, owner: &str) -> String {
        if owner == self.shift() {
            format!("the shift {owner}")
        } else {
            agent_line::words(owner)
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
                    self.owner_words(&r.owner)
                )
            })
            .collect()
    }

    /// What a Reviewer is told.
    pub(super) fn review_prompt(&self) -> String {
        let (you, item) = (self.you(), &self.o.item);
        let begin = if self.resume {
            " You are resuming that review."
        } else {
            ""
        };
        let page = self.review_page().unwrap_or_default();
        let open: Vec<String> = integration::open_findings(
            &self.parent,
            (
                &self.shift(),
                self.reads.first().map_or("", |r| &r.owner),
                item,
            ),
        )
        .iter()
        // What another Reviewer found in this round is for that one to say.
        .filter(|o| self.is_of_earlier_round(o.review))
        .map(|o| format!("{}.{} {}", o.review, o.finding.number, o.finding.what))
        .collect();
        let earlier = if open.is_empty() {
            String::new()
        } else {
            format!(" Check each finding still open from an earlier review, and record again one that still stands: {}.", open.join("; "))
        };
        format!(
            "{you}.{begin}{}{} As the Agents section of the nightshift skill says, read the item with ns punch-list item {item}, its receipt and any evidence, and the changes that made it, where they are: {}. Include staged, unstaged and new files. Those checkouts belong to others: change no file in them, and do not commit, switch branch, stash or clean there. Record each finding with `ns review finding --item {item} --what \"<the problem and where>\"`, adding --serious when the work must not go in with it, and add it to the shift's snags with `ns snag add \"<the problem>\" --item {item}`. Anything else worth saying goes on the review's page, {}.{earlier} When you have read it all, also when you found nothing, give the verdict with `ns review finish --item {item}`: without it the review counts for nothing. Then stop.",
            self.among_reviewers(),
            self.wrap_up(),
            self.places().join("; "),
            page.display()
        )
    }

    /// What a Judge is told of where the candidates are.
    pub(super) fn judge_places(&self) -> String {
        self.places().join("; ")
    }
}
