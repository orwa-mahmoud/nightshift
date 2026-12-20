//! The Judges of a competition: asking them, taking each one's ballot, counting the ballots once
//! every Judge has voted or ended, and who may then decide. A vote or a count changes records only:
//! the Coordinator merges the winner, once the item's checks pass on it.

use std::fmt::Write as _;

use nightshift_domain::competition::{Plan, Record, Standing, Verdict};
use nightshift_domain::judging::{
    listed, numbered, Authority, Ballot, Candidates, Finding, Judging, Reason, Settled, Strategy,
    Vote,
};
use nightshift_domain::judging_words::{examined, read_examined};
use nightshift_domain::shift_records::AgentRole;
use nightshift_infra::clock::{local_now, Precision};
use nightshift_infra::judging::{self, Steps};

use super::{launch, load, lock, planned, refuse, save, usage, Args, Item, Stop};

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
}

fn strategy_of(p: &Plan, id: &str) -> Result<Strategy, Stop> {
    p.strategy().map_err(|why| {
        refuse(
            format!("judging {why}"),
            format!("set it with ns competition set --item {id} --judge \"<agents>\" --judging \"<strategy>\""),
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

impl<'a> Round<'a> {
    /// The record as it stands, its strategy, Judges and candidates brought up to date while nobody
    /// has decided. The caller holds the site lock.
    fn open(a: &'a Args, it: &'a Item, p: &Plan) -> Result<Self, Stop> {
        let strategy = strategy_of(p, &a.item)?;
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
        };
        if round.judging.settled.is_none() {
            let now = on_offer(a, it)?;
            round.refresh(p, now);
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

    fn running(&self) -> std::collections::BTreeSet<usize> {
        judging::at_work(&self.it.site, &self.it.shift, &self.a.item)
    }

    /// Counts the ballots when every Judge has voted or ended, and takes a winner the vote is
    /// entitled to. What to do next, in words.
    fn settle(&mut self) -> String {
        let outcome = self.judging.count();
        self.steps.counted(&outcome);
        let mut out = String::new();
        for line in outcome.rounds_words() {
            put!(out, "count {line}\n");
        }
        put!(out, "count {}\n", outcome.words());
        if !outcome.missing.is_empty() {
            put!(
                out,
                "count No vote from Judge {}.\n",
                listed(&outcome.missing)
            );
        }
        if let Finding::Won(winner) = outcome.finding {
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
                self.recommended = Some(verdict);
            }
        }
        put!(out, "next {}\n", self.next(outcome.authority));
        out
    }

    /// What the Coordinator does now.
    fn next(&self, authority: Authority) -> String {
        let id = &self.a.item;
        let choose = format!("ns competition judge --item {id} --candidate <n>");
        if let Some(s) = &self.judging.settled {
            return taken(&self.record, s.candidate, id);
        }
        match authority {
            Authority::Owner if !self.strategy.is_vote() => format!("the person decides: record your own recommendation with `{choose} --recommend --why \"<reason>\"`, park the choice, and carry on with the next item"),
            Authority::Owner if judging::answered(&self.it.site, id).is_some() => {
                let (_, said) = judging::answered(&self.it.site, id).unwrap_or_default();
                format!("the person answered ({said}): record it with `{choose} --by \"the person\" --why \"<their words>\"`")
            }
            Authority::Owner if self.recommended.is_some() => format!("the person decides: the vote's winner is put to them as a decision. Carry on with other items; when they answer, record it with `{choose} --by \"the person\" --why \"<their words>\"`. With no answer by the end of the shift, `{choose} --by \"the default, no choice from the person\" --why \"<reason>\"` takes the recommended one"),
            Authority::Owner => format!("the person decides and the vote names nobody: compare the candidates' evidence and put your own recommendation to them with `{choose} --recommend --why \"<reason>\"`"),
            Authority::Coordinator | Authority::Verdict => format!("the Coordinator decides: compare the candidates' evidence and record your choice with `{choose} --why \"<reason>\"`"),
        }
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
fn taken(record: &Record, candidate: usize, id: &str) -> String {
    let branch = record
        .candidates
        .iter()
        .find(|c| c.number == candidate)
        .map_or("", |c| c.branch.as_str());
    format!("candidate {candidate} is taken: run the item's checks with its branch {branch} merged, and keep the merge and tick only when they pass. If one fails, leave the branch unmerged and have its Builder fix it with `ns start-agent --item {id} --host <its host> --candidate {candidate}`, then ask the Judges again with `ns competition start --item {id} --judges`")
}

fn put_to_owner(a: &Args, it: &Item, verdict: &Verdict) -> Result<(), Stop> {
    judging::ask(&it.site, &a.item, &it.label, verdict).map_err(|why| {
        refuse(
            format!("decision the choice was not put to the person: {why}"),
            format!("run ns competition count --item {} again", a.item),
        )
    })
}

/// Starts the Judges that have no ballot on the candidates as they are now, a Judge asked before
/// included. One at work goes on.
pub(super) fn ask(a: &Args, it: &Item, p: &Plan) -> Result<u8, Stop> {
    let mut held = lock(it)?;
    let mut round = Round::open(a, it, p)?;
    if let Some(settled) = round.judging.settled.clone() {
        let now = on_offer(a, it)?;
        let revised = |(n, at): (&usize, _)| now.get(n).is_some_and(|new| new != at);
        if !round.judging.candidates.iter().any(revised) {
            println!(
                "ok judges the competition is decided: candidate {} was taken",
                settled.candidate
            );
            return Ok(0);
        }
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
    round.close(held)?;
    for (number, spec) in (1..).zip(&p.judge.models) {
        if voted.contains(&number) {
            println!("ok judge {number} has voted on these candidates");
        } else if judging::at_work(&it.site, &it.shift, &a.item).contains(&number) {
            println!("ok judge {number} is at work");
        } else if !launch(it, &a.item, "judge", number, spec) {
            failed += 1;
        }
        held = lock(it)?;
        let mut round = Round::open(a, it, p)?;
        round.judging.asked.insert(number);
        round.close(held)?;
    }
    held = lock(it)?;
    let mut round = Round::open(a, it, p)?;
    let waiting = round.judging.waiting(&round.running());
    if round.judging.settled.is_some() {
        println!(
            "ok judges have voted: ns competition show --item {}",
            a.item
        );
    } else if waiting.is_empty() {
        print!("{}", round.settle());
        round.close(held)?;
    } else {
        println!("ok judges Judge {} to vote; the count runs with the last vote. If a Judge ends without one, run `ns competition count --item {}`", listed(&waiting), a.item);
    }
    Ok(u8::from(failed > 0))
}

/// The number of the Judge that votes: the one that calls, or the one `--judge` names.
fn voter(a: &Args, it: &Item) -> Result<usize, Stop> {
    let named = if a.judge.is_empty() {
        None
    } else {
        Some(super::number(&a.judge, "--judge")?)
    };
    match (it.caller, named) {
        (Some(AgentRole::Judge(own)), None) => Ok(own as usize),
        (Some(AgentRole::Judge(own)), Some(n)) if n != own as usize => Err(refuse(
            format!("ballot you are Judge {own}, not Judge {n}"),
            format!("vote with --judge {own}"),
        )),
        (Some(AgentRole::Builder | AgentRole::Review | AgentRole::Candidate(_)), _) => Err(refuse(
            "ballot only a Judge votes",
            "leave the vote to the Judges",
        )),
        (_, Some(n)) => Ok(n),
        (None, None) => Err(usage("vote needs --judge with the number of the Judge")),
    }
}

fn ballot(a: &Args, judge: usize, offer: &Candidates) -> Result<Ballot, Stop> {
    let vote = match (a.candidate, a.ranking.is_empty()) {
        (0, false) => Vote::Ranking(a.ranking.clone()),
        (n, true) if n > 0 => Vote::Single(n),
        _ => return Err(usage("vote needs --candidate or --ranking")),
    };
    if a.why.trim().is_empty() {
        return Err(usage("vote needs --why with the reasons"));
    }
    let said = a.examined.as_deref().ok_or_else(|| {
        refuse(
            "ballot names no revisions it examined",
            format!("read the candidates at the commits ns competition show --item {} lists, then vote with the --examined it gives", a.item),
        )
    })?;
    Ok(Ballot {
        judge,
        examined: read_examined(said, offer).map_err(|why| usage(format!("--examined: {why}")))?,
        vote,
        at: local_now(Precision::Minute),
        why: a.why.trim().to_owned(),
    })
}

/// Records one Judge's ballot, in place of its earlier one, and counts with the last.
pub(super) fn vote(a: &Args, it: &Item) -> Result<String, Stop> {
    let p = planned(a, it)?;
    let judge = voter(a, it)?;
    let held = lock(it)?;
    let mut round = Round::open(a, it, &p)?;
    let decided = |candidate: usize| {
        refuse(
            format!("ballot the competition is decided: candidate {candidate} was taken"),
            "nothing is left to do here; stop",
        )
    };
    if let Some(settled) = &round.judging.settled {
        return Err(decided(settled.candidate));
    }
    let ballot = ballot(a, judge, &round.judging.candidates)?;
    if let Err(reason) = round.judging.check(&ballot) {
        let reach = a
            .project
            .as_ref()
            .filter(|_| !a.shift.is_empty())
            .map_or_default(|project| judging::reach(project, &a.shift));
        let offer = &round.judging.candidates;
        let command = judging::vote_command(&a.item, judge, round.strategy, offer, &reach);
        let repair = match reason {
            Reason::UnknownJudge => format!(
                "item {} has Judge {}",
                a.item,
                listed(&round.judging.judges.keys().copied().collect::<Vec<_>>())
            ),
            _ => format!("vote again with {command}"),
        };
        round.close(held)?;
        return Err(refuse(format!("ballot {reason}"), repair));
    }
    if !a.with.is_empty() && round.strategy.is_vote() {
        return Err(refuse(
            "ballot a vote takes one candidate, not parts of others",
            "leave out --with and say in --why what is worth keeping from the others",
        ));
    }
    let earlier = round.judging.standing(judge);
    let same = earlier.is_some_and(|b| b.vote == ballot.vote && b.why == ballot.why);
    let replaces = earlier.is_some() && !same;
    let mut out = format!("ok ballot of Judge {judge} for {}", ballot.vote.words());
    if same {
        out.push_str(" was already recorded");
    } else {
        let offer = round.judging.candidates.clone();
        round.steps.present(&offer);
        round.steps.ballot(&ballot);
        if let (Strategy::Coordinator, Vote::Single(take)) = (round.strategy, &ballot.vote) {
            round.record.verdicts.push(Verdict {
                take: *take,
                with: a.with.clone(),
                by: format!("judge {judge}"),
                standing: Standing::Recommended,
                at: ballot.at.clone(),
                why: ballot.why.clone(),
            });
        }
        round.judging.ballots.push(ballot);
        out.push_str(if replaces {
            " recorded in place of its earlier one"
        } else {
            " recorded"
        });
    }
    out.push('\n');
    let waiting = round.judging.waiting(&round.running());
    if waiting.is_empty() {
        out.push_str(&round.settle());
    } else {
        put!(out, "ok still to vote: Judge {}\n", listed(&waiting));
    }
    round.close(held)?;
    Ok(out)
}

/// Counts the ballots once every Judge has voted or ended. Counting again changes nothing.
pub(super) fn count(a: &Args, it: &Item) -> Result<String, Stop> {
    let p = planned(a, it)?;
    let held = lock(it)?;
    let mut round = Round::open(a, it, &p)?;
    if round.judging.settled.is_none() {
        still_waiting(a, &round.judging, &round.running())?;
        let out = round.settle();
        round.close(held)?;
        return Ok(out);
    }
    let outcome = round.judging.count();
    let mut out = String::new();
    for line in outcome.rounds_words() {
        put!(out, "count {line}\n");
    }
    put!(
        out,
        "count {}\nnext {}\n",
        outcome.words(),
        round.next(outcome.authority)
    );
    Ok(out)
}

/// Refuses while a Judge is still to vote, with what brings its vote.
fn still_waiting(
    a: &Args,
    judging: &Judging,
    running: &std::collections::BTreeSet<usize>,
) -> Result<(), Stop> {
    let waiting = judging.waiting(running);
    if waiting.is_empty() {
        return Ok(());
    }
    let at_work: Vec<usize> = waiting
        .iter()
        .filter(|n| running.contains(n))
        .copied()
        .collect();
    Err(refuse(
        format!(
            "count no vote on the current candidates from Judge {}",
            listed(&waiting)
        ),
        if at_work.len() == waiting.len() {
            "they are at work: carry on with other items and count when they have ended".to_owned()
        } else {
            format!(
                "ask them with ns competition start --item {} --judges",
                a.item
            )
        },
    ))
}

/// Whether `verdict` may be given now, and by what authority: `None` when it is one Judge's word.
/// The vote's winner binds the Coordinator, and the person's word is always theirs.
pub(super) fn decide(
    a: &Args,
    it: &Item,
    record: &mut Record,
    verdict: &Verdict,
) -> Result<Option<Authority>, Stop> {
    let chosen = verdict.standing == Standing::Chosen;
    let judge_calls = matches!(it.caller, Some(AgentRole::Judge(_)));
    let a_judge = judge_calls || verdict.by.to_lowercase().starts_with("judge ");
    let person = verdict.by.to_lowercase().starts_with("the person");
    let plan = nightshift_domain::competition::of_label(&it.punch, &it.label);
    let voted = plan
        .as_ref()
        .and_then(|p| p.strategy().ok())
        .filter(|s| s.is_vote());
    if let (Some(strategy), Some(p)) = (voted, &plan) {
        if a_judge {
            return Err(refuse(
                format!("judge this item is judged by {}", strategy.words()),
                format!("vote with ns competition vote; ns competition show --item {} gives the command", a.item),
            ));
        }
        record.judging = Some(judged_by_vote(a, it, p, record, verdict, person)?);
    }
    let by = if person {
        Authority::Owner
    } else {
        match record.judging.as_ref().map(|j| j.count().finding) {
            Some(Finding::Won(n)) if n == verdict.take && verdict.with.is_empty() => {
                Authority::Verdict
            }
            _ => Authority::Coordinator,
        }
    };
    if let Some(judging) = record.judging.as_mut().filter(|_| chosen) {
        judging.settled = Some(Settled {
            by,
            candidate: verdict.take,
            with: verdict.with.clone(),
        });
    }
    Ok((!a_judge).then_some(by))
}

/// The judging as it stands when the Coordinator or the person speaks, refused when it is not
/// theirs to decide.
fn judged_by_vote(
    a: &Args,
    it: &Item,
    p: &Plan,
    record: &Record,
    verdict: &Verdict,
    person: bool,
) -> Result<Judging, Stop> {
    let held = record.judging.clone().unwrap_or_default();
    if let Some(settled) = &held.settled {
        if person {
            return Ok(held);
        }
        return Err(refuse(
            format!(
                "judge the competition is decided: candidate {} was taken",
                settled.candidate
            ),
            taken(record, settled.candidate, &a.item),
        ));
    }
    let mut now = held;
    now.judges = numbered(&p.judge.models);
    now.strategy = strategy_of(p, &a.item)?;
    now.owner_decides = p.judge.person;
    match on_offer(a, it) {
        Ok(offer) => drop(now.offer(offer)),
        // The person's choice stands whatever can be read of the branches.
        Err(_) if person => {}
        Err(stop) => return Err(stop),
    }
    if person {
        return Ok(now);
    }
    let running = judging::at_work(&it.site, &it.shift, &a.item);
    still_waiting(a, &now, &running)?;
    let outcome = now.count();
    let chosen = verdict.standing == Standing::Chosen;
    if let (Finding::Won(n), Authority::Verdict) = (&outcome.finding, outcome.authority) {
        return Err(refuse(
            format!("judge the vote chose candidate {n}, and it binds"),
            format!("record it with ns competition count --item {}", a.item),
        ));
    }
    // Said when the shift ends with no answer, as the default the owner was shown.
    let default = verdict.by.contains("no choice from the person");
    if chosen && outcome.authority == Authority::Owner && !default {
        return Err(refuse(
            "judge the person has the final say",
            "add --recommend to put your choice to them, or --by \"the person\" to record theirs",
        ));
    }
    Ok(now)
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
    if let Some(settled) = &judging.settled {
        if now
            .get(&settled.candidate)
            .is_some_and(|at| Some(at) != judging.candidates.get(&settled.candidate))
        {
            put!(out, "judging candidate {} has new commits since it was taken; `ns competition start --item {} --judges` asks the Judges again\n", settled.candidate, a.item);
        }
    } else {
        judging.offer(now);
    }
    for (n, seat) in &judging.judges {
        put!(
            out,
            "ballot Judge {n} on {seat}: {}\n",
            judging.ballot_words(*n)
        );
    }
    let waiting = judging.waiting(&judging::at_work(&it.site, &it.shift, &a.item));
    if judging.settled.is_none() && !waiting.is_empty() {
        put!(out, "count waits for Judge {}\n", listed(&waiting));
        return out;
    }
    let outcome = judging.count();
    for line in outcome.rounds_words() {
        put!(out, "count {line}\n");
    }
    put!(out, "count {}\n", outcome.words());
    out
}
