//! The Judges of a competition: asking them, taking each one's ballot, counting the ballots once
//! every Judge has voted or ended, and who may then decide. A vote or a count changes records only:
//! the Coordinator merges the winner, once the item's checks pass on it.

use std::fmt::Write as _;

use nightshift_domain::competition::{Plan, Record, Standing, Verdict};
use nightshift_domain::fits;
use nightshift_domain::judging::{
    listed, numbered, Authority, Ballot, Candidates, Finding, Judging, Reason, Recommended,
    Settled, Strategy, Vote, Without,
};
use nightshift_domain::judging_words::{examined, read_examined};
use nightshift_domain::shift_records::{agent_name, AgentRole};
use nightshift_infra::clock::{local_now, Precision};
use nightshift_infra::competition::{AgentNow, AgentState};
use nightshift_infra::judging::{self, Asking, Steps};

use super::super::start_agent::quoted;
use super::{
    launch, load, lock, no_candidate, planned, read_seat, refuse, save, seat_args, usage, Args,
    Item, Stop,
};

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

/// The Judge a ballot is from, and whether the Coordinator records it for that Judge. An agent
/// votes as what its own record says it is.
fn voter(a: &Args, it: &Item) -> Result<(usize, bool), Stop> {
    let named = if a.judge.is_empty() {
        None
    } else {
        Some(super::number(&a.judge, "--judge")?)
    };
    let Some(caller) = &it.caller else {
        return named
            .map(|n| (n, true))
            .ok_or_else(|| usage("vote needs --judge with the number of the Judge"));
    };
    let AgentRole::Judge(own) = caller.role else {
        return Err(refuse(
            "ballot only a Judge votes",
            "leave the vote to the Judges",
        ));
    };
    if !caller.works_on(it, &a.item) {
        return Err(refuse(
            format!(
                "ballot you are Judge {own} of item {} in shift {}, not of item {} in shift {}",
                caller.item, caller.shift, a.item, it.shift
            ),
            format!(
                "vote on your own item, as ns competition show --item {} lists it",
                caller.item
            ),
        ));
    }
    let own = own as usize;
    if named.is_some_and(|n| n != own) {
        return Err(refuse(
            format!("ballot you are Judge {own}, not Judge {}", a.judge),
            format!("vote with --judge {own}"),
        ));
    }
    Ok((own, false))
}

/// Refuses the Coordinator's word for Judge `judge` while that Judge can still give its own, or
/// when it has.
fn speaks_for(a: &Args, it: &Item, judging: &Judging, judge: usize) -> Result<(), Stop> {
    let agents = nightshift_infra::competition::agents(&it.site, &it.shift, &a.item, true);
    let running = judging::at_work(&it.site, &it.shift, &a.item);
    let agent = agents.iter().find(|j| j.number as usize == judge);
    if running.contains(&judge)
        || agent.is_some_and(|j| nightshift_infra::agents::busy(&it.site, &j.agent))
    {
        return Err(refuse(
            format!("ballot Judge {judge} is at work and gives its own"),
            "carry on with other items; record one for a Judge only once it has ended without a vote",
        ));
    }
    if agent.is_none() {
        return Err(refuse(
            format!("ballot Judge {judge} never started, so it has no word to record"),
            asking(a, it).still_to_come(judging, &running),
        ));
    }
    if judging.standing(judge).is_some_and(|b| !b.by_coordinator) {
        return Err(refuse(
            format!("ballot Judge {judge} has voted itself"),
            "its ballot stands; nothing is left to record for it",
        ));
    }
    Ok(())
}

/// Who gives the verdict `ns competition judge` records. An agent speaks under its own name only.
pub(super) fn speaker(a: &Args, it: &Item) -> Result<String, Stop> {
    let said = a.by.split_whitespace().collect::<Vec<_>>().join(" ");
    let Some(caller) = &it.caller else {
        return Ok(if said.is_empty() {
            "the coordinator".to_owned()
        } else {
            said
        });
    };
    match caller.role {
        AgentRole::Judge(own) if caller.works_on(it, &a.item) && a.recommend => {
            Ok(format!("judge {own}"))
        }
        AgentRole::Judge(_) if caller.works_on(it, &a.item) => Err(refuse(
            "judge a Judge recommends and does not decide",
            "add --recommend",
        )),
        _ => Err(refuse(
            format!("judge you are no Judge of item {}", a.item),
            "leave the verdict to its Judges, the Coordinator and the person",
        )),
    }
}

