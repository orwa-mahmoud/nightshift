//! A competition's judging in words: the revisions a Judge says it examined, and the ballots, the
//! count and the outcome as the record, the receipt and the command line show them.

use std::fmt::Write as _;

use crate::judging::{
    listed, Ballot, Candidates, Finding, Judging, Outcome, Reason, Revisions, Round, Vote,
};

/// How much of a revision is shown, and the least of it that names one.
const SHOWN: usize = 10;
const LEAST: usize = 7;
/// Between a candidate's revisions when its work is in several places, in the order of their names.
const PLACES: char = '+';

fn revision(of: &Revisions) -> String {
    of.values()
        .map(|r| r.chars().take(SHOWN).collect::<String>())
        .collect::<Vec<_>>()
        .join(&PLACES.to_string())
}

/// The candidates and their revisions as a Judge names the ones it examined: `1=3f2a…,2=9c1b…`.
#[must_use]
pub fn examined(candidates: &Candidates) -> String {
    candidates
        .iter()
        .map(|(n, at)| format!("{n}={}", revision(at)))
        .collect::<Vec<_>>()
        .join(",")
}

/// The candidates `text` says were examined. A revision that names one `on_offer` is read as it;
/// any other is kept as written, so the ballot is told apart as cast on something else.
///
/// # Errors
/// The text is not a list of candidates and revisions.
pub fn read_examined(text: &str, on_offer: &Candidates) -> Result<Candidates, String> {
    let mut out = Candidates::new();
    for part in text.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let (number, said) = part
            .split_once('=')
            .and_then(|(n, said)| Some((n.trim().parse::<usize>().ok()?, said.trim())))
            .ok_or_else(|| format!("{part:?} is not a candidate and its revision, as 1=3f2a91c"))?;
        let said: Vec<&str> = said.split(PLACES).collect();
        let names = |now: &&Revisions| {
            now.len() == said.len()
                && now
                    .values()
                    .zip(&said)
                    .all(|(at, said)| said.len() >= LEAST && at.starts_with(said))
        };
        let read = on_offer.get(&number).filter(names).map_or_else(
            || {
                said.iter()
                    .enumerate()
                    .map(|(n, s)| (n.to_string(), (*s).to_owned()))
                    .collect()
            },
            Clone::clone,
        );
        if out.insert(number, read).is_some() {
            return Err(format!("candidate {number} is named twice"));
        }
    }
    Ok(out)
}

fn counted(many: usize, one: &str) -> String {
    format!("{many} {one}{}", if many == 1 { "" } else { "s" })
}

impl Vote {
    /// The vote as a sentence names it.
    #[must_use]
    pub fn words(&self) -> String {
        match self {
            Self::Single(choice) => format!("candidate {choice}"),
            Self::Ranking(order) => format!("candidates {}, best first", listed(order)),
        }
    }
}

impl Round {
    fn words(&self, place: usize) -> String {
        let totals: Vec<String> = self
            .totals
            .iter()
            .map(|(n, votes)| format!("candidate {n} has {}", counted(*votes, "vote")))
            .collect();
        let mut out = format!("Round {place}: {}.", totals.join(", "));
        if let Some(gone) = self.eliminated {
            put!(out, " Candidate {gone} leaves.");
        }
        for t in &self.transfers {
            put!(out, " Judge {}'s vote goes to candidate {}.", t.judge, t.to);
        }
        out
    }
}

impl Outcome {
    /// What the count found, in one sentence.
    #[must_use]
    pub fn words(&self) -> String {
        match &self.finding {
            Finding::Won(n) => format!("Candidate {n} won the vote."),
            Finding::NoMajority => "No candidate has more than half of the Judges.".to_owned(),
            Finding::TiedLast(tied) => format!(
                "Candidates {} tie for last place, so none can leave.",
                listed(tied)
            ),
            Finding::NoValidBallots => "No ballot counts.".to_owned(),
            Finding::NotPutToVote => "The Judges only recommend.".to_owned(),
        }
    }

    /// The rounds of the count, a line each.
    #[must_use]
    pub fn rounds_words(&self) -> Vec<String> {
        self.rounds
            .iter()
            .zip(1..)
            .map(|(r, n)| r.words(n))
            .collect()
    }

    /// How the winner won: its votes in the last round, and the Judges that cast none.
    #[must_use]
    pub fn why(&self, judges: usize) -> String {
        let Finding::Won(winner) = self.finding else {
            return self.words();
        };
        let last = self.rounds.last();
        let votes = last.and_then(|r| r.totals.get(&winner)).copied();
        let mut out = format!(
            "{} in round {}, with {} needed, from {}.",
            counted(votes.unwrap_or(0), "vote"),
            self.rounds.len(),
            self.needed.unwrap_or(0),
            counted(judges, "Judge")
        );
        if !self.missing.is_empty() {
            put!(out, " No vote from Judge {}.", listed(&self.missing));
        }
        out
    }
}

