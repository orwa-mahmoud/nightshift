//! How a competition's candidates are judged: the strategy its item names, the ballots its Judges
//! cast, and the count that turns them into an outcome.
//!
//! The caller keeps a [`Judging`] for the competition: the strategy read with [`in_body`], the
//! assigned Judges from [`numbered`], whether the owner reserved the final choice, the eligible
//! candidates at the revisions on offer now, and every ballot in the order it was recorded.
//!
//! 1. When a Judge votes, [`Judging::check`] the ballot. A refusal says what the Judge must mend.
//!    An accepted ballot is appended; a Judge's earlier ones stay where they are.
//! 2. When a candidate is revised, added or withdrawn, [`Judging::offer`] takes the new set. Ballots
//!    cast on other revisions no longer count, so every Judge has to be asked again.
//! 3. Once [`Judging::waiting`] names nobody, every Judge has voted or ended and [`Judging::count`]
//!    gives the outcome. Counted earlier, a ranked vote can be won by the few ballots already in.
//! 4. [`Outcome::authority`] says who settles it. A [`Authority::Verdict`] stands as counted. With
//!    [`Authority::Coordinator`], the Coordinator compares the evidence and records the reason.
//!    With [`Authority::Owner`], the result, or the Coordinator's choice where there is none, goes
//!    to the owner as a recommendation. A winner still has to pass the item's checks.
//! 5. [`Judging::settled`] holds who decided and what. It stands until a candidate is offered again
//!    at other revisions.
//! 6. [`Judging::record`] is what the competition keeps. [`Judging::from_record`] reads it back,
//!    and counting it again gives the same outcome: the count depends on nothing else.

mod record;
mod strategy;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

pub(crate) use strategy::JUDGING;
pub use strategy::{in_body, Strategy, UnknownStrategy, Unworkable};

/// What a candidate's work stands at: each repository it touched and its commit there, or for
/// other deliverables each file and its digest.
pub type Revisions = BTreeMap<String, String>;

/// Candidates by number, each at its revisions.
pub type Candidates = BTreeMap<usize, Revisions>;

/// Judges by number, each with its seat as a worker line writes one. The number is the Judge, so
/// two on the same model are two Judges.
pub type Judges = BTreeMap<usize, String>;

/// The Judges of `seats`, numbered from 1 in order.
#[must_use]
pub fn numbered(seats: &[String]) -> Judges {
    (1..).zip(seats.iter().cloned()).collect()
}

/// What a ballot says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Vote {
    /// The one candidate chosen.
    Single(usize),
    /// Every candidate, the preferred one first.
    Ranking(Vec<usize>),
}

/// One Judge's ballot, tied to the candidates it examined at the revisions it read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ballot {
    pub judge: usize,
    pub examined: Candidates,
    pub vote: Vote,
    /// When it was cast, as the caller writes times. The order of ballots never depends on it.
    pub at: String,
    pub why: String,
    /// The Coordinator recorded it for a Judge that had ended.
    pub by_coordinator: bool,
}

/// Why a ballot does not count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    /// No Judge of this number is assigned.
    UnknownJudge,
    /// These candidates were revised, added or withdrawn since they were examined.
    Stale(Vec<usize>),
    /// The strategy takes a single choice and the ballot ranks.
    NeedsChoice,
    /// The strategy takes a ranking and the ballot names a single choice.
    NeedsRanking,
    /// It names a number that is no eligible candidate.
    NotACandidate(usize),
    /// It ranks a candidate more than once.
    RankedTwice(usize),
    /// It leaves these candidates unranked.
    Unranked(Vec<usize>),
    /// The same Judge cast a later ballot that counts.
    Replaced,
}