fn ballot(
    a: &Args,
    it: &Item,
    (judge, by_coordinator): (usize, bool),
    offer: &Candidates,
) -> Result<Ballot, Stop> {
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
            format!("read the candidates at the commits {} lists, then vote with the --examined it gives", it.command("show", &a.item)),
        )
    })?;
    Ok(Ballot {
        judge,
        examined: read_examined(said, offer).map_err(|why| usage(format!("--examined: {why}")))?,
        vote,
        at: local_now(Precision::Minute),
        why: a.why.trim().to_owned(),
        by_coordinator,
    })
}

/// What a Judge is told to do about a ballot that does not count for `reason`.
fn ballot_repair(a: &Args, it: &Item, round: &Round, judge: usize, reason: &Reason) -> String {
    // The Judge names its own shift again, so it is told by it again.
    let reach = if a.shift.is_empty() {
        String::new()
    } else {
        judging::reach(&it.project, &a.shift)
    };
    let offer = &round.judging.candidates;
    let command = judging::vote_command(&a.item, judge, round.strategy, offer, &reach);
    match reason {
        Reason::UnknownJudge => format!(
            "item {} has Judge {}",
            a.item,
            listed(&round.judging.judges.keys().copied().collect::<Vec<_>>())
        ),
        _ => format!("vote again with {command}"),
    }
}

/// Records one Judge's ballot, in place of its earlier one, and counts with the last.
pub(super) fn vote(a: &Args, it: &Item) -> Result<String, Stop> {
    let p = planned(a, it)?;
    let (judge, for_it) = voter(a, it)?;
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
    if for_it && round.judging.judges.contains_key(&judge) {
        speaks_for(a, it, &round.judging, judge)?;
    }
    let ballot = ballot(a, it, (judge, for_it), &round.judging.candidates)?;
    if let Err(reason) = round.judging.check(&ballot) {
        let repair = ballot_repair(a, it, &round, judge, &reason);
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
        round.take_ballot(ballot, for_it);
        out.push_str(if replaces {
            " recorded in place of its earlier one"
        } else {
            " recorded"
        });
    }
    if for_it {
        out.push_str(" by the Coordinator, for a Judge that has ended");
    }
    out.push('\n');
    out.push_str(&round.count_or_wait());
    round.close(held)?;
    Ok(out)
}

/// Counts the ballots once every Judge has voted or ended. Counting again changes nothing.
pub(super) fn count(a: &Args, it: &Item) -> Result<String, Stop> {
    let p = planned(a, it)?;
    let held = lock(it)?;
    let mut round = Round::open(a, it, &p)?;
    if !a.without.is_empty() {
        go_on_without(a, it, &mut round)?;
        let out = format!(
            "ok the Coordinator goes on without Judge {}\n{}",
            listed(&a.without),
            round.count_or_wait()
        );
        round.close(held)?;
        return Ok(out);
    }
    if round.judging.settled.is_none() {
        still_waiting(a, it, &round.judging, &round.running())?;
        let out = round.settle();
        round.close(held)?;
        return Ok(out);
    }
    let outcome = round.judging.count();
    let mut out = String::new();
    for line in round.judging.count_words(&outcome) {
        put!(out, "count {line}\n");
    }
    put!(out, "next {}\n", round.next(outcome.authority));
    Ok(out)
}

