//! A project's runs: the list, one run, its receipts, images and diff, and the start, stop and
//! message actions.

use std::path::PathBuf;

use serde_json::{json, Value};

use nightshift_application::app::commands;
use nightshift_application::app::contract::{
    number as contract_number, path_match, status, text, value,
};
use nightshift_application::app::projects;
use nightshift_application::app::run_actions::{self, ChangeError, Changed};
use nightshift_application::app::runs::{self, Run, RunError};
use nightshift_application::app::verbs::{self, VerbError};
use nightshift_domain::calendar::utc_text;
use nightshift_domain::observed::Observation;
use nightshift_domain::owner_request::{EXTEND, SET_RULE};
use nightshift_domain::punch::ItemState;
use nightshift_domain::shift_history::History;
use nightshift_domain::shift_records::{Sender, ShiftState};
use nightshift_domain::shift_review::{Check, Review};
use nightshift_infra::owner_request::InApp;

use super::{internal, item_state, Call};
use crate::Answer;

/// A receipt image opened on its own runs no script and loads nothing.
const IMAGE_POLICY: &str = "default-src 'none'; style-src 'unsafe-inline'; img-src data:";

/// A record's file is sent as the text it is.
const RECORD_FILE_TYPE: &str = "text/plain; charset=utf-8";

pub(super) fn run_error(what: &str, e: RunError) -> Answer {
    match e {
        RunError::NotFound => Answer::not_found(),
        RunError::Unreadable(why) => internal(what, &why),
    }
}

fn verb_error(e: &VerbError) -> Answer {
    match e {
        VerbError::PluginMissing => Answer::error(
            status("conflict"),
            value("RUN_ERROR_CODES", "pluginMissing"),
            None,
        ),
        VerbError::Refused { stderr, .. } => refused(verbs::reason(stderr).as_deref()),
    }
}

/// A run action that was not done, with the reason when there is one a person can read.
fn refused(why: Option<&str>) -> Answer {
    Answer::error(
        status("conflict"),
        value("RUN_ERROR_CODES", "actionFailed"),
        why,
    )
}