impl Judging {
    /// What the ballots came to, a line each: every round of a vote, or what each Judge recommends
    /// where there is none, then the finding.
    #[must_use]
    pub fn count_words(&self, outcome: &Outcome) -> Vec<String> {
        let recommended = self.judges.keys().filter_map(|judge| {
            let ballot = self.standing(*judge)?;
            Some(format!("Judge {judge} recommends {}.", ballot.vote.words()))
        });
        let mut out = if self.strategy.is_vote() {
            outcome.rounds_words()
        } else {
            recommended.collect()
        };
        out.push(outcome.words());
        out
    }

    /// Where the ballot of `judge` stands: its vote, or why it has none that counts.
    #[must_use]
    pub fn ballot_words(&self, judge: usize) -> String {
        let given = self.strategy.gives();
        if let Some(ballot) = self.standing(judge) {
            let vote = ballot.vote.words();
            return if ballot.by_coordinator {
                format!("{vote}, recorded by the Coordinator after the Judge ended")
            } else {
                vote
            };
        }
        if self.without.contains_key(&judge) {
            return format!("no {given}, the Coordinator went on without it");
        }
        let last = self.ballots.iter().rev().find(|b| b.judge == judge);
        last.and_then(|b| self.check(b).err())
            .map_or(format!("no {given}"), |why| {
                format!("no {given} that counts: {why}")
            })
    }

    /// The reasons of the ballot of `judge`, or of going on without it.
    #[must_use]
    pub fn reasons(&self, judge: usize) -> &str {
        self.standing(judge)
            .map(|b| b.why.as_str())
            .or_else(|| self.without.get(&judge).map(|w| w.why.as_str()))
            .unwrap_or_default()
    }

    /// The candidates the Coordinator went on without, a line each.
    #[must_use]
    pub fn unbuilt_words(&self) -> Vec<String> {
        self.unbuilt
            .iter()
            .map(|(n, w)| {
                format!(
                    "Candidate {n} was not built, and the Coordinator went on without it, {}: {}",
                    w.at, w.why
                )
            })
            .collect()
    }

    /// The ballots that do not count, a line each.
    #[must_use]
    pub fn set_aside_words(&self, outcome: &Outcome) -> Vec<String> {
        outcome
            .set_aside
            .iter()
            .filter_map(|s| Some((s, self.ballots.get(s.ballot)?)))
            .map(|(s, b)| set_aside(b, &s.reason))
            .collect()
    }
}

fn set_aside(ballot: &Ballot, reason: &Reason) -> String {
    // What the Judge had to do then is no news to whoever reads the record.
    let why = match reason {
        Reason::Stale(changed) => format!("candidate {} changed after it", listed(changed)),
        other => other.to_string(),
    };
    format!(
        "Judge {} for {}, {}: {why}.",
        ballot.judge,
        ballot.vote.words(),
        ballot.at
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::judging::Strategy;

    fn offer() -> Candidates {
        let at = |app: &str, api: &str| {
            Revisions::from([("api".into(), api.into()), ("app".into(), app.into())])
        };
        Candidates::from([
            (1, at("aaaaaaaaaaaaaaaa", "bbbbbbbbbbbbbbbb")),
            (2, at("cccccccccccccccc", "dddddddddddddddd")),
        ])
    }

    #[test]
    fn what_a_judge_was_shown_reads_back_as_the_candidates_on_offer() {
        let shown = examined(&offer());
        assert_eq!(shown, "1=bbbbbbbbbb+aaaaaaaaaa,2=dddddddddd+cccccccccc");
        assert_eq!(read_examined(&shown, &offer()), Ok(offer()));
    }

    #[test]
    fn an_earlier_revision_a_short_one_and_a_candidate_left_out_make_the_ballot_stale() {
        let judging = Judging {
            strategy: Strategy::Majority,
            judges: crate::judging::numbered(&["claude".to_owned()]),
            candidates: offer(),
            ..Judging::default()
        };
        for (said, changed) in [
            ("1=bbbbbbbbbb+aaaaaaaaaa,2=dddddddddd+eeeeeeeeee", vec![2]),
            ("1=bbbbbbbbbb,2=dddddddddd+cccccccccc", vec![1]),
            ("1=bb+aa,2=dddddddddd+cccccccccc", vec![1]),
            ("2=dddddddddd+cccccccccc", vec![1]),
            ("", vec![1, 2]),
        ] {
            let ballot = Ballot {
                judge: 1,
                examined: read_examined(said, &offer()).expect("reads"),
                vote: Vote::Single(2),
                at: String::new(),
                why: String::new(),
                by_coordinator: false,
            };
            assert_eq!(
                judging.check(&ballot),
                Err(Reason::Stale(changed)),
                "{said}"
            );
        }
        assert!(read_examined("1", &offer()).is_err());
        assert!(read_examined("1=aaaaaaa,1=aaaaaaa", &offer()).is_err());
    }
}