impl Reason {
    /// The reason as a record and the app name it.
    #[must_use]
    pub fn key(&self) -> &'static str {
        match self {
            Self::UnknownJudge => "unknown-judge",
            Self::Stale(_) => "stale",
            Self::NeedsChoice => "needs-choice",
            Self::NeedsRanking => "needs-ranking",
            Self::NotACandidate(_) => "not-a-candidate",
            Self::RankedTwice(_) => "ranked-twice",
            Self::Unranked(_) => "unranked",
            Self::Replaced => "replaced",
        }
    }

    /// The candidates the reason is about.
    #[must_use]
    pub fn candidates(&self) -> &[usize] {
        match self {
            Self::Stale(many) | Self::Unranked(many) => many,
            Self::NotACandidate(one) | Self::RankedTwice(one) => std::slice::from_ref(one),
            Self::UnknownJudge | Self::NeedsChoice | Self::NeedsRanking | Self::Replaced => &[],
        }
    }
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownJudge => f.write_str("no Judge of this number is assigned"),
            Self::Stale(changed) => write!(
                f,
                "changed since it was examined: candidate {}; examine the current candidates and vote again",
                listed(changed)
            ),
            Self::NeedsChoice => f.write_str("name one candidate, not a ranking"),
            Self::NeedsRanking => f.write_str("rank every candidate, not one alone"),
            Self::NotACandidate(n) => write!(f, "{n} is not an eligible candidate"),
            Self::RankedTwice(n) => {
                write!(f, "candidate {n} is ranked more than once; rank each once")
            }
            Self::Unranked(left) => {
                write!(f, "candidate {} is not ranked; rank every candidate", listed(left))
            }
            Self::Replaced => f.write_str("the same Judge voted again"),
        }
    }
}

impl std::error::Error for Reason {}

/// Numbers as a sentence lists them.
#[must_use]
pub fn listed(numbers: &[usize]) -> String {
    numbers
        .iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

/// A ballot moved when its candidate was eliminated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Transfer {
    pub judge: usize,
    pub to: usize,
}

/// One round of counting.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Round {
    /// The votes of every candidate still in, those with none included.
    pub totals: BTreeMap<usize, usize>,
    /// The candidate that leaves after this round.
    pub eliminated: Option<usize>,
    /// Where the eliminated candidate's ballots go for the next round.
    pub transfers: Vec<Transfer>,
}

/// What the count found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Finding {
    /// This candidate won.
    Won(usize),
    /// No candidate reached more than half of the configured Judges.
    NoMajority,
    /// These candidates tie for last place, so none of them can be eliminated.
    TiedLast(Vec<usize>),
    /// No ballot counts.
    NoValidBallots,
    /// The strategy leaves the choice to the Coordinator; the ballots are recommendations.
    NotPutToVote,
}

impl Finding {
    /// The finding as a record and the app name it.
    #[must_use]
    pub fn key(&self) -> &'static str {
        match self {
            Self::Won(_) => "won",
            Self::NoMajority => "no-majority",
            Self::TiedLast(_) => "tied-last",
            Self::NoValidBallots => "no-valid-ballots",
            Self::NotPutToVote => "not-put-to-vote",
        }
    }
}

/// Who settles the competition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Authority {
    /// The vote: its winner is binding.
    Verdict,
    /// The Coordinator, by comparing the evidence.
    Coordinator,
    /// The owner, who reserved the final choice.
    Owner,
}

impl Authority {
    /// The authority as a record and the app name it.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Verdict => "verdict",
            Self::Coordinator => "coordinator",
            Self::Owner => "owner",
        }
    }

    /// The authority its key names.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        [Self::Verdict, Self::Coordinator, Self::Owner]
            .into_iter()
            .find(|a| a.key() == key)
    }
}

/// Who decided a competition, and what they took.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settled {
    pub by: Authority,
    pub candidate: usize,
    /// The other candidates whose parts are combined into it.
    pub with: Vec<usize>,
}

/// The Coordinator's decision to go on without a Judge's vote, or without a candidate nobody built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Without {
    pub at: String,
    pub why: String,
}

/// The result put to the owner, which stands when no answer comes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recommended {
    pub candidate: usize,
    /// The other candidates whose parts are combined into it.
    pub with: Vec<usize>,
}

/// How the candidates on offer changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// Its work moved on.
    Revised(usize),
    /// It was not on offer before.
    Joined(usize),
    /// It is no longer on offer.
    Withdrawn(usize),
}

/// A ballot that does not count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetAside {
    /// Its place among the recorded ballots, from 0.
    pub ballot: usize,
    pub judge: usize,
    pub reason: Reason,
}

