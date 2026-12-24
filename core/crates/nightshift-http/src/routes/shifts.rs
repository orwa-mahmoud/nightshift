//! A project's shifts: the list, one shift, its receipts, images and diff, and the start, stop and
//! message actions.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use nightshift_application::app::commands;
use nightshift_application::app::contract::{
    number as contract_number, path_match, status, text, value,
};
use nightshift_application::app::projects;
use nightshift_application::app::shift_actions::{self, ChangeError, Changed};
use nightshift_application::app::shift_waits::OpenWork;
use nightshift_application::app::shifts::{self, RecordError, Shift};
use nightshift_application::app::verbs::{self, VerbError};
use nightshift_domain::calendar::utc_text;
use nightshift_domain::observed::Observation;
use nightshift_domain::owner_request::{EXTEND, SET_RULE};
use nightshift_domain::punch::ItemState;
use nightshift_domain::shift_history::{History, Pause};
use nightshift_domain::shift_records::{Sender, ShiftState};
use nightshift_domain::shift_review::{Check, Review};
use nightshift_infra::owner_request::InApp;

use super::{internal, item_state, no_copy, Call};
use crate::Answer;

/// A receipt image opened on its own runs no script and loads nothing.
const IMAGE_POLICY: &str = "default-src 'none'; style-src 'unsafe-inline'; img-src data:";

/// A record's file is sent as the text it is.
const RECORD_FILE_TYPE: &str = "text/plain; charset=utf-8";

pub(super) fn record_error(what: &str, e: RecordError) -> Answer {
    match e {
        RecordError::NotFound => Answer::not_found(),
        RecordError::Unreadable(why) => internal(what, &why),
    }
}

fn verb_error(e: &VerbError) -> Answer {
    match e {
        VerbError::NoCopy(why) => no_copy(why),
        VerbError::Refused { stderr, .. } => refused(verbs::reason(stderr).as_deref()),
    }
}

/// A shift action that was not done, with the reason when there is one a person can read.
fn refused(why: Option<&str>) -> Answer {
    Answer::error(
        status("conflict"),
        value("SHIFT_ERROR_CODES", "actionFailed"),
        why,
    )
}

fn invalid_action() -> Answer {
    Answer::error(
        status("badRequest"),
        value("SHIFT_ERROR_CODES", "invalidAction"),
        None,
    )
}

/// The answer to a request with a field that cannot take its value, saying what the field takes.
fn unfit(wrong: &shift_actions::Invalid) -> Answer {
    Answer::error(
        status("badRequest"),
        value("SHIFT_ERROR_CODES", "invalidAction"),
        Some(&wrong.says()),
    )
}

