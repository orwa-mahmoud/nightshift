//! The rounds of an item's review. In a round every Reviewer of the item reads the same work once;
//! once all of them gave a verdict, or the work changed under one, the next review begins a new one.

use nightshift_domain::plan_records::reviewers_of;
use nightshift_domain::reading::Read;
use nightshift_domain::review_page::{Turn, Verdict};
use nightshift_domain::reviewers::{Counted, Reviewers};
use nightshift_domain::shift_records::{agent_name, AgentRole};

use crate::crew::agents;
use crate::crew::integration;
use crate::crew::reading;
use crate::crew::review_record;
use crate::project::site::Site;

/// Who reviews `item` and how they agree, as the punch list says it now.
#[must_use]
pub fn reviewers(site: &Site, item: &str) -> Reviewers {
    reviewers_of(&crate::shift::punch_file::text(site), item)
}

/// One review of an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Review {
    /// Its number among all the reviews of the item, from 1.
    pub number: u32,
    pub turn: Turn,
    pub verdict: Option<Verdict>,
}

/// Every review of `item`, whose receipt is `base`, in the order they were asked for.
#[must_use]
pub fn all(site: &Site, (shift, item): (&str, &str), base: &str) -> Vec<Review> {
    reading::reviews(site, shift, item)
        .into_iter()
        .map(|number| {
            let page = review_record::page(site, base, number);
            Review {
                number,
                turn: page.turn_of(number),
                verdict: page.verdict,
            }
        })
        .collect()
}

/// The vote of the last round of `item`, whose receipt is `base`, where it went against the work.
#[must_use]
pub fn against(site: &Site, of: (&str, &str), base: &str) -> Option<Counted> {
    let all: Vec<_> = all(site, of, base)
        .iter()
        .map(|r| (r.turn, r.verdict))
        .collect();
    let rounds = reviewers(site, of.1).rounds(&all);
    rounds.last()?.votes.filter(|votes| !votes.passed)
}

/// The review that is asked for next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Next {
    pub number: u32,
    pub turn: Turn,
}

/// Which review of `item` comes next: the first Reviewer of the round in hand who gave no verdict
/// yet, or the first of a new round. One that was cut short goes on in its own record while the
/// work is as it was. While only Reviewers at work are left, it is theirs.
///
/// # Errors
/// The work cannot be read.
pub fn next(
    site: &Site,
    (shift, item): (&str, &str),
    base: &str,
    who: &Reviewers,
) -> Result<(Next, Vec<Read>), String> {
    let now = reading::for_review(site, shift, item, base)?;
    let all = all(site, (shift, item), base);
    let first = who.numbers.first().copied().unwrap_or(1);
    let number = all.last().map_or(0, |r| r.number) + 1;
    let fresh = |round, reviewer| Next {
        number,
        turn: Turn { round, reviewer },
    };
    let Some(round) = all.iter().map(|r| r.turn.round).max() else {
        return Ok((fresh(1, first), now));
    };
    let this: Vec<&Review> = all.iter().filter(|r| r.turn.round == round).collect();
    for read in this.iter().filter(|r| r.verdict.is_some()) {
        let before = reading::of_review(site, shift, item, read.number);
        if !integration::is_same_work(site, (shift, item), &before, &now)? {
            return Ok((fresh(round + 1, first), now));
        }
    }
    let mut at_work = None;
    let numbers: &[usize] = if who.numbers.is_empty() {
        &[first]
    } else {
        &who.numbers
    };
    for &reviewer in numbers {
        let mine: Vec<&&Review> = this
            .iter()
            .filter(|r| r.turn.reviewer == reviewer)
            .collect();
        if mine.iter().any(|r| r.verdict.is_some()) {
            continue;
        }
        let Some(last) = mine.last() else {
            return Ok((fresh(round, reviewer), now));
        };
        let goes_on = Next {
            number: last.number,
            turn: last.turn,
        };
        let agent = agent_name(shift, AgentRole::Review(last.number), item);
        if agents::busy(site, &agent) {
            at_work.get_or_insert(goes_on);
            continue;
        }
        let before = reading::of(&site.for_shift(&agent));
        let is_cut = !reading::finished(site, &agent) && is_unchanged(&before, &now);
        let next = if is_cut {
            goes_on
        } else {
            fresh(round, reviewer)
        };
        return Ok((next, now));
    }
    Ok((at_work.unwrap_or_else(|| fresh(round + 1, first)), now))
}

/// The hard limit of `item`'s rounds of review, when it is spent: the next review would be past it.
/// `None` too while the work cannot be read, since then nothing says that a new round is due.
#[must_use]
pub fn spent(site: &Site, of: (&str, &str), base: &str) -> Option<u32> {
    let who = reviewers(site, of.1);
    who.limits.as_ref().ok()?.hard?;
    let (next, _) = next(site, of, base, &who).ok()?;
    who.spent_at(next.turn.round)
}

/// The last review of `item` that the Reviewer `reviewer` gave, or was asked for.
#[must_use]
pub fn last_of(site: &Site, of: (&str, &str), base: &str, reviewer: usize) -> Option<u32> {
    let mut all = all(site, of, base).into_iter().rev();
    all.find(|r| r.turn.reviewer == reviewer).map(|r| r.number)
}

/// Whether the same checkouts hold the same files.
fn is_unchanged(before: &[Read], now: &[Read]) -> bool {
    !before.is_empty()
        && before.len() == now.len()
        && before
            .iter()
            .zip(now)
            .all(|(a, b)| a.path == b.path && a.revision.same_files(&b.revision))
}