/// Records the Coordinator's decision to go on without the candidates `--without` names, whose
/// Builders never started, so the others are judged without them.
pub(super) fn go_on_unbuilt(
    a: &Args,
    it: &Item,
    p: &Plan,
    builders: &[AgentNow],
) -> Result<(), Stop> {
    if it.caller.is_some() {
        return Err(refuse(
            "candidate only the Coordinator goes on without one",
            "leave that to the Coordinator",
        ));
    }
    let why = a.why.trim();
    if why.is_empty() {
        return Err(usage("--without needs --why with the reason"));
    }
    let held = lock(it)?;
    let mut round = Round::open(a, it, p)?;
    for n in &a.without {
        if *n > p.count {
            return Err(refuse(
                no_candidate(*n, 1..=p.count),
                format!(
                    "run {} for the candidates there are",
                    it.command("show", &a.item)
                ),
            ));
        }
        let Some(builder) = builders.iter().find(|b| b.number as usize == *n) else {
            continue;
        };
        if builder.state == AgentState::Running {
            return Err(refuse(
                format!("candidate {n} is being built: Builder {n} is at work"),
                format!(
                    "wait for it, or end it first with ns stop-shift --project \"{}\" --shift {}",
                    it.project.display(),
                    builder.agent
                ),
            ));
        }
        if round.judging.candidates.contains_key(n) {
            return Err(refuse(
                format!("candidate {n} holds commits, so the Judges compare it"),
                "leave it out of --without",
            ));
        }
    }
    let decided = Without {
        at: local_now(Precision::Minute),
        why: why.to_owned(),
    };
    for n in &a.without {
        round.judging.unbuilt.insert(*n, decided.clone());
    }
    round.steps.without_candidates(&a.without);
    round.close(held)?;
    println!(
        "ok the Coordinator goes on without candidate {}",
        listed(&a.without)
    );
    Ok(())
}

/// Records the Coordinator's decision to go on without the votes of the Judges `--without` names.
fn go_on_without(a: &Args, it: &Item, round: &mut Round) -> Result<(), Stop> {
    if it.caller.is_some() {
        return Err(refuse(
            "count only the Coordinator goes on without a Judge",
            "leave the count to the Coordinator",
        ));
    }
    let why = a.why.trim();
    if why.is_empty() {
        return Err(usage("--without needs --why with the reason"));
    }
    if let Some(settled) = &round.judging.settled {
        return Err(refuse(
            format!(
                "count the competition is decided: candidate {} was taken",
                settled.candidate
            ),
            format!("run {}", it.command("count", &a.item)),
        ));
    }
    let running = round.running();
    for n in &a.without {
        if !round.judging.judges.contains_key(n) {
            return Err(refuse(
                format!(
                    "count {}",
                    fits::JUDGE.refusal(&n.to_string(), round.judging.judges.keys())
                ),
                format!(
                    "run {} for the Judges there are",
                    it.command("show", &a.item)
                ),
            ));
        }
        if round.judging.standing(*n).is_some() {
            return Err(refuse(
                format!("count Judge {n} has voted, and its ballot counts"),
                "leave it out of --without",
            ));
        }
        if running.contains(n) {
            let agent = agent_name(
                &it.shift,
                AgentRole::Judge(u32::try_from(*n).unwrap_or_default()),
                &a.item,
            );
            return Err(refuse(
                format!("count Judge {n} is at work"),
                format!("wait for its vote, or end it first with ns stop-shift --shift {agent}"),
            ));
        }
    }
    let decided = Without {
        at: local_now(Precision::Minute),
        why: why.to_owned(),
    };
    for n in &a.without {
        round.judging.without.insert(*n, decided.clone());
    }
    round.steps.without_judges(&a.without);
    Ok(())
}

/// Refuses while a Judge is still to vote, with what brings its vote.
fn still_waiting(
    a: &Args,
    it: &Item,
    judging: &Judging,
    running: &std::collections::BTreeSet<usize>,
) -> Result<(), Stop> {
    let waiting = judging.waiting(running);
    if waiting.is_empty() {
        return Ok(());
    }
    Err(refuse(
        format!(
            "count no {} on the current candidates from Judge {}",
            judging.strategy.gives(),
            listed(&waiting)
        ),
        asking(a, it).still_to_come(judging, running),
    ))
}

