//! The Judges of a competition: asking them, taking each one's ballot, counting the ballots once
//! every Judge has voted or ended, and who may then decide. A vote or a count changes records only:
//! the Coordinator merges the winner, once the item's checks pass on it.

mod ballots;
mod deciding;

use std::fmt::Write as _;

use nightshift_domain::competition::{Plan, Record, Standing, Verdict};
use nightshift_domain::judging::{
    listed, numbered, Authority, Ballot, Candidates, Finding, Judging, Recommended, Settled,
    Strategy, Vote,
};
use nightshift_domain::judging_words::examined;
use nightshift_infra::clock::{local_now, Precision};
use nightshift_infra::judging;
use nightshift_infra::judging::{Asking, Steps};

use super::super::quoted;
use super::{launch, load, lock, read_seat, refuse, save, seat_args, Args, Item, Stop};

pub(super) use ballots::{speaker, vote};
pub(super) use deciding::{count, decide, go_on_unbuilt};

/// Who gives the choice nobody made: the recommended candidate, taken at the shift's end.
const BY_DEFAULT: &str = "the default, no choice from the person";

/// How such a choice is told from the others, whatever stands around it.
const NO_CHOICE: &str = "no choice from the person";

/// Whose word the Coordinator recorded, after the one it names.
const FOR_A_JUDGE: &str = ", recorded by the Coordinator";

/// A competition's record as one command changes it, with the steps it tells the timeline.
struct Round<'a> {
    a: &'a Args,
    it: &'a Item,
    strategy: Strategy,
    record: Record,
    judging: Judging,
    steps: Steps<'a>,
    /// What to put to the owner once the record is written.
    recommended: Option<Verdict>,
    /// The candidates are no longer the ones an open question to the owner is about.
    changed: bool,
    /// What was taken and has commits no ballot examined.
    unexamined: Vec<usize>,
}

fn strategy_of(it: &Item, p: &Plan, id: &str) -> Result<Strategy, Stop> {
    p.strategy().map_err(|why| {
        refuse(
            format!("judging {why}"),
            format!(
                "set it with {} --judge \"<agents>\" --judging \"<strategy>\"",
                it.command("set", id)
            ),
        )
    })
}

fn on_offer(a: &Args, it: &Item) -> Result<Candidates, Stop> {
    judging::offer(&it.site, &it.shift, &a.item).map_err(|why| {
        refuse(
            format!("candidates {why}"),
            "fix what it names, then run this again",
        )
    })
}

/// The Judges of the item as what brings their votes is said to the caller.
pub(super) fn asking<'a>(a: &'a Args, it: &'a Item) -> Asking<'a> {
    Asking {
        site: &it.site,
        shift: &it.shift,
        item: &a.item,
        reach: &it.reach,
    }
}

impl<'a> Round<'a> {
    /// The record as it stands, its strategy, Judges and candidates brought up to date while nobody
    /// has decided. The caller holds the site lock.
    fn open(a: &'a Args, it: &'a Item, p: &Plan) -> Result<Self, Stop> {
        let strategy = strategy_of(it, p, &a.item)?;
        let mut record = load(a, it)?;
        let judging = record.judging.take().unwrap_or_default();
        let mut round = Self {
            a,
            it,
            strategy,
            record,
            judging,
            steps: Steps::of(&it.site, &a.item, &it.label),
            recommended: None,
            changed: false,
            unexamined: Vec::new(),
        };
        let now = on_offer(a, it)?;
        if round.judging.settled.is_none() {
            round.refresh(p, now);
        } else {
            round.unexamined = round.judging.unexamined(&now);
        }
        Ok(round)
    }

    /// Take the strategy and the Judges the item names, and the candidates as they are `now`.
    fn refresh(&mut self, p: &Plan, now: Candidates) {
        self.judging.strategy = self.strategy;
        self.judging.judges = numbered(&p.judge.models);
        self.judging.owner_decides = p.judge.person;
        self.steps
            .open(self.strategy, p.count, p.judge.models.len());
        let changes = self.judging.offer(now);
        self.steps.changed(&changes, &self.judging.candidates);
        self.changed |= !changes.is_empty();
    }

    /// The count and what to do next, or who it waits for.
    fn count_or_wait(&mut self) -> String {
        let running = self.running();
        if self.judging.waiting(&running).is_empty() {
            self.settle()
        } else {
            format!(
                "ok {}\n",
                asking(self.a, self.it).still_to_come(&self.judging, &running)
            )
        }
    }