/// The folder of the project `id` when it is listed and set up.
pub(super) fn ready_project(id: &str) -> Result<PathBuf, Answer> {
    match projects::by_id(id) {
        Ok(Some(p)) if p.state == projects::State::Ready => Ok(PathBuf::from(p.path)),
        Ok(_) => Err(Answer::not_found()),
        Err(e) => Err(internal("reading the project list", &e)),
    }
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
fn open_work(project: &Path) -> OpenWork {
    OpenWork::of(project).unwrap_or_else(|why| {
        eprintln!(
            "ns ui: what waits in the shifts of {} is unknown: {why}",
            project.display()
        );
        OpenWork::default()
    })
}

/// A shift as a project's list tells it: its summary, with what of it waits for the person.
fn listed(project: &Path, shift: &Shift, open: &OpenWork) -> Value {
    let mut told = summary(project, shift);
    if let Some(waits) = open.waits_of(project, shift) {
        told["waits"] = json!({ "decisions": waits.decisions, "findings": waits.findings });
    }
    told
}

fn summary(project: &Path, shift: &Shift) -> Value {
    let mut told = json!({
        "id": shift.id,
        "place": value("SHIFT_PLACES", if shift.archive.is_some() { "filed" } else { "live" }),
        "archive": shift.archive,
        "filedOn": shift.filed_on,
        "role": shift.role.word(),
        "number": shift.role.number(),
        "parentId": shift.parent_id,
        "itemId": shift.item_id,
        "state": shift_state(shift.state),
        "title": shift.title,
        "open": shift.count(ItemState::Open),
        "ticked": shift.count(ItemState::Ticked),
        "stopped": shift.count(ItemState::Stopped),
        "closed": shift.closed(),
        "openItemId": shift.open_item_id(),
        "tokens": {
            "input": shift.tokens.input,
            "cacheWrite": shift.tokens.cache_write,
            "cacheRead": shift.tokens.cache_read,
            "output": shift.tokens.output,
            "reasoning": shift.tokens.reasoning,
        },
        "models": shift.models.iter().map(|(host, model)| json!({ "host": host, "model": model })).collect::<Vec<_>>(),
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
    if let Some(there) = &shift.elsewhere {
        told["elsewhere"] = json!({ "by": there.by });
    }
    if let Some(why) = shift.gone {
        told["gone"] = json!(value("LEAVE_REASONS", why.key()));
    }
    if let Some(at) = shift.idle_since {
        told["idleSince"] = json!(utc_text(at));
    }
    if shift.subagents > 0 {
        told["subagents"] = json!(shift.subagents);
    }
    if !shift.evidence_missing.is_empty() {
        told["evidenceMissing"] = json!(shift.evidence_missing);
    }
    told
}

fn check_json(c: &Check) -> Value {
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

fn review_json(r: &Review) -> Value {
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
fn carried_json(c: &shifts::Carried) -> Value {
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
fn history_json(h: &History, now: i64) -> Value {
    let time = h.seconds(now);
    json!({
        "startedAt": h.started.map(utc_text),
        "finishedAt": h.finished.map(utc_text),
        "elapsedSeconds": time.map(|(elapsed, _)| elapsed),
        "pausedSeconds": time.map(|(_, paused)| paused),
        "pauses": h.pauses.iter().map(pause_json).collect::<Vec<_>>(),
    })
}

/// An item's attempts as the contract shapes them.
fn item_competition_json(a: &shifts::ItemCompetition) -> Value {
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

/// A person's choice among the attempts at one item of a shift.
fn choose_candidate(project_id: &str, shift_id: &str, item: &str, body: &[u8]) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    let parsed = match body_json(body) {
        Ok(v) => v.unwrap_or(Value::Null),
        Err(a) => return a,
    };
    let choice = match shift_actions::parse_choice(&parsed) {
        Ok(choice) => choice,
        Err(wrong) => return unfit(&wrong),
    };
    let (shift, _) = match shifts::one(&project, shift_id) {
        Ok(found) => found,
        Err(e) => return record_error("finding a shift to judge", e),
    };
    // A filed shift's records stay as they are; a live shift of its name is another shift.
    if shift.archive.is_some() {
        return Answer::not_found();
    }
    if !shift
        .items
        .iter()
        .any(|i| i.id == item && i.competition.is_some())
    {
        return Answer::not_found();
    }
    match shift_actions::choose_candidate(&project, &shift.live_name, item, &choice) {
        Ok(()) => match shifts::competitions(&project, &shift) {
            Ok(all) => Answer::json(
                status("ok"),
                &json!({ "competition": all.iter().find(|a| a.item_id == item).map(item_competition_json) }),
            ),
            Err(e) => record_error("reading the candidates", e),
        },
        Err(e) => verb_error(&e),
    }
}

fn detail(
    project: &Path,
    shift: &Shift,
    agents: &[Shift],
    checks: &[Check],
    review: &Review,
    attempts: &[shifts::ItemCompetition],
) -> Value {
    let mut out = summary(project, shift);
    let sender = |s: Sender| {
        value(
            "MESSAGE_SENDERS",
            if s == Sender::Owner { "owner" } else { "agent" },
        )
    };
    let more = json!({
        "items": shift.items.iter().map(|i| json!({
            "number": i.number, "id": i.id, "title": i.title, "state": item_state(i.state), "receiptId": i.receipt_id,
            "closing": i.closing.map(shift_actions::closing_word),
            "criteria": i.criteria, "builder": i.worker.as_ref().map(super::plans::seat_json),
        })).collect::<Vec<_>>(),
        "receipts": shift.receipts.iter().map(|r| json!({ "id": r.id, "itemId": r.item_id, "path": r.path, "kind": r.kind.word() })).collect::<Vec<_>>(),
        // A record that cannot be read leaves the shift readable: its items then show no review.
        "reviews": shifts::reviews(shift).unwrap_or_default().iter().map(item_review_json).collect::<Vec<_>>(),
        "competitions": attempts.iter().map(item_competition_json).collect::<Vec<_>>(),
        "evidence": shift.evidence.iter().map(|e| json!({
            "id": e.id, "path": e.path, "kind": value("EVIDENCE_KINDS", if e.finding { "finding" } else { "file" }),
        })).collect::<Vec<_>>(),
        "snags": shift.snags.as_ref().map(|s| json!({
            "path": s.path,
            "entries": s.entries.iter().map(|t| json!({ "text": t })).collect::<Vec<_>>(),
            "filed": s.filed.as_ref().map(|(label, path)| json!({ "label": label, "path": path })),
        })),
        "messages": shift.messages.as_ref().map(|t| json!({
            "path": t.path,
            "messages": t.messages.iter().map(|(who, time, text)| json!({ "from": sender(*who), "time": time, "text": text })).collect::<Vec<_>>(),
        })),
        "shiftLog": shift.shift_log.as_ref().map(|l| json!({ "path": l.path, "lines": l.lines })),
        "agents": agents.iter().map(|agent| summary(project, agent)).collect::<Vec<_>>(),
        "checks": checks.iter().map(check_json).collect::<Vec<_>>(),
        "review": review_json(review),
    });
    if let (Value::Object(o), Value::Object(m)) = (&mut out, more) {
        o.extend(m);
    }
    if let Some(at) = shift_actions::deadline(project, shift) {
        out["deadline"] = json!(utc_text(at));
    }
    out
}

fn list(project_id: &str) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    match shifts::all(&project) {
        Ok(all) => {
            let open = open_work(&project);
            let told: Vec<Value> = all
                .iter()
                .filter(|shift| !shift.is_empty_and_unstarted())
                .map(|shift| listed(&project, shift, &open))
                .collect();
            Answer::json(
                status("ok"),
                &json!({ "projectId": project_id, "shifts": told }),
            )
        }
        Err(e) => record_error("reading the shifts", e),
    }
}

/// Adds how the shift runs now: whether it is watched and by whom, whether it was brought back, and
/// whether its runtime state is damaged.
fn tell_running(body: &mut Value, project: &Path, shift: &Shift) {
    if let Some(watch) = shift_actions::watch_state(project, shift) {
        body["watch"] = json!(watch);
    }
    if shift_actions::damaged(project, shift) {
        body["damaged"] = json!(true);
    }
    if let Some(at) = shift_actions::brought_back(project, shift) {
        body["broughtBack"] = json!(utc_text(at));
    }
    if let Some((host, minutes)) = shift_actions::watchman_of(project, shift) {
        body["watchman"] = json!({ "host": host, "everyMinutes": minutes });
    }
}

fn one(project_id: &str, shift_id: &str) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    let read = shifts::one(&project, shift_id).and_then(|(shift, agents)| {
        let (checks, review) = shifts::insight(&project, &shift, &agents)?;
        // Attempts that cannot be read leave the shift readable: its items then show no candidates.
        let attempts = shifts::competitions(&project, &shift).unwrap_or_default();
        let mut body = detail(&project, &shift, &agents, &checks, &review, &attempts);
        body["carried"] = shifts::carried(&project, &shift)?
            .iter()
            .map(carried_json)
            .collect();
        body["checking"] = shifts::checking(&project, &shift)?.unwrap_or(Value::Null);
        if let Some(history) = shifts::history(&shift)? {
            body["history"] = history_json(&history, nightshift_infra::clock::epoch_now());
        }
        body["waitingChanges"] = if shift.archive.is_none() {
            shift_actions::waiting_changes(&project, &shift.live_name)
                .iter()
                .map(waiting_json)
                .collect()
        } else {
            json!([])
        };
        if let Some(branch) = shifts::branch(&shift)? {
            body["branch"] = json!({
                "name": branch.name,
                "namedBy": value("BRANCH_NAMED_BY", branch.named_by.key()),
                "instruction": branch.instruction,
            });
        }
        tell_running(&mut body, &project, &shift);
        Ok(body)
    });
    match read {
        Ok(body) => Answer::json(status("ok"), &body),
        Err(e) => record_error("reading a shift", e),
    }
}

fn receipt(project_id: &str, shift_id: &str, receipt_id: &str) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    match shifts::receipt(&project, shift_id, receipt_id) {
        Ok((link, markdown)) => Answer::json(
            status("ok"),
            &json!({ "id": link.id, "itemId": link.item_id, "path": link.path, "kind": link.kind.word(), "markdown": markdown }),
        ),
        Err(e) => record_error("reading a receipt", e),
    }
}

/// An item's review record as the contract shapes it.
fn item_review_json(r: &shifts::ItemReview) -> Value {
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

/// One review action on the receipt's item: a comment, an acceptance, or sending it back.
fn review(project_id: &str, shift_id: &str, receipt_id: &str, body: &[u8]) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    let parsed = match body_json(body) {
        Ok(v) => v.unwrap_or(Value::Null),
        Err(a) => return a,
    };
    let action = match shift_actions::parse_review(&parsed) {
        Ok(action) => action,
        Err(wrong) => return unfit(&wrong),
    };
    let (shift, _) = match shifts::one(&project, shift_id) {
        Ok(found) => found,
        Err(e) => return record_error("finding a shift to review", e),
    };
    // A filed shift's records stay as they are; a live shift of its name is another shift.
    if shift.archive.is_some() {
        return Answer::not_found();
    }
    let Some(item) = shift
        .receipts
        .iter()
        .find(|r| r.id == receipt_id)
        .and_then(|r| r.item_id.clone())
    else {
        return Answer::not_found();
    };
    match shift_actions::review(&project, &shift.live_name, &item, &action) {
        Ok(()) => match shifts::reviews(&shift) {
            Ok(all) => Answer::json(
                status("ok"),
                &json!({ "review": all.iter().find(|r| r.item_id == item).map(item_review_json) }),
            ),
            Err(e) => record_error("reading a review", e),
        },
        Err(e) => verb_error(&e),
    }
}

fn observation_json(o: &Observation) -> Value {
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

/// The commands observed for a receipt's item, grouped, with the receipt's claims they contradict.
fn receipt_commands(project_id: &str, shift_id: &str, receipt_id: &str) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    match commands::of_receipt(&project, shift_id, receipt_id) {
        Ok((groups, found)) => Answer::json(
            status("ok"),
            &json!({
                "groups": groups.iter().map(|g| json!({
                    "shown": g.shown,
                    "scope": g.scope,
                    "attempts": g.attempts.iter().map(observation_json).collect::<Vec<_>>(),
                })).collect::<Vec<_>>(),
                "discrepancies": found.iter().map(|d| json!({
                    "shown": d.shown,
                    "claim": d.claim,
                    "observed": d.observed.word(),
                })).collect::<Vec<_>>(),
            }),
        ),
        Err(e) => record_error("reading the commands that ran", e),
    }
}

/// A portion of one command's output, or word that it cannot be had.
fn command_output(project_id: &str, shift_id: &str, call_id: &str, url: &str) -> Answer {
    use nightshift_domain::url_text::query_value;
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    let number = |name: &str, default: usize| match query_value(url, name) {
        None => Some(default),
        Some(given) => given.parse::<usize>().ok(),
    };
    let portion = usize::try_from(contract_number("COMMAND_OUTPUT_PORTION")).unwrap_or(usize::MAX);
    let (Some(offset), Some(limit)) = (number("offset", 0), number("limit", portion)) else {
        return invalid_action();
    };
    match commands::output(&project, shift_id, call_id, offset, limit) {
        Ok(Some(o)) => Answer::json(
            status("ok"),
            &json!({ "available": true, "text": o.text, "offset": o.offset, "total": o.total, "cutByHost": o.cut_by_host }),
        ),
        Ok(None) => Answer::json(
            status("ok"),
            &json!({ "available": false, "text": "", "offset": 0, "total": 0, "cutByHost": false }),
        ),
        Err(e) => record_error("reading a command's output", e),
    }
}

fn image(project_id: &str, shift_id: &str, path: &str) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    match shifts::image(&project, shift_id, path) {
        Ok((bytes, kind)) => Answer::bytes(status("ok"), kind, bytes)
            .with_header("content-security-policy", IMAGE_POLICY)
            .with_header("x-content-type-options", "nosniff")
            .with_header("cache-control", "no-cache"),
        Err(e) => record_error("reading a receipt image", e),
    }
}

/// A record opened as a file: its text, shown as text, running nothing and loading nothing.
fn record_file(project_id: &str, path: &str) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    match nightshift_application::app::records::record_text(&project, path) {
        Ok(text) => Answer::bytes(status("ok"), RECORD_FILE_TYPE, text.into_bytes())
            .with_header("content-security-policy", IMAGE_POLICY)
            .with_header("x-content-type-options", "nosniff")
            .with_header("cache-control", "no-cache"),
        Err(e) => record_error("reading a record's file", e),
    }
}

fn diff(project_id: &str, shift_id: &str) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    match shifts::diff(&project, shift_id) {
        Ok(Ok(d)) => Answer::json(
            status("ok"),
            &json!({
                "diff": { "branch": d.branch, "base": d.base, "stat": d.stat, "patch": d.patch },
                "problem": null,
            }),
        ),
        Ok(Err(why)) => Answer::json(
            status("ok"),
            &json!({ "diff": null, "problem": no_diff_problem(project_id, shift_id, why) }),
        ),
        Err(e) => record_error("reading a shift's diff", e),
    }
}