/// Whether `verdict` may be given now, and by what authority: `None` when it is one Judge's word.
/// The vote's winner binds the Coordinator, and the person's word is always theirs.
pub(super) fn decide(
    a: &Args,
    it: &Item,
    record: &mut Record,
    verdict: &mut Verdict,
) -> Result<Option<Authority>, Stop> {
    let chosen = verdict.standing == Standing::Chosen;
    let a_judge = verdict.by.to_lowercase().starts_with("judge ");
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
                format!(
                    "vote with ns competition vote; {} gives the revisions to name",
                    it.command("show", &a.item)
                ),
            ));
        }
        record.judging = Some(judged_by_vote(a, it, p, record, verdict, person)?);
    }
    let by = verdict.by.to_lowercase();
    let one = by.strip_prefix("judge ").and_then(|n| n.parse().ok());
    if let (false, None, Some(judge)) = (chosen, &it.caller, one) {
        let held = record.judging.clone().unwrap_or_default();
        speaks_for(a, it, &held, judge)?;
        verdict.by.push_str(FOR_A_JUDGE);
    }
    if chosen && verdict.by.contains(NO_CHOICE) && plan.as_ref().is_some_and(|p| p.judge.person) {
        only_the_default(a, it, record, verdict, voted.is_some())?;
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
    if let Some(judging) = record.judging.as_mut().filter(|_| !chosen && !a_judge) {
        judging.recommended = Some(Recommended {
            candidate: verdict.take,
            with: verdict.with.clone(),
        });
    }
    if let Some(judging) = record.judging.as_mut().filter(|_| chosen) {
        judging.settled = Some(Settled {
            by,
            candidate: verdict.take,
            with: verdict.with.clone(),
        });
    }
    Ok((!a_judge).then_some(by))
}

/// Refuses to take as the default anything but what was recommended to the person, or anything at
/// all once they have answered.
fn only_the_default(
    a: &Args,
    it: &Item,
    record: &Record,
    verdict: &Verdict,
    by_vote: bool,
) -> Result<(), Stop> {
    let choose = it.judge_command(&a.item, "<n>");
    if let Some((_, said)) = judging::answered(&it.site, &a.item) {
        return Err(refuse(
            format!("judge the person answered ({said}), so there is no default"),
            format!("record it with {choose} --by \"the person\" --why \"<their words>\""),
        ));
    }
    let held = if by_vote {
        record.judging.as_ref().and_then(|j| {
            let won = || match j.count().finding {
                Finding::Won(candidate) => Some(Recommended {
                    candidate,
                    with: Vec::new(),
                }),
                _ => None,
            };
            j.recommended.clone().or_else(won)
        })
    } else {
        let given = |v: &&Verdict| {
            v.standing == Standing::Recommended && !v.by.to_lowercase().starts_with("judge ")
        };
        record
            .verdicts
            .iter()
            .rev()
            .find(given)
            .map(|v| Recommended {
                candidate: v.take,
                with: v.with.clone(),
            })
    };
    let Some(held) = held else {
        return Err(refuse(
            "judge nothing is recommended, so there is no default to take",
            format!(
                "record your recommendation first with {choose} --recommend --why \"<reason>\""
            ),
        ));
    };
    let parts = |with: &[usize]| {
        with.iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>()
    };
    if (held.candidate, parts(&held.with)) == (verdict.take, parts(&verdict.with)) {
        return Ok(());
    }
    Err(refuse(
        format!(
            "judge the default is candidate {}, the recommended one",
            held.candidate
        ),
        format!("take it with {}", default_command(it, &a.item, &held)),
    ))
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
            Round::open(a, it, p)?.next(Authority::Verdict),
        ));
    }
    let mut now = held;
    now.judges = numbered(&p.judge.models);
    now.strategy = strategy_of(it, p, &a.item)?;
    now.owner_decides = p.judge.person;
    if person {
        // Their choice is of the candidates as they were last judged, whatever moved on since.
        if now.candidates.is_empty() {
            match judging::offer(&it.site, &it.shift, &a.item) {
                Ok(offer) => drop(now.offer(offer)),
                // Their choice stands whatever can be read of the branches.
                Err(e) => eprintln!(
                    "nightshift: the candidates of item {} were not read: {e}",
                    a.item
                ),
            }
        }
        return Ok(now);
    }
    now.offer(on_offer(a, it)?);
    let running = judging::at_work(&it.site, &it.shift, &a.item);
    still_waiting(a, it, &now, &running)?;
    let outcome = now.count();
    let chosen = verdict.standing == Standing::Chosen;
    if let (Finding::Won(n), Authority::Verdict) = (&outcome.finding, outcome.authority) {
        return Err(refuse(
            format!("judge the vote chose candidate {n}, and it binds"),
            format!("record it with {}", it.command("count", &a.item)),
        ));
    }
    // Said when the shift ends with no answer, as the default the owner was shown.
    let default = verdict.by.contains(NO_CHOICE);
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
