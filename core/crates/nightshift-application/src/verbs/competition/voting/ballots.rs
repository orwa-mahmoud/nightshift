//! The Judges' ballots: who speaks for a Judge, what a ballot must hold, and taking one.

use nightshift_domain::judging::{listed, Ballot, Candidates, Judging, Reason, Vote};
use nightshift_domain::judging_words::read_examined;
use nightshift_domain::shift_records::AgentRole;
use nightshift_infra::clock::{local_now, Precision};
use nightshift_infra::judging;

use super::{asking, Round};
use crate::verbs::competition::{lock, planned, refuse, usage, Args, Item, Stop};

/// The Judge a ballot is from, and whether the Coordinator records it for that Judge. An agent
/// votes as what its own record says it is.
fn voter(a: &Args, it: &Item) -> Result<(usize, bool), Stop> {
    let named = if a.judge.is_empty() {
        None
    } else {
        Some(crate::verbs::competition::number(&a.judge, "--judge")?)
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
pub(super) fn speaks_for(a: &Args, it: &Item, judging: &Judging, judge: usize) -> Result<(), Stop> {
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
pub(in crate::verbs::competition) fn speaker(a: &Args, it: &Item) -> Result<String, Stop> {
    let said = nightshift_domain::line_ends::one_line(&a.by);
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

pub(super) fn ballot(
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
pub(in crate::verbs::competition) fn vote(a: &Args, it: &Item) -> Result<String, Stop> {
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