/// Why a shift has no diff, for the screen to word; Git's own report goes to the log.
fn no_diff_problem(project_id: &str, shift_id: &str, why: shifts::NoDiff) -> Value {
    match why {
        shifts::NoDiff::NoBranch => json!({
            "kind": value("DIFF_PROBLEMS", "noBranch"), "branch": null, "folder": null,
        }),
        shifts::NoDiff::Unreadable {
            branch,
            folder,
            why,
        } => {
            eprintln!(
                "ns ui: reading the diff of shift {shift_id} in project {project_id} failed: git in {} on {branch}: {why}",
                folder.display()
            );
            json!({
                "kind": value("DIFF_PROBLEMS", "unreadable"),
                "branch": branch,
                "folder": folder.display().to_string(),
            })
        }
    }
}

fn receipt_of(outcome: &str, shift_id: &str) -> Value {
    json!({ "outcome": value("SHIFT_OUTCOMES", outcome), "shiftId": shift_id })
}

fn acted(outcome: &str, shift_id: &str) -> Answer {
    Answer::json(status("ok"), &receipt_of(outcome, shift_id))
}

/// A start's answer: the shift, and why nothing watches it when its watchman did not arm.
fn started_json(started: &shift_actions::Started) -> Value {
    let mut answer = receipt_of("started", &started.shift);
    if let Some(why) = &started.unwatched {
        answer["unwatched"] = json!({ "reason": why.text, "words": why.words.json() });
    }
    answer
}

