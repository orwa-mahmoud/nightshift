//! Several Reviewers of one item: how they agree, as a `Reviewing:` line names it, and what their
//! verdicts come to. The votes are counted by [`Judging`], as a choice between two: take the work,
//! or send it back.

use std::collections::BTreeMap;
use std::fmt;

use crate::judging::{Ballot, Finding, Judging, Revisions, Strategy, Vote};
use crate::review_limits::{wrap_up, Limits, UnknownLimits};
use crate::review_page::{Turn, Verdict};

/// How several Reviewers come to one answer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Agreement {
    /// Each finding is fixed, or set aside by the Coordinator with a reason.
    #[default]
    Coordinator,
    /// More than half of the Reviewers approve.
    Majority,
    /// Every Reviewer approves.
    Everyone,
}

/// A `Reviewing:` line that names no way to agree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownAgreement(pub String);

impl fmt::Display for UnknownAgreement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [a, b, c] = Agreement::ALL.map(Agreement::words);
        write!(
            f,
            "cannot read how the Reviewers agree, {:?}: write \"{a}\", \"{b}\" or \"{c}\"",
            self.0
        )
    }
}

impl std::error::Error for UnknownAgreement {}

impl Agreement {
    pub const ALL: [Self; 3] = [Self::Coordinator, Self::Majority, Self::Everyone];

    /// As a plan's line writes it.
    #[must_use]
    pub fn words(self) -> &'static str {
        match self {
            Self::Coordinator => Strategy::Coordinator.words(),
            Self::Majority => Strategy::Majority.words(),
            Self::Everyone => "everyone approves",
        }
    }

    /// As the app names it.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Coordinator => Strategy::Coordinator.key(),
            Self::Majority => Strategy::Majority.key(),
            Self::Everyone => "everyone",
        }
    }

    /// The way its key names.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.key() == key)
    }

    /// The way a person's words name; no words name the default.
    ///
    /// # Errors
    /// The words name none.
    pub fn parse(words: &str) -> Result<Self, UnknownAgreement> {
        let said = words.trim().trim_end_matches('.');
        if ["everyone", "everyone approves", "unanimous"]
            .iter()
            .any(|w| said.eq_ignore_ascii_case(w))
        {
            return Ok(Self::Everyone);
        }
        match Strategy::parse(said) {
            Ok(Strategy::Coordinator) => Ok(Self::Coordinator),
            Ok(Strategy::Majority) => Ok(Self::Majority),
            _ => Err(UnknownAgreement(said.to_owned())),
        }
    }

    fn is_vote(self) -> bool {
        self != Self::Coordinator
    }
}

/// Who reviews an item, and how they agree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reviewers {
    /// The Reviewers by number, as the plan lists them; none when nobody reviews.
    pub numbers: Vec<usize>,
    /// How they agree, or the words of the plan that name no way to. One alone has nobody to agree
    /// with.
    pub agreement: Result<Agreement, UnknownAgreement>,
    /// The most rounds they read, or the words of the plan that set none.
    pub limits: Result<Limits, UnknownLimits>,
    /// What the plan has a Reviewer told past the soft limit; empty for the words Nightshift has.
    pub message: String,
}

impl Default for Reviewers {
    fn default() -> Self {
        Self::numbered(Vec::new())
    }
}

impl Reviewers {
    /// These Reviewers, with nothing said about how they agree.
    #[must_use]
    pub fn numbered(numbers: Vec<usize>) -> Self {
        Self {
            numbers,
            agreement: Ok(Agreement::default()),
            limits: Ok(Limits::default()),
            message: String::new(),
        }
    }

    /// The way that settles the work by counting verdicts; `None` when no vote does.
    fn vote(&self) -> Option<Agreement> {
        let way = self.agreement.as_ref().ok()?;
        Some(*way).filter(|way| self.are_several() && way.is_vote())
    }

    /// Whether the verdicts settle the work, whatever findings stand.
    #[must_use]
    pub fn vote_settles(&self) -> bool {
        self.vote().is_some()
    }

    /// The hard limit of rounds, where `round` is past it.
    #[must_use]
    pub fn spent_at(&self, round: u32) -> Option<u32> {
        let limits = self.limits.as_ref().ok()?;
        limits.hard.filter(|_| limits.forbids(round))
    }

    /// What a Reviewer of `round` is told of the soft limit, where it is past it.
    #[must_use]
    pub fn wrap_up(&self, round: u32) -> Option<String> {
        let limits = self.limits.as_ref().ok()?;
        limits.asks_to_wrap_up(round).then(|| {
            if self.message.is_empty() {
                wrap_up(round)
            } else {
                self.message.clone()
            }
        })
    }

    /// Whether there are several, who have to agree.
    #[must_use]
    pub fn are_several(&self) -> bool {
        self.numbers.len() > 1
    }

    /// What `verdicts`, by Reviewer, come to; `None` while one is missing, or while the Coordinator
    /// settles each finding instead.
    #[must_use]
    pub fn count(&self, verdicts: &BTreeMap<usize, Verdict>) -> Option<Counted> {
        let way = self.vote()?;
        let of: Vec<(usize, Verdict)> = self
            .numbers
            .iter()
            .filter_map(|n| Some((*n, *verdicts.get(n)?)))
            .collect();
        if of.len() < self.numbers.len() {
            return None;
        }
        let approve = of.iter().filter(|(_, v)| *v == Verdict::Approved).count();
        let passed = match way {
            Agreement::Everyone => approve == of.len(),
            _ => majority(&of),
        };
        Some(Counted {
            approve,
            of: of.len(),
            passed,
        })
    }
}