/// What a competition's ballots came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub finding: Finding,
    pub authority: Authority,
    /// How many votes win; none where the strategy holds no vote.
    pub needed: Option<usize>,
    /// Every round in order: one for a majority vote, none when no ballot counts or no vote is held.
    pub rounds: Vec<Round>,
    /// The Judges with no ballot that counts.
    pub missing: Vec<usize>,
    pub set_aside: Vec<SetAside>,
}

/// Everything a competition's outcome follows from.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Judging {
    pub strategy: Strategy,
    /// Every configured Judge, whether or not it has voted.
    pub judges: Judges,
    /// Whether the owner reserved the final choice.
    pub owner_decides: bool,
    /// The eligible candidates, at the revisions on offer now.
    pub candidates: Candidates,
    /// Every ballot cast, in the order recorded.
    pub ballots: Vec<Ballot>,
    /// The Judges that started on the candidates on offer now. One that did not is owed a vote.
    pub asked: BTreeSet<usize>,
    /// The Judges the Coordinator decided to go on without, for the candidates on offer now.
    pub without: BTreeMap<usize, Without>,
    /// The candidates the Coordinator decided to go on without, since no Builder of theirs could
    /// start. One that is built after all is a candidate as any other.
    pub unbuilt: BTreeMap<usize, Without>,
    /// What is recommended to the owner, of the candidates on offer now.
    pub recommended: Option<Recommended>,
    /// Who decided, and what; `None` while nobody has.
    pub settled: Option<Settled>,
}

impl Judging {
    /// Puts the candidates as they are `now` on offer. When any of them changed, the Judges have to
    /// be asked again and nothing is decided.
    pub fn offer(&mut self, now: Candidates) -> Vec<Change> {
        let changes: Vec<Change> = self
            .changed_since(&now)
            .into_iter()
            .map(
                |n| match (self.candidates.contains_key(&n), now.contains_key(&n)) {
                    (true, true) => Change::Revised(n),
                    (false, _) => Change::Joined(n),
                    (true, false) => Change::Withdrawn(n),
                },
            )
            .collect();
        if !changes.is_empty() {
            self.candidates = now;
            self.asked.clear();
            self.without.clear();
            self.recommended = None;
            self.settled = None;
            self.unbuilt.retain(|n, _| !self.candidates.contains_key(n));
        }
        changes
    }

    /// What was taken and has commits `now` that no ballot and no decision is about.
    #[must_use]
    pub fn unexamined(&self, now: &Candidates) -> Vec<usize> {
        let Some(settled) = &self.settled else {
            return Vec::new();
        };
        // The owner can choose while every ballot is about earlier commits.
        let outdated = settled.by == Authority::Owner
            && !self.ballots.is_empty()
            && self.sorted().0.is_empty();
        std::iter::once(&settled.candidate)
            .chain(&settled.with)
            .filter(|n| {
                now.get(n)
                    .is_some_and(|at| outdated || self.candidates.get(n) != Some(at))
            })
            .copied()
            .collect()
    }

    /// The Judges still to come: without a ballot that counts, not gone on without, and not
    /// started yet or still among those at work, `running`.
    #[must_use]
    pub fn waiting(&self, running: &BTreeSet<usize>) -> Vec<usize> {
        let (standing, _) = self.sorted();
        self.judges
            .keys()
            .filter(|n| !standing.contains_key(n) && !self.without.contains_key(n))
            .filter(|n| !self.asked.contains(n) || running.contains(n))
            .copied()
            .collect()
    }

    /// The ballot of `judge` that counts.
    #[must_use]
    pub fn standing(&self, judge: usize) -> Option<&Ballot> {
        self.sorted().0.remove(&judge)
    }

