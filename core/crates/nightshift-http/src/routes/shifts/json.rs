//! The JSON the app reads of a shift.

use std::path::Path;

use nightshift_application::app::contract::value;
use nightshift_application::app::shift_waits::OpenWork;
use nightshift_application::app::shifts::Shift;
use nightshift_application::app::{shift_actions, shifts};
use nightshift_application::shift::list_history::ItemFacts;
use nightshift_domain::calendar::utc_text;
use nightshift_domain::model_work::ModelWork;
use nightshift_domain::observed::Observation;
use nightshift_domain::plan_edit::{self, Part};
use nightshift_domain::plan_records::Decision;
use nightshift_domain::punch::ItemState;
use nightshift_domain::shift_history::{History, Pause};
use nightshift_domain::shift_records::{ShiftItem, ShiftState, Tokens};
use nightshift_domain::shift_review::{Check, Review};
use serde_json::{json, Value};

use crate::routes::plans::limits_json;

/// One item of a shift: where it stands, and what it asks for by its sections. `own` are the names
/// of the parts its template adds. `form` is the same parts a plan item's JSON carries; `facts`
/// are when it was created and last changed.
pub(super) fn item_json(
    i: &ShiftItem,
    own: &[String],
    form: Value,
    facts: Option<&ItemFacts>,
) -> Value {
    let mut out = json!({
        "number": i.number, "id": i.id, "title": i.title, "state": super::item_state(i.state), "receiptId": i.receipt_id,
        "closing": i.closing.map(shift_actions::closing_word),
        "ownerMarked": i.owner_marked,
        "criteria": i.criteria, "builder": i.worker.as_ref().map(super::super::plans::seat_json),
    });
    if let (Value::Object(into), Value::Object(form)) = (&mut out, form) {
        into.extend(form);
    }
    if let Some(facts) = facts {
        out["addedLater"] = json!(facts.added_later);
        out["changedLater"] = json!(facts.changed_later);
        if let Some(created) = &facts.created {
            out["created"] = json!(created);
        }
        if let Some(modified) = &facts.modified {
            out["modified"] = json!(modified);
        }
        if let Some(by) = &facts.modified_by {
            out["modifiedBy"] = json!(by);
        }
    }
    if let Some(path) = &i.path {
        out["path"] = json!(path);
    }
    let sections = plan_edit::item_sections(&i.body, own);
    if !sections.is_empty() {
        out["sections"] = sections
            .iter()
            .map(|s| {
                let name = match &s.part {
                    Part::Own(name) => Some(name),
                    _ => None,
                };
                json!({ "part": value("ITEM_SECTIONS", s.part.key()), "name": name, "text": s.text })
            })
            .collect();
    }
    out
}

fn shift_state(s: ShiftState) -> &'static str {
    match s {
        ShiftState::Armed => value("SHIFT_STATES", "armed"),
        ShiftState::Stopped => value("SHIFT_STATES", "stopped"),
        ShiftState::Ended => value("SHIFT_STATES", "ended"),
        ShiftState::NotArmed => value("SHIFT_STATES", "notArmed"),
    }
}

/// What `shift` leaves open when it is archived; null for a shift that cannot be archived where it
/// stands, and for one whose records cannot be read, which archiving then names.
fn leaves_json(project: &Path, shift: &Shift) -> Value {
    match shift_actions::leaves(project, shift) {
        Ok(leaves) => json!(leaves.map(|l| {
            let named = |all: &[shift_actions::LeftOpen]| {
                all.iter()
                    .map(|one| json!({ "id": one.id, "title": one.title }))
                    .collect::<Vec<_>>()
            };
            json!({ "items": named(&l.items), "decisions": named(&l.decisions), "findings": l.findings })
        })),
        Err(why) => {
            eprintln!(
                "ns ui: what archiving {} in {} leaves open is unknown: {why}",
                shift.live_name,
                project.display()
            );
            Value::Null
        }
    }
}