/// Arm the watchman of a running shift that has none.
fn watch(project_id: &str, shift_id: &str, body: &[u8]) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    let parsed = match body_json(body) {
        Ok(v) => v,
        Err(a) => return a,
    };
    let connection = match shift_actions::parse_watch(parsed.as_ref()) {
        Ok(connection) => connection,
        Err(wrong) => return unfit(&wrong),
    };
    let (shift, _) = match shifts::one(&project, shift_id) {
        Ok(found) => found,
        Err(e) => return record_error("finding a shift to watch", e),
    };
    match shift_actions::arm_watchman(&project, &shift, connection.as_deref()) {
        Ok(()) => acted("watched", shift_id),
        Err(shift_actions::NotArmed::Because(why)) => Answer::refusal(
            status("conflict"),
            value("SHIFT_ERROR_CODES", "actionFailed"),
            &why,
        ),
        Err(shift_actions::NotArmed::Verb(e)) => verb_error(&e),
    }
}

/// A change of a shift that waits for the person's click, as the contract shapes it.
fn waiting_json(w: &InApp) -> Value {
    let after = |flag: &str| {
        let at = w.args.iter().position(|a| a == flag)?;
        w.args.get(at + 1)
    };
    let mut out = json!({
        "id": w.id,
        "question": w.waiting.question,
        "at": w.waiting.at,
        "kind": value("WAITING_CHANGES", if w.verb == EXTEND { "extend" } else { "rule" }),
    });
    let more = if w.verb == EXTEND {
        json!({
            "hours": after("--hours").and_then(|n| n.parse::<i64>().ok()),
            "until": after("--until"),
        })
    } else {
        json!({
            "rule": w.args.first(),
            "value": w.args.get(1).filter(|v| *v != "--unset"),
            "scope": after("--scope"),
        })
    };
    if let (Value::Object(o), Value::Object(m)) = (&mut out, more) {
        o.extend(m);
    }
    out
}