/// One round of an item's review by several Reviewers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Round {
    /// From 1.
    pub number: u32,
    /// The Reviewers who approved in it, who asked for changes, and who gave no verdict.
    pub approved: Vec<usize>,
    pub returned: Vec<usize>,
    pub missing: Vec<usize>,
    /// What their votes came to, where they vote and all of them did.
    pub votes: Option<Counted>,
}

impl Reviewers {
    /// Every round of `reviews`, given in the order they were asked for, oldest first. The last
    /// verdict of each Reviewer in a round counts.
    #[must_use]
    pub fn rounds(&self, reviews: &[(Turn, Option<Verdict>)]) -> Vec<Round> {
        let mut said: BTreeMap<u32, BTreeMap<usize, Verdict>> = BTreeMap::new();
        for (turn, verdict) in reviews {
            let round = said.entry(turn.round).or_default();
            if let Some(verdict) = verdict {
                round.insert(turn.reviewer, *verdict);
            }
        }
        said.into_iter()
            .map(|(number, verdicts)| {
                let who = |v: Option<Verdict>| {
                    let of = self.numbers.iter().copied();
                    of.filter(|n| verdicts.get(n).copied() == v).collect()
                };
                Round {
                    number,
                    approved: who(Some(Verdict::Approved)),
                    returned: who(Some(Verdict::ChangesRequested)),
                    missing: who(None),
                    votes: self.count(&verdicts),
                }
            })
            .collect()
    }
}

/// The two choices of a vote about work that was reviewed.
const TAKE: usize = 1;
const SEND_BACK: usize = 2;

/// Whether more than half of `verdicts` approve, by the count a competition's Judges have.
fn majority(verdicts: &[(usize, Verdict)]) -> bool {
    let choices: BTreeMap<usize, Revisions> = [TAKE, SEND_BACK]
        .into_iter()
        .map(|choice| (choice, Revisions::new()))
        .collect();
    let vote = Judging {
        strategy: Strategy::Majority,
        judges: verdicts.iter().map(|(n, _)| (*n, String::new())).collect(),
        candidates: choices.clone(),
        ballots: verdicts
            .iter()
            .map(|(judge, verdict)| Ballot {
                judge: *judge,
                examined: choices.clone(),
                vote: Vote::Single(match verdict {
                    Verdict::Approved => TAKE,
                    Verdict::ChangesRequested => SEND_BACK,
                }),
                at: String::new(),
                why: String::new(),
                by_coordinator: false,
            })
            .collect(),
        ..Judging::default()
    };
    vote.count().finding == Finding::Won(TAKE)
}

/// What the Reviewers' votes came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Counted {
    pub approve: usize,
    pub of: usize,
    pub passed: bool,
}

impl fmt::Display for Counted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} of {} Reviewers approve", self.approve, self.of)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counted(agreement: Agreement, verdicts: &str) -> Option<bool> {
        let numbers = (1..=verdicts.len()).collect();
        let said = verdicts
            .chars()
            .zip(1..)
            .filter_map(|(c, n)| {
                let verdict = match c {
                    'y' => Verdict::Approved,
                    'n' => Verdict::ChangesRequested,
                    _ => return None,
                };
                Some((n, verdict))
            })
            .collect();
        let who = Reviewers {
            numbers,
            agreement: Ok(agreement),
            ..Reviewers::default()
        };
        who.count(&said).map(|c| c.passed)
    }

    #[test]
    fn a_vote_passes_with_more_than_half_and_a_tie_does_not() {
        let majority = |v| counted(Agreement::Majority, v);
        assert_eq!(majority("yyn"), Some(true));
        assert_eq!(majority("ynn"), Some(false));
        assert_eq!(majority("yn"), Some(false));
        assert_eq!(majority("yy-"), None, "one has not said yet");
        assert_eq!(counted(Agreement::Everyone, "yyn"), Some(false));
        assert_eq!(counted(Agreement::Everyone, "yyy"), Some(true));
        assert_eq!(counted(Agreement::Coordinator, "yyn"), None);
        assert_eq!(majority("n"), None, "one alone has nobody to vote with");
    }

    #[test]
    fn a_round_says_who_approved_who_did_not_and_who_is_missing() {
        let who = Reviewers {
            numbers: vec![1, 2, 3],
            agreement: Ok(Agreement::Majority),
            ..Reviewers::default()
        };
        let turn = |round, reviewer| Turn { round, reviewer };
        let rounds = who.rounds(&[
            (turn(1, 1), Some(Verdict::Approved)),
            (turn(1, 2), None),
            (turn(1, 2), Some(Verdict::ChangesRequested)),
            (turn(1, 3), Some(Verdict::ChangesRequested)),
            (turn(2, 1), Some(Verdict::Approved)),
            (turn(2, 2), None),
        ]);
        assert_eq!(rounds[0].approved, [1]);
        assert_eq!(rounds[0].returned, [2, 3]);
        assert_eq!(rounds[0].votes.map(|v| v.passed), Some(false));
        assert_eq!(rounds[1].missing, [2, 3]);
        assert_eq!(rounds[1].votes, None);
    }

    #[test]
    fn a_way_to_agree_is_read_back_from_its_words_and_its_key() {
        for way in Agreement::ALL {
            assert_eq!(Agreement::parse(way.words()), Ok(way));
            assert_eq!(Agreement::from_key(way.key()), Some(way));
        }
        assert_eq!(Agreement::parse(""), Ok(Agreement::Coordinator));
        assert!(Agreement::parse("ranked voting").is_err());
    }
}