fn invalid_action() -> Answer {
    Answer::error(
        status("badRequest"),
        value("RUN_ERROR_CODES", "invalidAction"),
        None,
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

fn run_state(s: ShiftState) -> &'static str {
    match s {
        ShiftState::Armed => value("RUN_STATES", "armed"),
        ShiftState::Stopped => value("RUN_STATES", "stopped"),
        ShiftState::Ended => value("RUN_STATES", "ended"),
        ShiftState::NotArmed => value("RUN_STATES", "notArmed"),
    }
}

fn summary(run: &Run) -> Value {
    json!({
        "id": run.id,
        "place": value("RUN_PLACES", if run.archive.is_some() { "filed" } else { "live" }),
        "archive": run.archive,
        "filedOn": run.filed_on,
        "role": run.role.word(),
        "lane": run.role.number(),
        "parentId": run.parent_id,
        "itemId": run.item_id,
        "state": run_state(run.state),
        "title": run.title,
        "open": run.count(ItemState::Open),
        "ticked": run.count(ItemState::Ticked),
        "stopped": run.count(ItemState::Stopped),
        "openItemId": run.open_item_id(),
        "tokens": {
            "input": run.tokens.input,
            "cacheWrite": run.tokens.cache_write,
            "cacheRead": run.tokens.cache_read,
            "output": run.tokens.output,
            "reasoning": run.tokens.reasoning,
        },
        "models": run.models.iter().map(|(host, model)| json!({ "host": host, "model": model })).collect::<Vec<_>>(),
        "time": { "workingSeconds": run.working_seconds, "pausedSeconds": run.paused_seconds },
    })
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

/// A shift's history as the contract shapes it; its times are as they stand at `now`.
fn history_json(h: &History, now: i64) -> Value {
    let time = h.seconds(now);
    json!({
        "startedAt": h.started.map(utc_text),
        "finishedAt": h.finished.map(utc_text),
        "elapsedSeconds": time.map(|(elapsed, _)| elapsed),
        "pausedSeconds": time.map(|(_, paused)| paused),
        "pauses": h.pauses.iter().map(|p| json!({
            "from": utc_text(p.from),
            "to": p.to.map(utc_text),
            "why": value("PAUSE_REASONS", p.why.key()),
            "said": p.said,
        })).collect::<Vec<_>>(),
    })
}

/// An item's attempts as the contract shapes them.
fn item_attempts_json(a: &runs::ItemAttempts) -> Value {
    let lane = |l: &runs::AttemptLane| {
        json!({
            "number": l.number, "seat": l.seat, "state": l.state, "run": l.run,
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
        "lanes": a.lanes.iter().map(lane).collect::<Vec<_>>(),
        "judges": a.judges.iter().map(lane).collect::<Vec<_>>(),
        "verdicts": a.verdicts.iter().map(|v| json!({
            "take": v.take, "with": v.with, "by": v.by, "standing": v.standing.word(),
            "at": v.at, "why": v.why,
        })).collect::<Vec<_>>(),
    })
}

/// A person's choice among the attempts at one item of a run.
fn choose_attempt(project_id: &str, run_id: &str, item: &str, body: &[u8]) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    let parsed = match body_json(body) {
        Ok(v) => v.unwrap_or(Value::Null),
        Err(a) => return a,
    };
    let Ok(choice) = run_actions::parse_choice(&parsed) else {
        return invalid_action();
    };
    let (run, _) = match runs::one(&project, run_id) {
        Ok(found) => found,
        Err(e) => return run_error("finding a run to judge", e),
    };
    // A filed run's records stay as they are; a live run of its name is another shift.
    if run.archive.is_some() {
        return Answer::not_found();
    }
    if !run
        .items
        .iter()
        .any(|i| i.id == item && i.competition.is_some())
    {
        return Answer::not_found();
    }
    match run_actions::choose_attempt(&project, &run.run_name, item, &choice) {
        Ok(()) => match runs::attempts(&project, &run) {
            Ok(all) => Answer::json(
                status("ok"),
                &json!({ "attempts": all.iter().find(|a| a.item_id == item).map(item_attempts_json) }),
            ),
            Err(e) => run_error("reading the attempts", e),
        },
        Err(e) => verb_error(&e),
    }
}

fn detail(
    run: &Run,
    agents: &[Run],
    checks: &[Check],
    review: &Review,
    attempts: &[runs::ItemAttempts],
) -> Value {
    let mut out = summary(run);
    let sender = |s: Sender| {
        value(
            "MESSAGE_SENDERS",
            if s == Sender::Owner {
                "owner"
            } else {
                "worker"
            },
        )
    };
    let more = json!({
        "items": run.items.iter().map(|i| json!({
            "number": i.number, "id": i.id, "title": i.title, "state": item_state(i.state), "receiptId": i.receipt_id,
            "criteria": i.criteria, "worker": i.worker.as_ref().map(super::plans::seat_json),
        })).collect::<Vec<_>>(),
        "receipts": run.receipts.iter().map(|r| json!({ "id": r.id, "itemId": r.item_id, "path": r.path, "kind": r.kind.word() })).collect::<Vec<_>>(),
        // A record that cannot be read leaves the run readable: its items then show no review.
        "reviews": runs::reviews(run).unwrap_or_default().iter().map(item_review_json).collect::<Vec<_>>(),
        "attempts": attempts.iter().map(item_attempts_json).collect::<Vec<_>>(),
        "evidence": run.evidence.iter().map(|e| json!({
            "id": e.id, "path": e.path, "kind": value("EVIDENCE_KINDS", if e.finding { "finding" } else { "file" }),
        })).collect::<Vec<_>>(),
        "snags": run.snags.as_ref().map(|s| json!({
            "path": s.path,
            "entries": s.entries.iter().map(|t| json!({ "text": t })).collect::<Vec<_>>(),
            "filed": s.filed.as_ref().map(|(label, path)| json!({ "label": label, "path": path })),
        })),
        "messages": run.messages.as_ref().map(|t| json!({
            "path": t.path,
            "messages": t.messages.iter().map(|(who, time, text)| json!({ "from": sender(*who), "time": time, "text": text })).collect::<Vec<_>>(),
        })),
        "shiftLog": run.shift_log.as_ref().map(|l| json!({ "path": l.path, "lines": l.lines })),
        "helpers": agents.iter().map(summary).collect::<Vec<_>>(),
        "checks": checks.iter().map(check_json).collect::<Vec<_>>(),
        "review": review_json(review),
    });
    if let (Value::Object(o), Value::Object(m)) = (&mut out, more) {
        o.extend(m);
    }
    out
}

fn list(project_id: &str) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    match runs::all(&project) {
        Ok(all) => Answer::json(
            status("ok"),
            &json!({
                "projectId": project_id,
                "runs": all
                    .iter()
                    .filter(|run| !run.is_empty_and_unstarted())
                    .map(summary)
                    .collect::<Vec<_>>(),
            }),
        ),
        Err(e) => run_error("reading the runs", e),
    }
}

fn one(project_id: &str, run_id: &str) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    let read = runs::one(&project, run_id).and_then(|(run, agents)| {
        let (checks, review) = runs::insight(&project, &run, &agents)?;
        // Attempts that cannot be read leave the run readable: its items then show no lanes.
        let attempts = runs::attempts(&project, &run).unwrap_or_default();
        let mut body = detail(&run, &agents, &checks, &review, &attempts);
        body["checking"] = runs::checking(&project, &run)?.unwrap_or(Value::Null);
        if let Some(history) = runs::history(&run)? {
            body["history"] = history_json(&history, nightshift_infra::clock::epoch_now());
        }
        body["waitingChanges"] = if run.archive.is_none() {
            run_actions::waiting_changes(&project, &run.run_name)
                .iter()
                .map(waiting_json)
                .collect()
        } else {
            json!([])
        };
        if let Some(watch) = run_actions::watch_state(&project, &run) {
            body["watch"] = json!(watch);
        }
        Ok(body)
    });
    match read {
        Ok(body) => Answer::json(status("ok"), &body),
        Err(e) => run_error("reading a run", e),
    }
}

