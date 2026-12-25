//! How a competition is settled: by the count, by the person, or without the Judges that never answered.

use std::fmt::Write as _;

use nightshift_domain::competition::{Plan, Record, Standing, Verdict};
use nightshift_domain::fits;
use nightshift_domain::judging::{
    listed, numbered, Authority, Finding, Judging, Recommended, Settled, Without,
};
use nightshift_domain::shift_records::{agent_name, AgentRole};
use nightshift_infra::clock::{local_now, Precision};
use nightshift_infra::competition::{AgentNow, AgentState};
use nightshift_infra::judging;

use super::ballots::speaks_for;
use super::{asking, default_command, on_offer, strategy_of, Round, FOR_A_JUDGE, NO_CHOICE};
use crate::verbs::competition::{lock, no_candidate, planned, refuse, usage, Args, Item, Stop};

/// Counts the ballots once every Judge has voted or ended. Counting again changes nothing.
pub(in crate::verbs::competition) fn count(a: &Args, it: &Item) -> Result<String, Stop> {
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
pub(in crate::verbs::competition) fn go_on_unbuilt(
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
pub(in crate::verbs::competition) fn decide(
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