/// What the project has open, to count for each of its shifts. When it cannot be read the shifts
/// are still listed, without their counts.
pub(super) fn open_work(project: &Path) -> OpenWork {
    or_unknown(project, OpenWork::of(project))
}

/// [`open_work`], for a page that has read the project's `undecided` decisions already.
pub(super) fn open_work_among(project: &Path, undecided: Vec<Decision>) -> OpenWork {
    or_unknown(project, OpenWork::among(project, undecided))
}

fn or_unknown(project: &Path, open: Result<OpenWork, String>) -> OpenWork {
    open.unwrap_or_else(|why| {
        eprintln!(
            "ns ui: what waits in the shifts of {} is unknown: {why}",
            project.display()
        );
        OpenWork::default()
    })
}

/// A shift as a project's list tells it: its summary, with what of it waits for the person.
pub(super) fn listed(project: &Path, shift: &Shift, open: &OpenWork) -> Value {
    let mut told = summary(project, shift);
    if let Some(waits) = open.waits_of(project, shift) {
        told["waits"] = json!({ "decisions": waits.decisions, "findings": waits.findings });
    }
    told
}

fn tokens_json(tokens: Tokens) -> Value {
    json!({
        "input": tokens.input,
        "cacheWrite": tokens.cache_write,
        "cacheRead": tokens.cache_read,
        "output": tokens.output,
        "reasoning": tokens.reasoning,
    })
}

/// What one model did on a shift, as the contract shapes it.
fn work_json(work: &ModelWork) -> Value {
    json!({
        "ran": value("MODEL_RUNS", work.ran.key()),
        "host": work.host,
        "connection": work.connection,
        "model": work.model,
        "agents": work.agents,
        "seconds": work.seconds,
        "tokens": tokens_json(work.tokens),
        "unsplitTokens": work.unsplit,
        "untold": work.untold,
        "untimed": work.untimed,
    })
}

pub(super) fn summary(project: &Path, shift: &Shift) -> Value {
    let mut told = json!({
        "id": shift.id,
        "place": value("SHIFT_PLACES", if shift.archive.is_some() { "filed" } else { "live" }),
        "archive": shift.archive,
        "filedOn": shift.filed_on,
        "role": shift.role.word(),
        "number": shift.role.number(),
        "parentId": shift.parent_id,
        "itemId": shift.item_id,
        "state": shift_state(shift.standing()),
        "title": shift.title,
        "open": shift.count(ItemState::Open),
        "ticked": shift.count(ItemState::Ticked),
        "stopped": shift.count(ItemState::Stopped),
        "closed": shift.closed(),
        "openItemId": shift.open_item_id(),
        "tokens": tokens_json(shift.tokens),
        "work": shift.work.iter().map(work_json).collect::<Vec<_>>(),
        "models": shift.models.iter().map(|m| json!({ "host": m.host, "connection": m.connection, "model": m.model })).collect::<Vec<_>>(),
        "time": { "workingSeconds": shift.working_seconds, "pausedSeconds": shift.paused_seconds },
        "itemTitles": shift.items.iter().map(|i| &i.title).collect::<Vec<_>>(),
        // A pause that cannot be read leaves the shift readable: it then says no reason.
        "pause": shifts::standing_pause(shift).unwrap_or_default().as_ref().map(pause_json),
        "leaves": leaves_json(project, shift),
    });
    if let Some(day) = &shift.ordered_on {
        told["orderedOn"] = json!(day);
    }
    // Records that cannot be read leave the shift readable: it then says neither moment.
    let worked = shifts::worked(shift).unwrap_or_default();
    if let Some(at) = worked.started {
        told["startedAt"] = json!(utc_text(at));
    }
    if let Some(at) = worked.last {
        told["lastActiveAt"] = json!(utc_text(at));
    }
    match worked.paused {
        Some(paused) if paused > 0 => told["stoodStillSeconds"] = json!(paused),
        // It started and was paused, and no record says for how long.
        None if worked.started.is_some() => told["stoodStillSeconds"] = Value::Null,
        _ => {}
    }
    if let Some(why) = shift.gone {
        told["gone"] = json!(value("LEAVE_REASONS", why.key()));
    }
    if let Some(at) = shift.idle_since {
        told["idleSince"] = json!(utc_text(at));
    }
    if !shift.stopping.is_empty() {
        let staying = shift.stopping.iter().map(|one| {
            json!({
                "agentId": one.agent,
                "conversation": one.conversation,
                "command": one.running.as_ref().map(|r| &r.what),
                "since": one.running.as_ref().map(|r| utc_text(r.since)),
            })
        });
        told["stopping"] = staying.collect();
    }
    if shift.subagents > 0 {
        told["subagents"] = json!(shift.subagents);
    }
    if !shift.evidence_missing.is_empty() {
        told["evidenceMissing"] = json!(shift.evidence_missing);
    }
    told
}