fn receipt(project_id: &str, run_id: &str, receipt_id: &str) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    match runs::receipt(&project, run_id, receipt_id) {
        Ok((link, markdown)) => Answer::json(
            status("ok"),
            &json!({ "id": link.id, "itemId": link.item_id, "path": link.path, "kind": link.kind.word(), "markdown": markdown }),
        ),
        Err(e) => run_error("reading a receipt", e),
    }
}

/// An item's review record as the contract shapes it.
fn item_review_json(r: &runs::ItemReview) -> Value {
    use nightshift_domain::review::Verdict;
    json!({
        "itemId": r.item_id,
        "receiptId": r.receipt_id,
        "standing": r.review.standing().word(),
        "open": r.review.open(),
        "comments": r.review.comments.iter().map(|c| json!({
            "id": c.id, "kind": c.kind.word(), "by": c.by, "at": c.at, "on": c.on, "text": c.text,
            "open": c.open(),
            "replies": c.replies.iter().map(|reply| json!({
                "at": reply.at, "commit": reply.commit, "text": reply.text,
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "verdicts": r.review.verdicts.iter().map(|v| match v {
            Verdict::Accepted { by, at } => json!({ "verdict": "accepted", "by": by, "at": at }),
            Verdict::SentBack { by, at, reason, to, revision } => json!({
                "verdict": "sent-back", "by": by, "at": at, "reason": reason, "to": to, "revision": revision,
            }),
        }).collect::<Vec<_>>(),
    })
}

/// One review action on the receipt's item: a comment, an acceptance, or sending it back.
fn review(project_id: &str, run_id: &str, receipt_id: &str, body: &[u8]) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    let parsed = match body_json(body) {
        Ok(v) => v.unwrap_or(Value::Null),
        Err(a) => return a,
    };
    let Ok(action) = run_actions::parse_review(&parsed) else {
        return invalid_action();
    };
    let (run, _) = match runs::one(&project, run_id) {
        Ok(found) => found,
        Err(e) => return run_error("finding a run to review", e),
    };
    // A filed run's records stay as they are; a live run of its name is another shift.
    if run.archive.is_some() {
        return Answer::not_found();
    }
    let Some(item) = run
        .receipts
        .iter()
        .find(|r| r.id == receipt_id)
        .and_then(|r| r.item_id.clone())
    else {
        return Answer::not_found();
    };
    match run_actions::review(&project, &run.run_name, &item, &action) {
        Ok(()) => match runs::reviews(&run) {
            Ok(all) => Answer::json(
                status("ok"),
                &json!({ "review": all.iter().find(|r| r.item_id == item).map(item_review_json) }),
            ),
            Err(e) => run_error("reading a review", e),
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
fn receipt_commands(project_id: &str, run_id: &str, receipt_id: &str) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    match commands::of_receipt(&project, run_id, receipt_id) {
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
        Err(e) => run_error("reading the commands that ran", e),
    }
}

/// A portion of one command's output, or word that it cannot be had.
fn command_output(project_id: &str, run_id: &str, call_id: &str, url: &str) -> Answer {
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
    match commands::output(&project, run_id, call_id, offset, limit) {
        Ok(Some(o)) => Answer::json(
            status("ok"),
            &json!({ "available": true, "text": o.text, "offset": o.offset, "total": o.total, "cutByHost": o.cut_by_host }),
        ),
        Ok(None) => Answer::json(
            status("ok"),
            &json!({ "available": false, "text": "", "offset": 0, "total": 0, "cutByHost": false }),
        ),
        Err(e) => run_error("reading a command's output", e),
    }
}

fn image(project_id: &str, run_id: &str, path: &str) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    match runs::image(&project, run_id, path) {
        Ok((bytes, kind)) => Answer::bytes(status("ok"), kind, bytes)
            .with_header("content-security-policy", IMAGE_POLICY)
            .with_header("x-content-type-options", "nosniff")
            .with_header("cache-control", "no-cache"),
        Err(e) => run_error("reading a receipt image", e),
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
        Err(e) => run_error("reading a record's file", e),
    }
}

fn diff(project_id: &str, run_id: &str) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    match runs::diff(&project, run_id) {
        Ok(Ok(d)) => Answer::json(
            status("ok"),
            &json!({
                "diff": { "branch": d.branch, "base": d.base, "stat": d.stat, "patch": d.patch },
                "problem": null,
            }),
        ),
        Ok(Err(why)) => Answer::json(
            status("ok"),
            &json!({ "diff": null, "problem": no_diff_problem(project_id, run_id, why) }),
        ),
        Err(e) => run_error("reading a run's diff", e),
    }
}

/// Why a run has no diff, for the screen to word; Git's own report goes to the log.
fn no_diff_problem(project_id: &str, run_id: &str, why: runs::NoDiff) -> Value {
    match why {
        runs::NoDiff::NoBranch => json!({
            "kind": value("DIFF_PROBLEMS", "noBranch"), "branch": null, "folder": null,
        }),
        runs::NoDiff::Unreadable {
            branch,
            folder,
            why,
        } => {
            eprintln!(
                "ns ui: reading the diff of run {run_id} in project {project_id} failed: git in {} on {branch}: {why}",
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

fn receipt_of(outcome: &str, run_id: &str) -> Value {
    json!({ "outcome": value("RUN_OUTCOMES", outcome), "runId": run_id })
}

fn acted(outcome: &str, run_id: &str) -> Answer {
    Answer::json(status("ok"), &receipt_of(outcome, run_id))
}

/// A start's answer: the shift, and why nothing watches it when its watchman did not arm.
fn started_json(started: &run_actions::Started) -> Value {
    let mut answer = receipt_of("started", &started.shift);
    if let Some(reason) = &started.unwatched {
        answer["unwatched"] = json!({ "reason": reason });
    }
    answer
}

/// Arm the watchman of a running shift that has none.
fn watch(project_id: &str, run_id: &str, body: &[u8]) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    let parsed = match body_json(body) {
        Ok(v) => v,
        Err(a) => return a,
    };
    let Ok(connection) = run_actions::parse_watch(parsed.as_ref()) else {
        return invalid_action();
    };
    let (run, _) = match runs::one(&project, run_id) {
        Ok(found) => found,
        Err(e) => return run_error("finding a run to watch", e),
    };
    match run_actions::arm_watchman(&project, &run, connection.as_deref()) {
        Ok(()) => acted("watched", run_id),
        Err(e) => verb_error(&e),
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
        value("RUN_ERROR_CODES", "notByPerson"),
        Some(NOT_BY_PERSON),
    )
}

/// Extend a shift's deadline or set one rule: at once for the person's own click, and for any
/// other call once they accept it in the app.
fn change(
    call: &Call,
    (project_id, run_id): (&str, &str),
    verb: &str,
    parse: fn(&Value) -> Result<Vec<String>, run_actions::Invalid>,
) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    let parsed = match body_json(call.body) {
        Ok(v) => v.unwrap_or(Value::Null),
        Err(a) => return a,
    };
    let Ok(asked) = parse(&parsed) else {
        return invalid_action();
    };
    let name = match runs::action_name(&project, run_id) {
        Ok(n) => n,
        Err(e) => return run_error("finding a run to change", e),
    };
    match run_actions::change(&project, &name, verb, &asked, call.by_person) {
        Ok(Changed::Made) => acted("changed", run_id),
        Ok(Changed::Waiting(waiting)) => {
            let mut answer = receipt_of("waiting", run_id);
            answer["change"] = waiting_json(&waiting);
            Answer::json(status("accepted"), &answer)
        }
        Err(ChangeError::NotByPerson) => not_by_person(),
        Err(ChangeError::Verb(e)) => verb_error(&e),
    }
}

/// The person's answer to a change that waits for them.
fn answer_change(call: &Call, project_id: &str, run_id: &str, change_id: &str) -> Answer {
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
    let name = match runs::action_name(&project, run_id) {
        Ok(n) => n,
        Err(e) => return run_error("finding a run to change", e),
    };
    match run_actions::answer_change(&project, &name, change_id, accept) {
        Ok(true) if accept => acted("changed", run_id),
        Ok(true) => acted("declined", run_id),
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
    let parsed = match body_json(body) {
        Ok(v) => v.unwrap_or(Value::Null),
        Err(a) => return a,
    };
    let Ok(request) = run_actions::parse_start(&parsed) else {
        return invalid_action();
    };
    match run_actions::checked_start(&project, &request) {
        Ok(started) => Answer::json(status("ok"), &started_json(&started)),
        Err(run_actions::StartError::Unavailable(why)) => refused(Some(&why)),
        Err(run_actions::StartError::PlanRoomOpen) => Answer::error(
            status("conflict"),
            value("RUN_ERROR_CODES", "planRoomOpen"),
            None,
        ),
        Err(untrusted @ run_actions::StartError::Untrusted) => Answer::error(
            status("conflict"),
            value("RUN_ERROR_CODES", "folderUntrusted"),
            Some(&untrusted.to_string()),
        ),
        Err(run_actions::StartError::Verb(e)) => verb_error(&e),
    }
}

fn stop(project_id: &str, run_id: &str, body: &[u8]) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    let parsed = match body_json(body) {
        Ok(v) => v,
        Err(a) => return a,
    };
    let Ok(reason) = run_actions::parse_stop(parsed.as_ref()) else {
        return invalid_action();
    };
    let name = match runs::action_name(&project, run_id) {
        Ok(n) => n,
        Err(e) => return run_error("finding a run to stop", e),
    };
    match run_actions::stop(&project, &name, reason.as_deref()) {
        Ok(()) => acted("stopped", run_id),
        Err(e) => verb_error(&e),
    }
}

fn message(project_id: &str, run_id: &str, body: &[u8]) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    let parsed = match body_json(body) {
        Ok(v) => v.unwrap_or(Value::Null),
        Err(a) => return a,
    };
    let Ok(text) = run_actions::parse_message(&parsed) else {
        return invalid_action();
    };
    let name = match runs::action_name(&project, run_id) {
        Ok(n) => n,
        Err(e) => return run_error("finding a run to message", e),
    };
    match run_actions::message(&project, &name, &text) {
        Ok(()) => acted("sent", run_id),
        Err(e) => verb_error(&e),
    }
}

/// The answer when `call` is a run route; `None` when it is not one.
#[must_use]
pub fn route(call: &Call) -> Option<Answer> {
    let path = crate::path_of(call.url);
    if let Some(h) = path_match(value("RUN_PATHS", "runs"), path) {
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

/// The answer when `call` reads one of a run's records; `None` when it is not one.
fn read_route(call: &Call, path: &str) -> Option<Answer> {
    let at = |key: &str| path_match(value("RUN_PATHS", key), path);
    if let Some(h) = at("run") {
        return Some(one(&h[0], &h[1]));
    }
    if let Some(h) = path_match(text("TIMELINE_PATH"), path) {
        return Some(super::timeline::answer(&h[0], &h[1]));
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

/// The answer when `call` changes a run: a receipt's review, an item's chosen attempt, a stop,
/// its deadline, one of its rules, its watchman or a message; `None` when it is not one.
fn change_route(call: &Call, path: &str) -> Option<Answer> {
    let at = |key: &str| path_match(value("RUN_PATHS", key), path);
    if let Some(h) = at("receiptReview") {
        return Some(review(&h[0], &h[1], &h[2], call.body));
    }
    if let Some(h) = at("itemAttempts") {
        return Some(choose_attempt(&h[0], &h[1], &h[2], call.body));
    }
    if let Some(h) = at("stop") {
        return Some(stop(&h[0], &h[1], call.body));
    }
    if let Some(h) = at("extend") {
        let parse = run_actions::parse_extend;
        return Some(change(call, (&h[0], &h[1]), EXTEND, parse));
    }
    if let Some(h) = at("rule") {
        let parse = run_actions::parse_rule;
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
    match run_actions::leave_plan_room(&project) {
        Ok(left) => Answer::json(status("ok"), &json!({ "left": left })),
        Err(e) => internal("leaving the plan room", &e),
    }
}