    /// Whether `ballot` counts for the candidates on offer now.
    ///
    /// # Errors
    /// Why it does not. Never [`Reason::Replaced`], which depends on the ballots after it.
    pub fn check(&self, ballot: &Ballot) -> Result<(), Reason> {
        if !self.judges.contains_key(&ballot.judge) {
            return Err(Reason::UnknownJudge);
        }
        let changed = self.changed_since(&ballot.examined);
        if !changed.is_empty() {
            return Err(Reason::Stale(changed));
        }
        match (&ballot.vote, self.strategy) {
            (Vote::Single(_), Strategy::Ranked) => Err(Reason::NeedsRanking),
            (Vote::Ranking(_), Strategy::Coordinator | Strategy::Majority) => {
                Err(Reason::NeedsChoice)
            }
            (Vote::Single(choice), _) => self.known(*choice),
            (Vote::Ranking(order), _) => self.complete(order),
        }
    }

    fn changed_since(&self, examined: &Candidates) -> Vec<usize> {
        let all: BTreeSet<usize> = self
            .candidates
            .keys()
            .chain(examined.keys())
            .copied()
            .collect();
        all.into_iter()
            .filter(|n| self.candidates.get(n) != examined.get(n))
            .collect()
    }

    fn known(&self, candidate: usize) -> Result<(), Reason> {
        if self.candidates.contains_key(&candidate) {
            Ok(())
        } else {
            Err(Reason::NotACandidate(candidate))
        }
    }

    fn complete(&self, order: &[usize]) -> Result<(), Reason> {
        let mut ranked = BTreeSet::new();
        for candidate in order {
            self.known(*candidate)?;
            if !ranked.insert(*candidate) {
                return Err(Reason::RankedTwice(*candidate));
            }
        }
        let left: Vec<usize> = self
            .candidates
            .keys()
            .filter(|n| !ranked.contains(n))
            .copied()
            .collect();
        if left.is_empty() {
            Ok(())
        } else {
            Err(Reason::Unranked(left))
        }
    }

    /// Each Judge's ballot that counts, the latest valid one, and the ballots that do not.
    fn sorted(&self) -> (BTreeMap<usize, &Ballot>, Vec<SetAside>) {
        let mut standing = BTreeMap::new();
        let mut set_aside = Vec::new();
        for (index, ballot) in self.ballots.iter().enumerate().rev() {
            let reason = match self.check(ballot) {
                Err(reason) => reason,
                Ok(()) if standing.contains_key(&ballot.judge) => Reason::Replaced,
                Ok(()) => {
                    standing.insert(ballot.judge, ballot);
                    continue;
                }
            };
            set_aside.push(SetAside {
                ballot: index,
                judge: ballot.judge,
                reason,
            });
        }
        set_aside.reverse();
        (standing, set_aside)
    }

    /// Counts the ballots by the strategy.
    #[must_use]
    pub fn count(&self) -> Outcome {
        let (standing, set_aside) = self.sorted();
        let needed = match self.strategy {
            Strategy::Coordinator => None,
            Strategy::Majority => Some(more_than_half(self.judges.len())),
            Strategy::Ranked => Some(more_than_half(standing.len())),
        };
        let (rounds, finding) = match needed {
            None => (Vec::new(), Finding::NotPutToVote),
            Some(_) if standing.is_empty() => (Vec::new(), Finding::NoValidBallots),
            Some(needed) => self.rounds(&standing, needed),
        };
        let authority = match finding {
            _ if self.owner_decides => Authority::Owner,
            Finding::Won(_) => Authority::Verdict,
            _ => Authority::Coordinator,
        };
        Outcome {
            finding,
            authority,
            needed,
            rounds,
            missing: self
                .judges
                .keys()
                .filter(|n| !standing.contains_key(n))
                .copied()
                .collect(),
            set_aside,
        }
    }