/// What a change asked for without the person's click is told when nothing can wait for it.
const NOT_BY_PERSON: &str = "only the person's own click in the app changes this";

fn not_by_person() -> Answer {
    Answer::error(
        status("forbidden"),
        value("SHIFT_ERROR_CODES", "notByPerson"),
        Some(NOT_BY_PERSON),
    )
}

/// Extend a shift's deadline or set one rule: at once for the person's own click, and for any
/// other call once they accept it in the app.
fn change(
    call: &Call,
    (project_id, shift_id): (&str, &str),
    verb: &str,
    parse: fn(&Value) -> Result<Vec<String>, shift_actions::Invalid>,
) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    let parsed = match body_json(call.body) {
        Ok(v) => v.unwrap_or(Value::Null),
        Err(a) => return a,
    };
    let asked = match parse(&parsed) {
        Ok(asked) => asked,
        Err(wrong) => return unfit(&wrong),
    };
    let name = match shifts::action_name(&project, shift_id) {
        Ok(n) => n,
        Err(e) => return record_error("finding a shift to change", e),
    };
    match shift_actions::change(&project, &name, verb, &asked, call.by_person) {
        Ok(Changed::Made) => acted("changed", shift_id),
        Ok(Changed::Waiting(waiting)) => {
            let mut answer = receipt_of("waiting", shift_id);
            answer["change"] = waiting_json(&waiting);
            Answer::json(status("accepted"), &answer)
        }
        Err(ChangeError::NotByPerson) => not_by_person(),
        Err(ChangeError::Verb(e)) => verb_error(&e),
    }
}