    fn running(&self) -> std::collections::BTreeSet<usize> {
        judging::at_work(&self.it.site, &self.it.shift, &self.a.item)
    }

    /// Counts the ballots when every Judge has voted or ended, and takes a winner the vote is
    /// entitled to. What to do next, in words.
    fn settle(&mut self) -> String {
        let outcome = self.judging.count();
        self.steps.counted(&outcome);
        let mut out = String::new();
        for line in self.judging.count_words(&outcome) {
            put!(out, "count {line}\n");
        }
        if !outcome.missing.is_empty() {
            put!(
                out,
                "count No {} from Judge {}.\n",
                self.strategy.gives(),
                listed(&outcome.missing)
            );
        }
        // A recommendation given since the last ballot stands.
        let open = self
            .judging
            .recommended
            .as_ref()
            .is_none_or(|r| outcome.finding == Finding::Won(r.candidate) && r.with.is_empty());
        if let (Finding::Won(winner), true) = (&outcome.finding, open) {
            let winner = *winner;
            let verdict = Verdict {
                take: winner,
                with: Vec::new(),
                by: self.strategy.verdict_by().to_owned(),
                standing: if outcome.authority == Authority::Verdict {
                    Standing::Chosen
                } else {
                    Standing::Recommended
                },
                at: local_now(Precision::Minute),
                why: outcome.why(self.judging.judges.len()),
            };
            let told = self.record.verdicts.last().is_some_and(|v| {
                (v.take, &v.by, v.standing, &v.why)
                    == (verdict.take, &verdict.by, verdict.standing, &verdict.why)
            });
            if !told {
                self.steps.verdict(&verdict, decider(Authority::Verdict));
                self.record.verdicts.push(verdict.clone());
            }
            if outcome.authority == Authority::Verdict {
                self.judging.settled = Some(Settled {
                    by: Authority::Verdict,
                    candidate: winner,
                    with: Vec::new(),
                });
            } else {
                self.judging.recommended = Some(Recommended {
                    candidate: winner,
                    with: Vec::new(),
                });
                self.recommended = Some(verdict);
            }
        }
        put!(out, "next {}\n", self.next(outcome.authority));
        out
    }

    /// What the Coordinator does now.
    fn next(&self, authority: Authority) -> String {
        let id = &self.a.item;
        let choose = self.it.judge_command(id, "<n>");
        if let Some(s) = &self.judging.settled {
            return if self.unexamined.is_empty() {
                taken(self.a, self.it, &self.record, s.candidate)
            } else {
                asking(self.a, self.it).unexamined(&self.unexamined)
            };
        }
        match authority {
            Authority::Owner if !self.strategy.is_vote() => format!("the person decides: record your own recommendation with `{choose} --recommend --why \"<reason>\"`, park the choice, and carry on with the next item"),
            Authority::Owner if judging::answered(&self.it.site, id).is_some() => {
                let (_, said) = judging::answered(&self.it.site, id).unwrap_or_default();
                format!("the person answered ({said}): record it with `{choose} --by \"the person\" --why \"<their words>\"`")
            }
            Authority::Owner if self.judging.recommended.is_some() => {
                let default = self
                    .judging
                    .recommended
                    .as_ref()
                    .map_or_default(|r| default_command(self.it, id, r));
                format!("the person decides: the recommended candidate is put to them as a decision. Carry on with other items; when they answer, record it with `{choose} --by \"the person\" --why \"<their words>\"`. With no answer by the end of the shift, `{default}` takes the recommended one")
            }
            Authority::Owner => format!("the person decides and the vote names nobody: compare the candidates' evidence and put your own recommendation to them with `{choose} --recommend --why \"<reason>\"`"),
            Authority::Coordinator | Authority::Verdict => format!("the Coordinator decides: compare the candidates' evidence and record your choice with `{choose} --why \"<reason>\"`"),
        }
    }

    /// Record `ballot`, and the Coordinator's way of deciding its verdict with it.
    fn take_ballot(&mut self, ballot: Ballot, for_it: bool) {
        let judge = ballot.judge;
        let offer = self.judging.candidates.clone();
        self.steps.present(&offer);
        self.steps.ballot(&ballot);
        if let (Strategy::Coordinator, Vote::Single(take)) = (self.strategy, &ballot.vote) {
            self.record.verdicts.push(Verdict {
                take: *take,
                with: self.a.with.clone(),
                by: if for_it {
                    format!("judge {judge}{FOR_A_JUDGE}")
                } else {
                    format!("judge {judge}")
                },
                standing: Standing::Recommended,
                at: ballot.at.clone(),
                why: ballot.why.clone(),
            });
        }
        self.judging.ballots.push(ballot);
        // Whatever was recommended before did not know this ballot.
        self.judging.recommended = None;
    }