    /// The rounds of a vote and what they found. A single choice is counted once; a ranking is counted
    /// again after each elimination, until a candidate wins or last place is tied.
    fn rounds(&self, standing: &BTreeMap<usize, &Ballot>, needed: usize) -> (Vec<Round>, Finding) {
        let mut remaining: BTreeSet<usize> = self.candidates.keys().copied().collect();
        let mut rounds = Vec::new();
        loop {
            let held: BTreeMap<usize, usize> = standing
                .iter()
                .filter_map(|(judge, b)| Some((*judge, preferred(&b.vote, &remaining)?)))
                .collect();
            let mut round = Round {
                totals: remaining.iter().map(|n| (*n, 0)).collect(),
                ..Round::default()
            };
            for candidate in held.values() {
                *round.totals.entry(*candidate).or_default() += 1;
            }
            let winner = round.totals.iter().find(|(_, votes)| **votes >= needed);
            if let Some((winner, _)) = winner {
                let finding = Finding::Won(*winner);
                rounds.push(round);
                return (rounds, finding);
            }
            if self.strategy == Strategy::Majority {
                rounds.push(round);
                return (rounds, Finding::NoMajority);
            }
            let fewest = round.totals.values().min().copied();
            let last: Vec<usize> = round
                .totals
                .iter()
                .filter(|(_, votes)| Some(**votes) == fewest)
                .map(|(n, _)| *n)
                .collect();
            let [out] = last[..] else {
                rounds.push(round);
                return (rounds, Finding::TiedLast(last));
            };
            remaining.remove(&out);
            round.eliminated = Some(out);
            round.transfers = standing
                .iter()
                .filter(|(judge, _)| held.get(judge) == Some(&out))
                .filter_map(|(judge, b)| {
                    let to = preferred(&b.vote, &remaining)?;
                    Some(Transfer { judge: *judge, to })
                })
                .collect();
            rounds.push(round);
        }
    }
}

fn more_than_half(of: usize) -> usize {
    of / 2 + 1
}