/// The person's answer to a change that waits for them.
fn answer_change(call: &Call, project_id: &str, shift_id: &str, change_id: &str) -> Answer {
    if !call.by_person {
        return not_by_person();
    }
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    let accept = match body_json(call.body) {
        Ok(v) => v.and_then(|v| v.get("accept").and_then(Value::as_bool)),
        Err(a) => return a,
    };
    let Some(accept) = accept else {
        return invalid_action();
    };
    let name = match shifts::action_name(&project, shift_id) {
        Ok(n) => n,
        Err(e) => return record_error("finding a shift to change", e),
    };
    match shift_actions::answer_change(&project, &name, change_id, accept) {
        Ok(true) if accept => acted("changed", shift_id),
        Ok(true) => acted("declined", shift_id),
        Ok(false) => Answer::not_found(),
        Err(e) => verb_error(&e),
    }
}

/// The body as JSON; `Ok(None)` for an empty one, `Err` for one that is not JSON.
fn body_json(body: &[u8]) -> Result<Option<Value>, Answer> {
    if body.is_empty() {
        return Ok(None);
    }
    serde_json::from_slice(body)
        .map(Some)
        .map_err(|_| invalid_action())
}

fn start(project_id: &str, body: &[u8]) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    let not_started = |why: &str| {
        eprintln!("ns ui: a start in {} was refused: {why}", project.display());
    };
    let unreadable = |why: &str| {
        not_started(why);
        Answer::error(
            status("badRequest"),
            value("SHIFT_ERROR_CODES", "invalidAction"),
            Some(why),
        )
    };
    let parsed: Value = match serde_json::from_slice(body) {
        Ok(v) => v,
        Err(e) => return unreadable(&format!("the start request is not JSON: {e}")),
    };
    let request = match shift_actions::parse_start(&parsed) {
        Ok(request) => request,
        Err(shift_actions::Invalid(field)) => {
            return unreadable(&format!("the start request's {field} cannot be used"));
        }
    };
    let outcome = shift_actions::checked_start(&project, &request);
    if let Err(why) = &outcome {
        not_started(&why.to_string());
    }
    started(&outcome)
}

