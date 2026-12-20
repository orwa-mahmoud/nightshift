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

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{json, Map, Value};

use crate::json::text_field;

pub(crate) static JUDGING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^[-*]\s+\**judging\**\s*:\**\s*(.*)$").expect("compiles"));

/// How a competition's winner is found.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Strategy {
    /// The Coordinator compares the evidence. A Judge's ballot is a recommendation.
    #[default]
    Coordinator,
    /// The candidate chosen by more than half of the configured Judges.
    Majority,
    /// Every Judge ranks every candidate; instant runoff finds the winner.
    Ranked,
}

/// A `Judging:` line that names no strategy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownStrategy(pub String);

impl fmt::Display for UnknownStrategy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "cannot read the judging strategy {:?}: write \"{}\", \"{}\" or \"{}\"",
            self.0,
            Strategy::Coordinator.words(),
            Strategy::Majority.words(),
            Strategy::Ranked.words()
        )
    }
}

impl std::error::Error for UnknownStrategy {}

/// Why an item's way of finding the winner cannot work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unworkable {
    Unknown(UnknownStrategy),
    /// A vote with nobody to cast one.
    NoJudges(Strategy),
    /// A vote with the Coordinator among its Judges.
    CoordinatorVotes(Strategy),
}

impl Unworkable {
    /// The contract's key for it.
    #[must_use]
    pub fn key(&self) -> &'static str {
        match self {
            Self::Unknown(_) => "unknown",
            Self::NoJudges(_) => "noJudges",
            Self::CoordinatorVotes(_) => "coordinatorVotes",
        }
    }
}

impl fmt::Display for Unworkable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown(words) => words.fmt(f),
            Self::NoJudges(strategy) => write!(
                f,
                "{} needs Judges: name one agent or more",
                strategy.words()
            ),
            Self::CoordinatorVotes(strategy) => write!(
                f,
                "the Coordinator casts no ballot in {}: leave it out, it decides what the vote does not",
                strategy.words()
            ),
        }
    }
}

impl std::error::Error for Unworkable {}

impl Strategy {
    /// The strategy as an item's line writes it.
    #[must_use]
    pub fn words(self) -> &'static str {
        match self {
            Self::Coordinator => "coordinator decides",
            Self::Majority => "majority vote",
            Self::Ranked => "ranked voting",
        }
    }

    /// The strategy as a record and the app name it.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Coordinator => "coordinator",
            Self::Majority => "majority",
            Self::Ranked => "ranked",
        }
    }

    /// The strategy its key names.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        [Self::Coordinator, Self::Majority, Self::Ranked]
            .into_iter()
            .find(|s| s.key() == key)
    }

    /// The strategy a person's words name; no words name the default.
    ///
    /// # Errors
    /// The words name no strategy.
    pub fn parse(words: &str) -> Result<Self, UnknownStrategy> {
        let words = words.trim().trim_end_matches('.');
        match words.to_ascii_lowercase().as_str() {
            "" | "coordinator" | "coordinator decides" | "the coordinator decides" => {
                Ok(Self::Coordinator)
            }
            "majority" | "majority vote" => Ok(Self::Majority),
            "ranked" | "ranked vote" | "ranked voting" => Ok(Self::Ranked),
            _ => Err(UnknownStrategy(words.to_owned())),
        }
    }

    /// Whether the Judges' ballots find the winner.
    #[must_use]
    pub fn is_vote(self) -> bool {
        self != Self::Coordinator
    }

    /// Who gives the verdict a vote finds, as a verdict names them.
    #[must_use]
    pub fn verdict_by(self) -> &'static str {
        match self {
            Self::Coordinator => "the coordinator",
            Self::Majority => "a majority vote",
            Self::Ranked => "a ranked vote",
        }
    }

    /// The line under an item that names the strategy, without its indent. An item with no such
    /// line has the default.
    #[must_use]
    pub fn line(self) -> String {
        format!("- Judging: {}", self.words())
    }
}

/// The strategy an item names, from the lines under its own line: its first `Judging:` line, or
/// the default with none.
///
/// # Errors
/// The line names no strategy.
pub fn in_body(body: &[&str]) -> Result<Strategy, UnknownStrategy> {
    body.iter()
        .find_map(|line| JUDGING.captures(line.trim()))
        .map_or(Ok(Strategy::default()), |found| Strategy::parse(&found[1]))
}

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