/// The candidate a vote goes to among those still in.
fn preferred(vote: &Vote, remaining: &BTreeSet<usize>) -> Option<usize> {
    match vote {
        Vote::Single(choice) => Some(*choice),
        Vote::Ranking(order) => order.iter().find(|n| remaining.contains(n)).copied(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Value};

    use super::*;

    fn offered(numbers: &[usize]) -> Candidates {
        numbers
            .iter()
            .map(|n| (*n, Revisions::from([("app".into(), format!("commit-{n}"))])))
            .collect()
    }

    fn judging(strategy: Strategy, judges: usize, candidates: &[usize]) -> Judging {
        Judging {
            strategy,
            judges: numbered(&vec!["claude model opus".to_owned(); judges]),
            candidates: offered(candidates),
            ..Judging::default()
        }
    }

    impl Judging {
        fn cast(&mut self, judge: usize, vote: Vote) {
            self.ballots.push(Ballot {
                judge,
                examined: self.candidates.clone(),
                vote,
                at: "2026-12-20 10:00 (UTC+04:00)".into(),
                why: "Its tests cover the failure path.".into(),
                by_coordinator: false,
            });
        }
    }

    fn majority(judges: usize, choices: &[(usize, usize)]) -> Judging {
        let mut j = judging(Strategy::Majority, judges, &[1, 2, 3]);
        for (judge, choice) in choices {
            j.cast(*judge, Vote::Single(*choice));
        }
        j
    }

    fn ranked(candidates: &[usize], rankings: &[&[usize]]) -> Judging {
        let mut j = judging(Strategy::Ranked, rankings.len(), candidates);
        for (n, order) in rankings.iter().enumerate() {
            j.cast(n + 1, Vote::Ranking(order.to_vec()));
        }
        j
    }

    fn reasons(outcome: &Outcome) -> Vec<(usize, Reason)> {
        outcome
            .set_aside
            .iter()
            .map(|s| (s.ballot, s.reason.clone()))
            .collect()
    }

    #[test]
    fn an_item_keeps_its_strategy_and_one_without_the_line_leaves_it_to_the_coordinator() {
        for strategy in [Strategy::Coordinator, Strategy::Majority, Strategy::Ranked] {
            let line = format!("  {}", strategy.line());
            let body = ["  - Judge: claude model opus; codex", line.as_str()];
            assert_eq!(in_body(&body), Ok(strategy));
        }
        assert_eq!(
            in_body(&["  - Candidates: 3", "  - Judge: person after codex"]),
            Ok(Strategy::Coordinator)
        );
        assert_eq!(
            in_body(&["  - **Judging:** Ranked voting."]),
            Ok(Strategy::Ranked)
        );
        assert_eq!(
            in_body(&["  - Judging: coin toss"]),
            Err(UnknownStrategy("coin toss".into()))
        );
    }

    #[test]
    fn two_of_three_judges_on_one_model_win_a_binding_majority() {
        let outcome = majority(3, &[(1, 2), (2, 1), (3, 2)]).count();
        assert_eq!(outcome.finding, Finding::Won(2));
        assert_eq!(outcome.authority, Authority::Verdict);
        assert_eq!(outcome.needed, Some(2));
        assert_eq!(
            outcome.rounds[0].totals,
            BTreeMap::from([(1, 1), (2, 2), (3, 0)])
        );
        assert_eq!(outcome.missing, [0usize; 0]);
    }

    #[test]
    fn a_tie_and_a_three_way_split_go_to_the_coordinator() {
        for votes in [
            majority(4, &[(1, 1), (2, 1), (3, 2), (4, 2)]),
            majority(3, &[(1, 1), (2, 2), (3, 3)]),
        ] {
            let outcome = votes.count();
            assert_eq!(outcome.finding, Finding::NoMajority);
            assert_eq!(outcome.authority, Authority::Coordinator);
        }
    }

    #[test]
    fn a_majority_is_of_the_configured_judges_not_of_those_who_voted() {
        let outcome = majority(5, &[(2, 1), (4, 1)]).count();
        assert_eq!(outcome.finding, Finding::NoMajority);
        assert_eq!(outcome.needed, Some(3));
        assert_eq!(outcome.missing, [1, 3, 5]);
        let silent = majority(3, &[]).count();
        assert_eq!(silent.finding, Finding::NoValidBallots);
        assert_eq!(silent.authority, Authority::Coordinator);
        assert_eq!(silent.missing, [1, 2, 3]);
    }

    #[test]
    fn the_latest_valid_ballot_of_a_judge_is_its_only_one() {
        let mut j = majority(3, &[(1, 1), (1, 1), (1, 2), (2, 2), (1, 9)]);
        assert_eq!(j.check(&j.ballots[4]), Err(Reason::NotACandidate(9)));
        let outcome = j.count();
        assert_eq!(outcome.finding, Finding::Won(2));
        assert_eq!(outcome.missing, [3]);
        assert_eq!(
            reasons(&outcome),
            [
                (0, Reason::Replaced),
                (1, Reason::Replaced),
                (4, Reason::NotACandidate(9))
            ]
        );
        j.cast(7, Vote::Single(1));
        assert_eq!(j.check(&j.ballots[5]), Err(Reason::UnknownJudge));
        assert_eq!(j.count().finding, Finding::Won(2));
    }

    #[test]
    fn a_changed_candidate_set_sets_its_ballots_aside_until_they_are_cast_again() {
        let mut j = majority(3, &[(1, 2), (2, 2)]);
        assert_eq!(j.count().finding, Finding::Won(2));

        j.candidates = offered(&[1, 2, 4]);
        j.candidates
            .insert(1, Revisions::from([("app".into(), "revised".into())]));
        let outcome = j.count();
        assert_eq!(outcome.finding, Finding::NoValidBallots);
        assert_eq!(outcome.missing, [1, 2, 3]);
        assert_eq!(
            reasons(&outcome),
            [
                (0, Reason::Stale(vec![1, 3, 4])),
                (1, Reason::Stale(vec![1, 3, 4]))
            ]
        );

        j.cast(1, Vote::Single(4));
        j.cast(3, Vote::Single(4));
        let again = j.count();
        assert_eq!(again.finding, Finding::Won(4));
        assert_eq!(again.missing, [2]);
    }

    #[test]
    fn a_ballot_must_be_the_kind_the_strategy_counts() {
        let mut j = majority(3, &[]);
        j.cast(1, Vote::Ranking(vec![1, 2, 3]));
        assert_eq!(j.check(&j.ballots[0]), Err(Reason::NeedsChoice));
        j.strategy = Strategy::Ranked;
        assert_eq!(j.check(&j.ballots[0]), Ok(()));
        j.cast(2, Vote::Single(1));
        assert_eq!(j.check(&j.ballots[1]), Err(Reason::NeedsRanking));
    }

    #[test]
    fn a_ranking_names_every_candidate_exactly_once() {
        let j = ranked(&[1, 2, 3], &[&[2], &[1, 2, 2], &[1, 2, 5], &[3, 1, 2], &[]]);
        let outcome = j.count();
        assert_eq!(
            reasons(&outcome),
            [
                (0, Reason::Unranked(vec![1, 3])),
                (1, Reason::RankedTwice(2)),
                (2, Reason::NotACandidate(5)),
                (4, Reason::Unranked(vec![1, 2, 3]))
            ]
        );
        assert_eq!(outcome.missing, [1, 2, 3, 5]);
        // The strict majority is of the ballots that count.
        assert_eq!(outcome.needed, Some(1));
        assert_eq!(outcome.finding, Finding::Won(3));
    }

    #[test]
    fn more_than_half_of_first_preferences_wins_in_one_round() {
        let outcome = ranked(&[1, 2, 3], &[&[3, 1, 2], &[3, 2, 1], &[1, 2, 3]]).count();
        assert_eq!(outcome.finding, Finding::Won(3));
        assert_eq!(outcome.authority, Authority::Verdict);
        assert_eq!(outcome.rounds.len(), 1);
        assert_eq!(outcome.rounds[0].eliminated, None);
    }

    fn overtaken() -> Judging {
        ranked(
            &[1, 2, 3],
            &[
                &[1, 2, 3],
                &[1, 3, 2],
                &[1, 2, 3],
                &[2, 3, 1],
                &[2, 3, 1],
                &[3, 2, 1],
                &[2, 1, 3],
                &[1, 3, 2],
                &[3, 2, 1],
            ],
        )
    }

    #[test]
    fn transferred_ballots_can_overtake_the_leader() {
        let outcome = overtaken().count();
        assert_eq!(outcome.finding, Finding::Won(2));
        assert_eq!(outcome.needed, Some(5));
        assert_eq!(
            outcome.rounds,
            [
                Round {
                    totals: BTreeMap::from([(1, 4), (2, 3), (3, 2)]),
                    eliminated: Some(3),
                    transfers: vec![Transfer { judge: 6, to: 2 }, Transfer { judge: 9, to: 2 }],
                },
                Round {
                    totals: BTreeMap::from([(1, 4), (2, 5)]),
                    ..Round::default()
                },
            ]
        );
    }

    #[test]
    fn a_ballot_passes_over_candidates_already_eliminated() {
        let outcome = ranked(
            &[1, 2, 3, 4],
            &[
                &[1, 2, 3, 4],
                &[1, 2, 3, 4],
                &[1, 2, 3, 4],
                &[2, 1, 3, 4],
                &[2, 1, 3, 4],
                &[2, 1, 3, 4],
                &[3, 4, 2, 1],
                &[3, 4, 2, 1],
                &[4, 3, 1, 2],
            ],
        )
        .count();
        // 4 leaves first, then nothing separates the three left.
        assert_eq!(outcome.rounds[0].eliminated, Some(4));
        assert_eq!(outcome.finding, Finding::TiedLast(vec![1, 2, 3]));

        let outcome = ranked(
            &[1, 2, 3, 4],
            &[
                &[1, 2, 3, 4],
                &[1, 2, 3, 4],
                &[1, 2, 3, 4],
                &[2, 1, 3, 4],
                &[2, 1, 3, 4],
                &[2, 1, 3, 4],
                &[3, 4, 2, 1],
                &[3, 4, 2, 1],
            ],
        )
        .count();
        assert_eq!(
            outcome.rounds[1].transfers,
            [Transfer { judge: 7, to: 2 }, Transfer { judge: 8, to: 2 }]
        );
        assert_eq!(outcome.finding, Finding::Won(2));
    }

    #[test]
    fn a_tied_last_place_is_left_unresolved_whatever_the_order_of_ballots() {
        let rankings: [&[usize]; 4] = [&[1, 2, 3], &[1, 3, 2], &[2, 3, 1], &[3, 2, 1]];
        let mut backwards = rankings;
        backwards.reverse();
        for order in [rankings, backwards] {
            let outcome = ranked(&[1, 2, 3], &order).count();
            assert_eq!(outcome.finding, Finding::TiedLast(vec![2, 3]));
            assert_eq!(outcome.authority, Authority::Coordinator);
            assert_eq!(outcome.rounds.len(), 1);
            assert_eq!(outcome.rounds[0].eliminated, None);
        }
    }

    #[test]
    fn an_owner_who_reserved_the_choice_keeps_it_whatever_the_vote_found() {
        for votes in [
            majority(3, &[(1, 2), (2, 2)]),
            majority(3, &[(1, 1), (2, 2)]),
        ] {
            let counted = votes.count();
            let reserved = Judging {
                owner_decides: true,
                ..votes
            }
            .count();
            assert_eq!(reserved.authority, Authority::Owner);
            assert_eq!(reserved.finding, counted.finding);
        }
    }

    #[test]
    fn under_the_coordinator_unanimous_ballots_only_recommend() {
        let mut j = majority(2, &[(1, 3), (2, 3)]);
        j.strategy = Strategy::Coordinator;
        let outcome = j.count();
        assert_eq!(outcome.finding, Finding::NotPutToVote);
        assert_eq!(outcome.authority, Authority::Coordinator);
        assert_eq!(outcome.rounds, []);
        j.ballots.clear();
        assert_eq!(j.count().finding, Finding::NotPutToVote);
    }

    #[test]
    fn a_record_read_back_from_its_text_counts_to_the_same_outcome() {
        let mut stale = overtaken();
        stale.candidates = offered(&[1, 2]);
        stale.cast(4, Vote::Ranking(vec![2, 1]));
        let mut reserved = majority(3, &[(1, 1), (1, 2), (3, 2), (8, 1)]);
        reserved.owner_decides = true;
        reserved.asked = BTreeSet::from([1, 2]);
        reserved.settled = Some(Settled {
            by: Authority::Owner,
            candidate: 2,
            with: vec![1],
        });
        for judging in [overtaken(), stale, reserved, Judging::default()] {
            let text = judging.record().to_string();
            let read: Value = serde_json::from_str(&text).expect("JSON");
            let replayed = Judging::from_record(&read).expect("reads");
            assert_eq!(replayed, judging);
            assert_eq!(replayed.count(), judging.count());
            assert_eq!(replayed.count().to_json(), read["outcome"]);
        }
    }

    #[test]
    fn a_judge_is_waited_for_until_it_voted_or_was_asked_and_ended() {
        let mut j = majority(3, &[(1, 2)]);
        let nobody = BTreeSet::new();
        assert_eq!(j.waiting(&nobody), [2, 3]);
        j.asked = BTreeSet::from([1, 2, 3]);
        assert_eq!(j.waiting(&BTreeSet::from([1, 3])), [3]);
        assert_eq!(j.waiting(&nobody), [0usize; 0]);

        j.settled = Some(Settled {
            by: Authority::Coordinator,
            candidate: 1,
            with: Vec::new(),
        });
        assert_eq!(j.offer(offered(&[1, 2, 3])), []);
        assert!(j.settled.is_some());
        let mut next = offered(&[1, 2, 4]);
        next.insert(1, Revisions::from([("app".into(), "revised".into())]));
        assert_eq!(
            j.offer(next),
            [Change::Revised(1), Change::Withdrawn(3), Change::Joined(4)]
        );
        assert_eq!(j.settled, None);
        assert_eq!(j.waiting(&nobody), [1, 2, 3]);
    }

    #[test]
    fn a_damaged_record_is_refused_with_the_field_that_does_not_read() {
        let good = overtaken().record();
        let refused = |change: fn(&mut Value)| {
            let mut v = good.clone();
            change(&mut v);
            Judging::from_record(&v).expect_err("refused")
        };
        assert!(refused(|v| v["strategy"] = json!("coin")).contains("coin"));
        assert!(refused(|v| v["judges"][1]["number"] = json!(1)).contains("Judge 1 twice"));
        assert!(refused(|v| v["candidates"][1]["number"] = json!(1)).contains("candidate 1 twice"));
        assert!(refused(|v| v["ballots"][2]["choice"] = json!(1)).contains("ballot 3"));
        assert!(refused(|v| v["ownerDecides"] = Value::Null).contains("ownerDecides"));
    }
}