pub(super) fn check_json(c: &Check) -> Value {
    json!({
        "command": c.command,
        "itemId": c.item_id,
        "result": value("CHECK_RESULTS", c.result.key()),
        "attempts": c.attempts.iter().map(|a| json!({
            "at": a.at,
            "result": value("CHECK_RESULTS", a.result.key()),
            "exit": a.exit,
            "reason": a.reason,
        })).collect::<Vec<_>>(),
    })
}

pub(super) fn review_json(r: &Review) -> Value {
    json!({
        "findings": r.findings.iter().map(|f| json!({
            "kind": value("FINDING_KINDS", f.kind.key()),
            "itemId": f.item_id,
            "receiptId": f.receipt_id,
            "decisionId": f.decision_id,
            "title": f.title,
            "note": f.note,
        })).collect::<Vec<_>>(),
        "first": r.first,
        "recordedOrder": r.recorded_order,
    })
}

fn pause_json(p: &Pause) -> Value {
    json!({
        "from": utc_text(p.from),
        "to": p.to.map(utc_text),
        "why": value("PAUSE_REASONS", p.why.key()),
        "said": p.said,
    })
}

/// Where the work a filed shift left open went.
pub(super) fn carried_json(c: &shifts::Carried) -> Value {
    json!({
        "kind": value("CARRIED_KINDS", c.kind.word()),
        "title": c.reference.title,
        "status": c.reference.status,
        "filedOn": c.reference.date,
        "itemId": c.item_id,
        "recordId": c.record_id,
        "path": c.path,
    })
}

/// A shift's history as the contract shapes it; its times are as they stand at `now`.
pub(super) fn history_json(h: &History, now: i64) -> Value {
    let time = h.seconds(now);
    json!({
        "startedAt": h.started.map(utc_text),
        "finishedAt": h.finished.map(utc_text),
        "elapsedSeconds": time.map(|(elapsed, _)| elapsed),
        "pausedSeconds": time.filter(|_| h.is_measured()).map(|(_, paused)| paused),
        "pauses": h.pauses.iter().map(pause_json).collect::<Vec<_>>(),
    })
}

/// An item's attempts as the contract shapes them.
pub(super) fn item_competition_json(a: &shifts::ItemCompetition) -> Value {
    let competitor = |l: &shifts::Competitor| {
        json!({
            "number": l.number, "seat": l.seat, "state": l.state, "agent": l.agent,
            "branch": l.branch, "commits": l.commits, "account": l.account,
        })
    };
    json!({
        "itemId": a.item_id,
        "count": a.plan.count,
        "pace": a.plan.pace.word(),
        "paceWords": a.plan.pace.words(),
        "judge": {
            "person": a.plan.judge.person,
            "coordinator": a.plan.judge.coordinator,
            "models": a.plan.judge.models,
        },
        "strategy": a.plan.judging.as_ref().ok().map(|s| s.key()),
        "judging": a.judging.as_ref().map(nightshift_domain::judging::Judging::record),
        "candidates": a.candidates.iter().map(competitor).collect::<Vec<_>>(),
        "judges": a.judges.iter().map(competitor).collect::<Vec<_>>(),
        "verdicts": a.verdicts.iter().map(|v| json!({
            "take": v.take, "with": v.with, "by": v.by, "standing": v.standing.word(),
            "at": v.at, "why": v.why,
        })).collect::<Vec<_>>(),
    })
}

