//! Schedules: the list with each one's next due time, a schedule's starts, and the changes, which go
//! through the plugin's `ns schedule`.

use std::path::Path;

use serde_json::{json, Map, Value};

use nightshift_application::app::contract::{error, path_match, status, value};
use nightshift_application::app::schedules::{self, ScheduleError, Summary};
use nightshift_application::system::clock::changed_at;
use nightshift_domain::calendar::utc_text;
use nightshift_domain::scheduled::Start;

use super::{internal, no_copy, Call};
use crate::{Answer, Shared};

/// The actions the action path takes, as the contract names them.
const ACTIONS: [&str; 5] = ["change", "pause", "resume", "remove", "run"];

/// Why a schedule was not saved or run: a refusal carries its reason, which says what to change.
fn failed(e: ScheduleError) -> Answer {
    match e {
        ScheduleError::Invalid(why) | ScheduleError::Refused(why) => {
            Answer::error(status("badRequest"), error("nsRefused"), Some(&why))
        }
        ScheduleError::NoCopy(why) => no_copy(&why),
        ScheduleError::Unreadable(why) => internal("reading schedules", &why),
    }
}

fn summary_json(s: &Summary) -> Value {
    let k = &s.schedule;
    json!({
        "id": k.id,
        "scope": k.scope,
        "projectPath": k.project_path,
        "projectId": k.project_path.as_deref().map(nightshift_domain::project::id),
        "name": k.name,
        "active": !s.paused,
        "cadence": k.cadence.word(),
        "kind": k.kind,
        "clean": k.clean,
        "host": k.host,
        "model": k.model,
        "effort": k.effort,
        "access": k.access,
        "nextDue": s.next_due,
        "created": utc_text(k.created_at),
        "updated": changed_at(Path::new(&k.file)).map(utc_text),
        "running": s.running,
        "file": k.file,
        // As they were set, for the form that changes them.
        "fields": {
            "every": k.every, "time": k.time, "weekdays": k.weekdays, "monthday": k.monthday, "date": k.date,
            "timezone": k.timezone, "prompt": k.prompt, "plan": k.plan, "skill": k.skill, "context": k.context,
            "overlap": if k.queue { "queue" } else { "skip" }, "missed": if k.run_missed { "run" } else { "skip" }, "limit": k.limit_minutes,
        },
    })
}

/// One run as the contract shapes it.
fn run_json(r: &Start) -> Value {
    json!({
        "id": r.id, "started": r.started, "ended": r.ended, "outcome": r.outcome,
        "tokens": r.tokens, "session": r.session, "shift": r.shift,
    })
}

/// Every run of every schedule, newest first, each with the schedule it was. One schedule whose
/// runs cannot be read is named and leaves the others.
fn every_run(shared: &Shared) -> Answer {
    let mut runs: Vec<(String, Value)> = Vec::new();
    let mut unread: Vec<String> = Vec::new();
    for s in shared.scheduler.summaries() {
        let k = &s.schedule;
        match schedules::starts_of(k) {
            Ok(starts) => runs.extend(starts.iter().map(|r| {
                let mut run = run_json(r);
                run["schedule"] = json!({
                    "id": k.id, "name": k.name, "scope": k.scope,
                    "projectId": k.project_path.as_deref().map(nightshift_domain::project::id),
                });
                (r.started.clone(), run)
            })),
            Err(e) => {
                eprintln!(
                    "ns ui: the runs of the schedule {} cannot be read: {e:?}",
                    k.name
                );
                unread.push(k.name.clone());
            }
        }
    }
    runs.sort_by(|a, b| b.0.cmp(&a.0));
    Answer::json(
        status("ok"),
        &json!({ "runs": runs.into_iter().map(|(_, run)| run).collect::<Vec<_>>(), "unread": unread }),
    )
}

fn listed(shared: &Shared, code: u16) -> Answer {
    let all = shared.scheduler.summaries();
    Answer::json(
        code,
        &json!({ "schedules": all.iter().map(summary_json).collect::<Vec<_>>() }),
    )
}

fn body(call: &Call) -> Result<Map<String, Value>, Answer> {
    if call.body.is_empty() {
        return Ok(Map::new());
    }
    match serde_json::from_slice::<Value>(call.body) {
        Ok(Value::Object(m)) => Ok(m),
        _ => Err(Answer::error(
            status("badRequest"),
            error("invalidRequest"),
            Some("the body must be a JSON object"),
        )),
    }
}

fn changed(shared: &Shared, code: u16, result: Result<(), ScheduleError>) -> Answer {
    match result {
        Ok(()) => {
            shared.scheduler.reload();
            crate::events::schedules_changed(shared);
            listed(shared, code)
        }
        Err(e) => failed(e),
    }
}

/// The answer when `call` is a schedules route; `None` when it is not one.
#[must_use]
pub fn route(shared: &Shared, call: &Call) -> Option<Answer> {
    let path = crate::path_of(call.url);
    let root = value("SCHEDULE_PATHS", "schedules");
    if path == root && call.method == "GET" {
        let all = shared.scheduler.summaries();
        let problems = shared.scheduler.problems();
        return Some(Answer::json(
            status("ok"),
            &json!({
                "schedules": all.iter().map(summary_json).collect::<Vec<_>>(),
                "problems": problems.iter().map(|(file, reason)| json!({ "file": file, "reason": reason })).collect::<Vec<_>>(),
                "runsOnlyWhileAppIsOpen": true,
            }),
        ));
    }
    if path == value("SCHEDULE_PATHS", "runs") && call.method == "GET" {
        return Some(every_run(shared));
    }
    if call.method != "POST" {
        return None;
    }
    let verb = if path == root {
        "add"
    } else if path == value("SCHEDULE_PATHS", "starts") {
        "starts"
    } else {
        let found = path_match(value("SCHEDULE_PATHS", "action"), path)?;
        ACTIONS.iter().copied().find(|a| *a == found[0])?
    };
    let b = match body(call) {
        Ok(b) => b,
        Err(a) => return Some(a),
    };
    let place = match schedules::place_of(b.get("target").unwrap_or(&Value::Null)) {
        Ok(p) => p,
        Err(e) => return Some(failed(e)),
    };
    Some(match verb {
        "add" => changed(
            shared,
            status("created"),
            schedules::add(&place, b.get("fields")),
        ),
        "starts" => {
            match schedules::id_of(b.get("id")).and_then(|id| schedules::starts(&place, &id)) {
                Ok(starts) => Answer::json(
                    status("ok"),
                    &json!({ "starts": starts.iter().map(run_json).collect::<Vec<_>>() }),
                ),
                Err(e) => failed(e),
            }
        }
        "run" => match schedules::id_of(b.get("id"))
            .and_then(|id| shared.scheduler.run_now(&place, &id))
        {
            Ok(()) => listed(shared, status("accepted")),
            Err(e) => failed(e),
        },
        action => changed(
            shared,
            status("ok"),
            schedules::id_of(b.get("id")).and_then(|id| schedules::act(&place, action, &id, &b)),
        ),
    })
}