/// Where a ballot says who recorded it, when that is not the Judge.
const CAST_BY: &str = "castBy";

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
    /// The strategy leaves the choice to the Coordinator; the totals are recommendations.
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
    /// Every round in order: one for a majority vote, none when no ballot counts.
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
        let (rounds, finding) = if standing.is_empty() {
            let finding = match self.strategy {
                Strategy::Coordinator => Finding::NotPutToVote,
                Strategy::Majority | Strategy::Ranked => Finding::NoValidBallots,
            };
            (Vec::new(), finding)
        } else {
            self.rounds(&standing, needed)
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

    /// The rounds and what they found. A single choice is counted once; a ranking is counted
    /// again after each elimination, until a candidate wins or last place is tied.
    fn rounds(
        &self,
        standing: &BTreeMap<usize, &Ballot>,
        needed: Option<usize>,
    ) -> (Vec<Round>, Finding) {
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
            let Some(needed) = needed else {
                rounds.push(round);
                return (rounds, Finding::NotPutToVote);
            };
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

    /// What the competition keeps: everything the count follows from, and the outcome for whoever
    /// reads the record.
    #[must_use]
    pub fn record(&self) -> Value {
        let judges: Vec<Value> = self
            .judges
            .iter()
            .map(|(number, seat)| json!({ "number": number, "seat": seat }))
            .collect();
        json!({
            "strategy": self.strategy.key(),
            "judges": judges,
            "ownerDecides": self.owner_decides,
            "candidates": candidates_json(&self.candidates),
            "ballots": self.ballots.iter().map(Ballot::to_json).collect::<Vec<_>>(),
            "outcome": self.count().to_json(),
            "asked": self.asked,
            "without": self.without.iter().map(|(judge, w)| json!({
                "judge": judge, "at": w.at, "why": w.why,
            })).collect::<Vec<_>>(),
            "unbuilt": self.unbuilt.iter().map(|(candidate, w)| json!({
                "candidate": candidate, "at": w.at, "why": w.why,
            })).collect::<Vec<_>>(),
            "recommended": self.recommended.as_ref().map(|r| json!({
                "candidate": r.candidate, "with": r.with,
            })),
            "settled": self.settled.as_ref().map(|s| json!({
                "by": s.by.key(), "candidate": s.candidate, "with": s.with,
            })),
        })
    }

    /// The judging a record holds. Its outcome is not read: [`Judging::count`] gives it again.
    ///
    /// # Errors
    /// The field that does not read.
    pub fn from_record(v: &Value) -> Result<Self, String> {
        let strategy = text_field(v, "strategy")?;
        let mut judges = Judges::new();
        for judge in list(v, "judges")? {
            let number = number(judge, "number")?;
            if judges.insert(number, text_field(judge, "seat")?).is_some() {
                return Err(format!("judges names Judge {number} twice"));
            }
        }
        Ok(Self {
            strategy: Strategy::from_key(&strategy)
                .ok_or_else(|| format!("strategy names no judging strategy: {strategy:?}"))?,
            judges,
            owner_decides: v
                .get("ownerDecides")
                .and_then(Value::as_bool)
                .ok_or("ownerDecides must be true or false")?,
            candidates: candidates_from(v, "candidates")?,
            ballots: list(v, "ballots")?
                .iter()
                .enumerate()
                .map(|(n, b)| Ballot::from_json(b).map_err(|e| format!("ballot {}: {e}", n + 1)))
                .collect::<Result<_, _>>()?,
            asked: v
                .get("asked")
                .map_or(Ok(Vec::new()), |_| numbers(v, "asked"))?
                .into_iter()
                .collect(),
            without: gone_on_without(v, "without", "judge")?,
            unbuilt: gone_on_without(v, "unbuilt", "candidate")?,
            recommended: v
                .get("recommended")
                .filter(|r| !r.is_null())
                .map(|r| {
                    Ok::<_, String>(Recommended {
                        candidate: number(r, "candidate")?,
                        with: numbers(r, "with")?,
                    })
                })
                .transpose()?,
            settled: v
                .get("settled")
                .filter(|s| !s.is_null())
                .map(Settled::from_json)
                .transpose()?,
        })
    }
}

/// The decisions to go on without somebody in the field `key`, each by its `of`; none in a record
/// that has no such field.
fn gone_on_without(v: &Value, key: &str, of: &str) -> Result<BTreeMap<usize, Without>, String> {
    if v.get(key).is_none() {
        return Ok(BTreeMap::new());
    }
    list(v, key)?
        .iter()
        .map(|w| {
            let decided = Without {
                at: text_field(w, "at")?,
                why: text_field(w, "why")?,
            };
            Ok((number(w, of)?, decided))
        })
        .collect()
}

impl Settled {
    fn from_json(v: &Value) -> Result<Self, String> {
        let by = text_field(v, "by")?;
        Ok(Self {
            by: Authority::from_key(&by).ok_or_else(|| format!("by names nobody: {by:?}"))?,
            candidate: number(v, "candidate")?,
            with: numbers(v, "with")?,
        })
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

impl Ballot {
    /// The ballot as a record holds it.
    #[must_use]
    pub fn to_json(&self) -> Value {
        let (field, vote) = match &self.vote {
            Vote::Single(choice) => ("choice", json!(choice)),
            Vote::Ranking(order) => ("ranking", json!(order)),
        };
        let mut out = json!({
            "judge": self.judge,
            "examined": candidates_json(&self.examined),
            field: vote,
            "at": self.at,
            "why": self.why,
        });
        if self.by_coordinator {
            out[CAST_BY] = json!(Authority::Coordinator.key());
        }
        out
    }

    /// The ballot a record or a Judge's answer holds.
    ///
    /// # Errors
    /// The field that does not read.
    pub fn from_json(v: &Value) -> Result<Self, String> {
        let vote = match (v.get("choice"), v.get("ranking")) {
            (Some(_), None) => Vote::Single(number(v, "choice")?),
            (None, Some(_)) => Vote::Ranking(numbers(v, "ranking")?),
            _ => return Err("a ballot has either a choice or a ranking".to_owned()),
        };
        Ok(Self {
            judge: number(v, "judge")?,
            examined: candidates_from(v, "examined")?,
            vote,
            at: text_field(v, "at")?,
            why: text_field(v, "why")?,
            by_coordinator: v.get(CAST_BY).and_then(Value::as_str)
                == Some(Authority::Coordinator.key()),
        })
    }
}

impl Outcome {
    /// The outcome as a record and the app hold it.
    #[must_use]
    pub fn to_json(&self) -> Value {
        let (winner, tied) = match &self.finding {
            Finding::Won(winner) => (Some(*winner), &[][..]),
            Finding::TiedLast(tied) => (None, &tied[..]),
            Finding::NoMajority | Finding::NoValidBallots | Finding::NotPutToVote => {
                (None, &[][..])
            }
        };
        let set_aside: Vec<Value> = self
            .set_aside
            .iter()
            .map(|s| {
                json!({
                    "ballot": s.ballot,
                    "judge": s.judge,
                    "reason": s.reason.key(),
                    "candidates": s.reason.candidates(),
                })
            })
            .collect();
        json!({
            "finding": self.finding.key(),
            "winner": winner,
            "tied": tied,
            "authority": self.authority.key(),
            "needed": self.needed,
            "rounds": self.rounds.iter().map(Round::to_json).collect::<Vec<_>>(),
            "missing": self.missing,
            "setAside": set_aside,
        })
    }
}

impl Round {
    fn to_json(&self) -> Value {
        let totals: Vec<Value> = self
            .totals
            .iter()
            .map(|(candidate, votes)| json!({ "candidate": candidate, "votes": votes }))
            .collect();
        let transfers: Vec<Value> = self
            .transfers
            .iter()
            .map(|t| json!({ "judge": t.judge, "to": t.to }))
            .collect();
        json!({ "totals": totals, "eliminated": self.eliminated, "transfers": transfers })
    }
}

fn candidates_json(candidates: &Candidates) -> Value {
    candidates
        .iter()
        .map(|(number, revisions)| {
            let revisions: Map<String, Value> = revisions
                .iter()
                .map(|(place, revision)| (place.clone(), json!(revision)))
                .collect();
            json!({ "number": number, "revisions": revisions })
        })
        .collect()
}

fn candidates_from(v: &Value, field: &str) -> Result<Candidates, String> {
    let mut out = Candidates::new();
    for candidate in list(v, field)? {
        let number = number(candidate, "number")?;
        let revisions = candidate
            .get("revisions")
            .and_then(Value::as_object)
            .and_then(|all| {
                all.iter()
                    .map(|(place, revision)| Some((place.clone(), revision.as_str()?.to_owned())))
                    .collect::<Option<Revisions>>()
            })
            .ok_or_else(|| {
                format!("{field}: candidate {number} must give its revisions as text")
            })?;
        if out.insert(number, revisions).is_some() {
            return Err(format!("{field} names candidate {number} twice"));
        }
    }
    Ok(out)
}

fn list<'a>(v: &'a Value, field: &str) -> Result<&'a Vec<Value>, String> {
    v.get(field)
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{field} must be a list"))
}

fn whole(v: &Value) -> Option<usize> {
    v.as_u64().and_then(|n| usize::try_from(n).ok())
}

fn number(v: &Value, field: &str) -> Result<usize, String> {
    v.get(field)
        .and_then(whole)
        .ok_or_else(|| format!("{field} must be a whole number"))
}

fn numbers(v: &Value, field: &str) -> Result<Vec<usize>, String> {
    list(v, field)?
        .iter()
        .map(|n| whole(n).ok_or_else(|| format!("{field} must list whole numbers")))
        .collect()
}

#[cfg(test)]
mod tests {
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
        assert_eq!(outcome.rounds[0].totals[&3], 2);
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