    /// Writes the record and the receipt's section, then puts a recommendation to the owner.
    fn close(mut self, held: nightshift_infra::lock::PidLock) -> Result<(), Stop> {
        self.record.judging = Some(self.judging);
        save(self.it, &self.record)?;
        self.steps.write();
        drop(held);
        match &self.recommended {
            Some(verdict) => put_to_owner(self.a, self.it, verdict),
            None if self.changed => judging::withdraw(&self.it.site, &self.a.item).map_err(|why| {
                refuse(
                    format!("decision the question to the person was not closed: {why}"),
                    "answer it with ns decide",
                )
            }),
            None => Ok(()),
        }
    }
}

/// How the timeline names who decided.
pub(super) fn decider(by: Authority) -> &'static str {
    match by {
        Authority::Verdict => "vote",
        Authority::Coordinator => "coordinator",
        Authority::Owner => "owner",
    }
}

/// What the Coordinator does with the candidate taken. A check that fails leaves the verdict as it
/// is and the branch unmerged.
fn taken(a: &Args, it: &Item, record: &Record, candidate: usize) -> String {
    let id = &a.item;
    let built = record.candidates.iter().find(|c| c.number == candidate);
    let branch = built.map_or("", |c| c.branch.as_str());
    let seat = built
        .and_then(|c| read_seat(&it.site, &c.seat).ok())
        .map_or_default(|said| {
            let words: Vec<String> = seat_args(&said).iter().map(|w| quoted(w)).collect();
            format!(" with `ns start-agent --item {id}{} {} --candidate {candidate} --follow-up \"<what failed>\"`", it.reach, words.join(" "))
        });
    format!("candidate {candidate} is taken: run the item's checks with its branch {branch} merged, and keep the merge and tick only when they pass. If one fails, leave the branch unmerged and have its Builder fix it{seat}, then ask the Judges again with {}", asking(a, it).again())
}

/// The command that takes what is recommended when the person gave no answer.
fn default_command(it: &Item, id: &str, recommended: &Recommended) -> String {
    let with: Vec<String> = recommended.with.iter().map(usize::to_string).collect();
    let with = if with.is_empty() {
        String::new()
    } else {
        format!(" --with {}", with.join(","))
    };
    format!(
        "{}{with} --by \"{BY_DEFAULT}\" --why \"<reason>\"",
        it.judge_command(id, &recommended.candidate.to_string())
    )
}

fn put_to_owner(a: &Args, it: &Item, verdict: &Verdict) -> Result<(), Stop> {
    judging::ask(&it.site, &a.item, &it.label, verdict).map_err(|why| {
        refuse(
            format!("decision the choice was not put to the person: {why}"),
            format!("run {} again", it.command("count", &a.item)),
        )
    })
}

/// Start the Judge `number` unless it has voted or is at work, and keep whether it was asked.
fn called(
    a: &Args,
    it: &Item,
    p: &Plan,
    (number, spec): (usize, &str),
    voted: bool,
) -> Result<bool, Stop> {
    let mut started = true;
    if voted {
        println!("ok judge {number} has voted on these candidates");
    } else if judging::at_work(&it.site, &it.shift, &a.item).contains(&number) {
        println!("ok judge {number} is at work");
    } else if !launch(it, &a.item, "judge", number, spec) {
        started = false;
    }
    let held = lock(it)?;
    let mut round = Round::open(a, it, p)?;
    if started {
        round.judging.asked.insert(number);
    } else {
        round.judging.asked.remove(&number);
    }
    round.close(held)?;
    Ok(started)
}