/// The answer to a start or a resume.
fn started(outcome: &Result<shift_actions::Started, shift_actions::StartError>) -> Answer {
    match outcome {
        Ok(started) => Answer::json(status("ok"), &started_json(started)),
        Err(shift_actions::StartError::Branch(wrong)) => Answer::error(
            status("badRequest"),
            value("SHIFT_ERROR_CODES", "invalidBranch"),
            Some(&wrong.said),
        ),
        Err(shift_actions::StartError::Unavailable(why)) => refused(Some(why)),
        Err(shift_actions::StartError::PlanRoomOpen) => Answer::error(
            status("conflict"),
            value("SHIFT_ERROR_CODES", "planRoomOpen"),
            None,
        ),
        Err(untrusted @ shift_actions::StartError::Untrusted) => Answer::error(
            status("conflict"),
            value("SHIFT_ERROR_CODES", "folderUntrusted"),
            Some(&untrusted.to_string()),
        ),
        Err(shift_actions::StartError::Verb(e)) => verb_error(e),
    }
}

/// Go on with a paused shift where it stands.
fn resume(project_id: &str, shift_id: &str, body: &[u8]) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    let parsed = match body_json(body) {
        Ok(v) => v.unwrap_or_else(|| json!({})),
        Err(a) => return a,
    };
    let request = match shift_actions::parse_resume(&parsed) {
        Ok(request) => request,
        Err(wrong) => return unfit(&wrong),
    };
    let (shift, _) = match shifts::one(&project, shift_id) {
        Ok(found) => found,
        Err(e) => return record_error("finding a shift to resume", e),
    };
    let outcome = shift_actions::resume(&project, &shift, request);
    if let Err(why) = &outcome {
        eprintln!(
            "ns ui: resuming {shift_id} in {} was refused: {why}",
            project.display()
        );
    }
    started(&outcome)
}

/// Whether a shift of the project can start on the branch the request names.
fn branch_name(project_id: &str, url: &str) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    let name = nightshift_domain::url_text::query_value(url, "name").unwrap_or_default();
    // No name is the Coordinator's to choose, so there is nothing wrong with it.
    let problem = if name.trim().is_empty() {
        Ok(None)
    } else {
        shift_actions::branch_problem(&project, &name)
    };
    match problem {
        Ok(wrong) => Answer::json(
            status("ok"),
            &json!({ "problem": wrong.map(|w| json!({ "kind": w.kind, "said": w.said })) }),
        ),
        Err(why) => internal("checking a branch name", &why),
    }
}

fn stop(project_id: &str, shift_id: &str, body: &[u8]) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    let parsed = match body_json(body) {
        Ok(v) => v,
        Err(a) => return a,
    };
    let reason = match shift_actions::parse_stop(parsed.as_ref()) {
        Ok(reason) => reason,
        Err(wrong) => return unfit(&wrong),
    };
    let name = match shifts::action_name(&project, shift_id) {
        Ok(n) => n,
        Err(e) => return record_error("finding a shift to stop", e),
    };
    match shift_actions::stop(&project, &name, reason.as_deref()) {
        Ok(()) => acted("stopped", shift_id),
        Err(e) => verb_error(&e),
    }
}

/// File a paused shift for good, with what the person chose about its open work.
fn file(project_id: &str, shift_id: &str, body: &[u8]) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    let parsed = match body_json(body) {
        Ok(v) => v,
        Err(a) => return a,
    };
    let choices = match shift_actions::parse_file(parsed.as_ref()) {
        Ok(choices) => choices,
        Err(wrong) => return unfit(&wrong),
    };
    let (shift, _) = match shifts::one(&project, shift_id) {
        Ok(found) => found,
        Err(e) => return record_error("finding a shift to file", e),
    };
    match shift_actions::file(&project, &shift, &choices) {
        Ok(shift_actions::Filed::As(id)) => acted("filed", &id),
        Ok(shift_actions::Filed::Incomplete(why)) => refused(Some(&why)),
        Ok(shift_actions::Filed::Held(by)) => Answer::error(
            status("conflict"),
            value("SHIFT_ERROR_CODES", "fileOpen"),
            by.as_deref(),
        ),
        Err(e) => verb_error(&e),
    }
}

fn message(project_id: &str, shift_id: &str, body: &[u8]) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    let parsed = match body_json(body) {
        Ok(v) => v.unwrap_or(Value::Null),
        Err(a) => return a,
    };
    let text = match shift_actions::parse_message(&parsed) {
        Ok(text) => text,
        Err(wrong) => return unfit(&wrong),
    };
    let name = match shifts::action_name(&project, shift_id) {
        Ok(n) => n,
        Err(e) => return record_error("finding a shift to message", e),
    };
    match shift_actions::message(&project, &name, &text) {
        Ok(()) => acted("sent", shift_id),
        Err(e) => verb_error(&e),
    }
}

