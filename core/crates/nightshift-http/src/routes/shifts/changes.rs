//! What the app does to a shift: starting, going on, stopping, filing, messages and changes of its rules.

use nightshift_application::app::contract::{status, value};
use nightshift_application::app::shift_actions::{ChangeError, Changed};
use nightshift_application::app::{shift_actions, shifts};
use nightshift_application::rules::owner_request::InApp;
use nightshift_domain::owner_request::EXTEND;
use serde_json::{json, Value};

use super::{
    acted, body_json, invalid_action, ready_project, receipt_of, record_error, refused, unfit,
    verb_error,
};
use crate::routes::{internal, Call};
use crate::Answer;

/// A start's answer: the shift, and why nothing watches it when its watchman did not arm.
fn started_json(started: &shift_actions::Started) -> Value {
    let mut answer = receipt_of("started", &started.shift);
    if let Some(why) = &started.unwatched {
        answer["unwatched"] = json!({ "reason": why.text, "words": why.words.json() });
    }
    if let Some(w) = &started.warning {
        answer["warning"] = json!(w);
    }
    answer
}

/// Arm the watchman of a running shift that has none.
pub(super) fn watch(project_id: &str, shift_id: &str, body: &[u8]) -> Answer {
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
pub(super) fn waiting_json(w: &InApp) -> Value {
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
pub(super) fn change(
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
pub(super) fn answer_change(
    call: &Call,
    project_id: &str,
    shift_id: &str,
    change_id: &str,
) -> Answer {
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

pub(super) fn start(project_id: &str, body: &[u8], by_person: bool) -> Answer {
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
    let outcome = shift_actions::checked_start(&project, &request, by_person);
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
        Err(untrusted @ shift_actions::StartError::Untrusted) => Answer::error(
            status("conflict"),
            value("SHIFT_ERROR_CODES", "folderUntrusted"),
            Some(&untrusted.to_string()),
        ),
        Err(shift_actions::StartError::Verb(e)) => verb_error(e),
    }
}

/// Go on with a paused shift where it stands.
pub(super) fn resume(project_id: &str, shift_id: &str, body: &[u8], by_person: bool) -> Answer {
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
    let outcome = shift_actions::resume(&project, &shift, request, by_person);
    if let Err(why) = &outcome {
        eprintln!(
            "ns ui: resuming {shift_id} in {} was refused: {why}",
            project.display()
        );
    }
    started(&outcome)
}

/// Whether a shift of the project can start on the branch the request names.
pub(super) fn branch_name(project_id: &str, url: &str) -> Answer {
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

pub(super) fn stop(project_id: &str, shift_id: &str, body: &[u8]) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    let parsed = match body_json(body) {
        Ok(v) => v,
        Err(a) => return a,
    };
    let order = match shift_actions::parse_stop(parsed.as_ref()) {
        Ok(order) => order,
        Err(wrong) => return unfit(&wrong),
    };
    let name = match shifts::action_name(&project, shift_id) {
        Ok(n) => n,
        Err(e) => return record_error("finding a shift to stop", e),
    };
    match shift_actions::stop(&project, &name, &order) {
        Ok(()) => acted("stopped", shift_id),
        Err(e) => verb_error(&e),
    }
}

/// File a paused shift for good, with what the person chose about its open work.
pub(super) fn file(project_id: &str, shift_id: &str, body: &[u8]) -> Answer {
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
        Ok(shift_actions::Filed::Running(program)) => Answer::error(
            status("conflict"),
            value("SHIFT_ERROR_CODES", "programStays"),
            Some(&program),
        ),
        Err(e) => verb_error(&e),
    }
}

/// Mark an open item of a paused shift as already done, or take that mark back.
pub(super) fn already_done(call: &Call, project_id: &str, shift_id: &str, item: &str) -> Answer {
    if !call.by_person {
        return not_by_person();
    }
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    let parsed = match body_json(call.body) {
        Ok(v) => v,
        Err(a) => return a,
    };
    let take_back = match shift_actions::parse_take_back(parsed.as_ref()) {
        Ok(take_back) => take_back,
        Err(wrong) => return unfit(&wrong),
    };
    let (shift, _) = match shifts::one(&project, shift_id) {
        Ok(found) => found,
        Err(e) => return record_error("finding a shift to mark", e),
    };
    if shift.archive.is_some() {
        return Answer::not_found();
    }
    if !shift.items.iter().any(|i| i.id == item) {
        return Answer::not_found();
    }
    let done = if take_back {
        shift_actions::take_back(&project, &shift, item)
    } else {
        shift_actions::mark(&project, &shift, item)
    };
    match done {
        Ok(()) => acted(if take_back { "takenBack" } else { "marked" }, shift_id),
        Err(e) => verb_error(&e),
    }
}

/// Delete a paused or finished shift after its name is typed.
pub(super) fn delete_shift(call: &Call, project_id: &str, shift_id: &str) -> Answer {
    if !call.by_person {
        return not_by_person();
    }
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    let parsed = match body_json(call.body) {
        Ok(Some(v)) => v,
        Ok(None) => return invalid_action(),
        Err(a) => return a,
    };
    let asked = match shift_actions::parse_delete(&parsed) {
        Ok(asked) => asked,
        Err(wrong) => return unfit(&wrong),
    };
    let (shift, _) = match shifts::one(&project, shift_id) {
        Ok(found) => found,
        Err(e) => return record_error("finding a shift to delete", e),
    };
    if shift.archive.is_some() {
        return Answer::not_found();
    }
    match shift_actions::delete(&project, &shift, &asked) {
        Ok(()) => acted("deleted", shift_id),
        Err(e) => verb_error(&e),
    }
}

pub(super) fn message(project_id: &str, shift_id: &str, body: &[u8]) -> Answer {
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