/// Starts the Judges that have no ballot on the candidates as they are now, a Judge asked before
/// included. One at work goes on.
pub(super) fn ask(a: &Args, it: &Item, p: &Plan) -> Result<u8, Stop> {
    let held = lock(it)?;
    let mut round = Round::open(a, it, p)?;
    if let Some(settled) = round.judging.settled.clone() {
        let now = on_offer(a, it)?;
        let revised = |(n, at): (&usize, _)| now.get(n).is_some_and(|new| new != at);
        if round.unexamined.is_empty() && !round.judging.candidates.iter().any(revised) {
            println!(
                "ok judges the competition is decided: candidate {} was taken",
                settled.candidate
            );
            return Ok(0);
        }
        round.judging.settled = None;
        round.refresh(p, now);
    }
    if round.judging.candidates.is_empty() {
        return Err(refuse(
            format!("judge no candidate of item {} holds a commit", a.item),
            "have a Builder commit its work, or work the item yourself",
        ));
    }
    let offer = round.judging.candidates.clone();
    round.steps.present(&offer);
    let (mut failed, total) = (0usize, p.judge.models.len());
    let voted: Vec<usize> = (1..=total)
        .filter(|n| round.judging.standing(*n).is_some())
        .collect();
    let without: Vec<usize> = round.judging.without.keys().copied().collect();
    round.close(held)?;
    for (number, spec) in (1..).zip(&p.judge.models) {
        if without.contains(&number) {
            println!("ok judge {number} is not started: the Coordinator went on without it");
            continue;
        }
        if !called(a, it, p, (number, spec), voted.contains(&number))? {
            failed += 1;
        }
    }
    let held = lock(it)?;
    let mut round = Round::open(a, it, p)?;
    let running = round.running();
    let waiting = round.judging.waiting(&running);
    if round.judging.settled.is_some() {
        println!("ok judges have voted: {}", it.command("show", &a.item));
    } else if waiting.is_empty() {
        print!("{}", round.settle());
        round.close(held)?;
    } else {
        println!(
            "ok judges {}",
            asking(a, it).still_to_come(&round.judging, &running)
        );
    }
    Ok(u8::from(failed > 0))
}

/// Puts the Coordinator's recommendation to the owner when the vote named nobody, and closes the
/// question once somebody has chosen.
pub(super) fn tell_owner(
    a: &Args,
    it: &Item,
    record: &Record,
    verdict: &Verdict,
    by: Authority,
) -> Result<(), Stop> {
    let votes = |j: &Judging| j.strategy.is_vote() && j.owner_decides;
    if verdict.standing == Standing::Recommended {
        return if record.judging.as_ref().is_some_and(votes) {
            put_to_owner(a, it, verdict)
        } else {
            Ok(())
        };
    }
    if by != Authority::Owner {
        return Ok(());
    }
    judging::chose(&it.site, &a.item, verdict.take).map_err(|why| {
        refuse(
            format!("decision the choice is recorded, but its question is still open: {why}"),
            "answer it with ns decide",
        )
    })
}

/// The judging as the record holds it, the revision each candidate is on now, and the command a
/// Judge votes with.
pub(super) fn show(a: &Args, it: &Item, record: &Record) -> String {
    let mut out = String::new();
    if let Some(why) = &record.damaged {
        put!(out, "judging the ballots cannot be read: {why}\n");
    }
    let now = match judging::offer(&it.site, &it.shift, &a.item) {
        Ok(now) => now,
        Err(why) => {
            put!(out, "examined unknown: {why}\n");
            return out;
        }
    };
    if !now.is_empty() {
        put!(out, "examined {}\n", examined(&now));
    }
    let Some(mut judging) = record.judging.clone() else {
        return out;
    };
    if judging.settled.is_some() {
        let moved = judging.unexamined(&now);
        if !moved.is_empty() {
            put!(out, "judging {}\n", asking(a, it).unexamined(&moved));
        }
    } else {
        judging.offer(now);
    }
    for line in judging.unbuilt_words() {
        put!(out, "judging {line}\n");
    }
    for (n, seat) in &judging.judges {
        put!(
            out,
            "ballot Judge {n} on {seat}: {}{}\n",
            judging.ballot_words(*n),
            judging
                .without
                .get(n)
                .map_or_default(|w| format!(": {}", w.why))
        );
    }
    let running = judging::at_work(&it.site, &it.shift, &a.item);
    let waiting = judging.waiting(&running);
    if judging.settled.is_none() && !waiting.is_empty() {
        put!(
            out,
            "count waits for Judge {}: {}\n",
            listed(&waiting),
            asking(a, it).still_to_come(&judging, &running)
        );
        return out;
    }
    let outcome = judging.count();
    for line in outcome.rounds_words() {
        put!(out, "count {line}\n");
    }
    put!(out, "count {}\n", outcome.words());
    out
}