/// The answer when `call` is a shift route; `None` when it is not one.
#[must_use]
pub fn route(call: &Call) -> Option<Answer> {
    let path = crate::path_of(call.url);
    if let Some(h) = path_match(value("SHIFT_PATHS", "shifts"), path) {
        return Some(match call.method {
            "GET" => list(&h[0]),
            "POST" => start(&h[0], call.body),
            _ => Answer::not_found(),
        });
    }
    match call.method {
        "GET" => read_route(call, path),
        "POST" => change_route(call, path),
        _ => None,
    }
}

/// The answer when `call` reads one of a shift's records; `None` when it is not one.
fn read_route(call: &Call, path: &str) -> Option<Answer> {
    let at = |key: &str| path_match(value("SHIFT_PATHS", key), path);
    if let Some(h) = at("branchName") {
        return Some(branch_name(&h[0], call.url));
    }
    if let Some(h) = at("shift") {
        return Some(one(&h[0], &h[1]));
    }
    if let Some(h) = path_match(text("TIMELINE_PATH"), path) {
        return Some(super::timeline::answer(&h[0], &h[1]));
    }
    if let Some(h) = path_match(text("COMPUTER_USE_PATH"), path) {
        return Some(super::computer_use::answer(&h[0], &h[1]));
    }
    if let Some(h) = path_match(text("PROJECT_COMPUTER_USE_PATH"), path) {
        return Some(super::computer_use::project_answer(&h[0]));
    }
    if let Some(h) = at("diff") {
        return Some(diff(&h[0], &h[1]));
    }
    if let Some(h) = at("receiptCommands") {
        return Some(receipt_commands(&h[0], &h[1], &h[2]));
    }
    if let Some(h) = at("commandOutput") {
        return Some(command_output(&h[0], &h[1], &h[2], call.url));
    }
    if let Some(h) = at("receipt") {
        return Some(receipt(&h[0], &h[1], &h[2]));
    }
    if let Some(h) = at("image") {
        return Some(image(&h[0], &h[1], &h[2]));
    }
    let h = at("recordFile")?;
    Some(record_file(&h[0], &h[1]))
}

/// The answer when `call` changes a shift: a receipt's review, an item's chosen attempt, a stop,
/// its deadline, one of its rules, its watchman or a message; `None` when it is not one.
fn change_route(call: &Call, path: &str) -> Option<Answer> {
    let at = |key: &str| path_match(value("SHIFT_PATHS", key), path);
    if let Some(h) = at("receiptReview") {
        return Some(review(&h[0], &h[1], &h[2], call.body));
    }
    if let Some(h) = at("itemCompetition") {
        return Some(choose_candidate(&h[0], &h[1], &h[2], call.body));
    }
    if let Some(h) = at("stop") {
        return Some(stop(&h[0], &h[1], call.body));
    }
    if let Some(h) = at("file") {
        return Some(file(&h[0], &h[1], call.body));
    }
    if let Some(h) = at("resume") {
        return Some(resume(&h[0], &h[1], call.body));
    }
    if let Some(h) = at("extend") {
        let parse = shift_actions::parse_extend;
        return Some(change(call, (&h[0], &h[1]), EXTEND, parse));
    }
    if let Some(h) = at("rule") {
        let parse = shift_actions::parse_rule;
        return Some(change(call, (&h[0], &h[1]), SET_RULE, parse));
    }
    if let Some(h) = at("waitingChange") {
        return Some(answer_change(call, &h[0], &h[1], &h[2]));
    }
    if let Some(h) = at("watchman") {
        return Some(watch(&h[0], &h[1], call.body));
    }
    if let Some(h) = at("leavePlanRoom") {
        return Some(leave_plan_room(&h[0]));
    }
    let h = at("message")?;
    Some(message(&h[0], &h[1], call.body))
}

fn leave_plan_room(project_id: &str) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    match shift_actions::leave_plan_room(&project) {
        Ok(left) => Answer::json(status("ok"), &json!({ "left": left })),
        Err(e) => internal("leaving the plan room", &e),
    }
}