/// An item's review record as the contract shapes it.
pub(super) fn item_review_json(r: &shifts::ItemReview) -> Value {
    use nightshift_domain::review::Verdict;
    json!({
        "itemId": r.item_id,
        "receiptId": r.receipt_id,
        "standing": r.review.standing().word(),
        "open": r.review.open(),
        "comments": r.review.comments.iter().map(|c| json!({
            "id": c.id, "kind": c.kind.word(), "by": c.by.person, "computer": c.by.computer, "at": c.at,
            "on": c.on, "text": c.text,
            "open": c.open(),
            "replies": c.replies.iter().map(|reply| json!({
                "at": reply.at, "commit": reply.commit, "text": reply.text,
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "verdicts": r.review.verdicts.iter().map(|v| match v {
            Verdict::Accepted { by, at } => json!({
                "verdict": "accepted", "by": by.person, "computer": by.computer, "at": at,
            }),
            Verdict::SentBack { by, at, reason, to, revision } => json!({
                "verdict": "sent-back", "by": by.person, "computer": by.computer, "at": at,
                "reason": reason, "to": to, "revision": revision,
            }),
        }).collect::<Vec<_>>(),
    })
}

/// How an item's several Reviewers came to their answer, round by round.
pub(super) fn review_rounds_json(r: &shifts::ReviewRounds) -> Value {
    json!({
        "itemId": r.item_id,
        "reviewers": r.who.numbers.len(),
        "agreement": r.who.agreement.as_ref().ok().map(|way| way.key()),
        "limits": r.who.limits.as_ref().ok().filter(|l| l.soft.or(l.hard).is_some()).copied().map(limits_json),
        "rounds": r.rounds.iter().map(|round| json!({
            "number": round.number,
            "approved": round.approved,
            "returned": round.returned,
            "missing": round.missing,
            "passed": round.votes.map(|votes| votes.passed),
        })).collect::<Vec<_>>(),
    })
}

pub(super) fn agent_review_json(r: &shifts::AgentReview) -> Value {
    use nightshift_domain::review_page::{Settled, Verdict};
    json!({
        "itemId": r.item_id,
        "number": r.number,
        "path": r.path,
        "reviewer": r.page.reviewer,
        "round": r.page.turn_of(r.number).round,
        "turn": r.page.turn_of(r.number).reviewer,
        "verdict": r.page.verdict.map(|v| value("AGENT_VERDICTS", match v {
            Verdict::Approved => "approved",
            Verdict::ChangesRequested => "changesRequested",
        })),
        "at": r.page.decided,
        "findings": r.page.findings.iter().map(|f| {
            let (what, settled) = f.outcome();
            json!({
                "number": f.number,
                "serious": f.serious,
                "text": what,
                "settled": f.settled,
                "fixedIn": match &settled { Some(Settled::Fixed(review)) => Some(review), _ => None },
                "setAside": match &settled { Some(Settled::SetAside(why)) => Some(why), _ => None },
            })
        }).collect::<Vec<_>>(),
        "unread": r.page.unread,
    })
}

pub(super) fn observation_json(o: &Observation) -> Value {
    json!({
        "at": o.at,
        "outcome": o.outcome.word(),
        "exit": o.exit,
        "result": o.result,
        "call": o.call,
        "failedTests": o.failed_tests,
        "bytes": o.bytes,
    })
}
