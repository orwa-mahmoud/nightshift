//! A project's shifts: the list, one shift, its receipts, images and diff, and the start, stop and
//! message actions.

mod changes;
mod files;
mod json;

use std::path::{Path, PathBuf};

use nightshift_application::app::contract::{
    number as contract_number, path_match, status, text, value,
};
use nightshift_application::app::item_changes::{self, ItemTexts};
use nightshift_application::app::shifts::{RecordError, Shift, Snags};
use nightshift_application::app::verbs::VerbError;
use nightshift_application::app::{
    commands, health, plan_agents, projects, shift_actions, shift_contract, shift_edits, shifts,
    verbs,
};
use nightshift_application::project::site::Site;
use nightshift_application::shift::list_history::{self, ItemFacts};
use nightshift_domain::calendar::utc_text;
use nightshift_domain::owner_request::{EXTEND, SET_RULE};
use nightshift_domain::shift_records::Sender;
use nightshift_domain::shift_review::{Check, Review};
use serde_json::{json, Value};

use super::{internal, item_state, no_copy, Call};
use crate::Answer;
use changes::{
    already_done, answer_change, branch_name, change, delete_shift, file, message, resume, start,
    stop, waiting_json, watch,
};
use files::{clip, diff, image, record_file};
use json::{
    agent_review_json, carried_json, check_json, history_json, item_competition_json, item_json,
    item_review_json, listed, observation_json, open_work, open_work_among, review_json, summary,
};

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

/// A receipt as the shift's answer tells it: its figures only when the file recorded them.
fn receipt_json(receipt: &nightshift_application::app::shifts::ReceiptLink) -> Value {
    let mut told = json!({
        "id": receipt.id,
        "itemId": receipt.item_id,
        "path": receipt.path,
        "kind": receipt.kind.word(),
    });
    if let Some(agent) = &receipt.figures.agent {
        told["agent"] = json!(agent);
    }
    if let Some(at) = receipt.figures.started_at {
        told["startedAt"] = json!(utc_text(at));
    }
    if let Some(at) = receipt.figures.ended_at {
        told["endedAt"] = json!(utc_text(at));
    }
    if let Some(seconds) = receipt.figures.working_seconds {
        told["workingSeconds"] = json!(seconds);
    }
    if let Some(item) = &receipt.figures.counted_with {
        told["countedWith"] = json!(item);
    }
    if let Some(tokens) = &receipt.figures.tokens {
        told["tokens"] = json!({
            "input": tokens.input,
            "cacheWrite": tokens.cache_write,
            "cacheRead": tokens.cache_read,
            "output": tokens.output,
            "reasoning": tokens.reasoning,
        });
    }
    told
}

/// The findings of a shift as its page reads them.
fn snags_json(snags: &Snags) -> Value {
    json!({
        "path": snags.path,
        "entries": snags.entries.iter().map(|e| json!({
            "id": e.id,
            "itemId": e.item,
            "text": e.text,
            "title": e.title,
            "evidence": e.evidence,
            "disposition": e.disposition,
            "day": e.day,
            "path": e.path,
        })).collect::<Vec<_>>(),
        "filed": snags.filed.as_ref().map(|(label, path)| json!({ "label": label, "path": path })),
    })
}

/// When each item of a live `shift` was created and last changed, by its id; none for a filed one.
fn item_facts(project: &Path, shift: &Shift) -> Vec<(String, ItemFacts)> {
    if shift.archive.is_some() {
        return Vec::new();
    }
    let Ok(site) = Site::open(project, Some(shift.live_name.clone())) else {
        return Vec::new();
    };
    let started = shifts::worked(shift)
        .ok()
        .and_then(|w| w.started)
        .map(utc_text);
    let ids: Vec<String> = shift.items.iter().map(|i| i.id.clone()).collect();
    list_history::facts(&site, &ids, started.as_deref())
}

fn detail(
    project: &Path,
    shift: &Shift,
    agents: &[Shift],
    checks: &[Check],
    review: &Review,
    attempts: &[shifts::ItemCompetition],
) -> Value {
    let agent_reviews = shifts::agent_reviews(project, shift).unwrap_or_default();
    let mut out = summary(project, shift);
    let sender = |s: Sender| {
        value(
            "MESSAGE_SENDERS",
            if s == Sender::Owner { "owner" } else { "agent" },
        )
    };
    let own_parts = shifts::item_parts(project, shift);
    let punch = shifts::punch_text(project, shift);
    let listed = punch
        .as_ref()
        .map(|text| nightshift_domain::plan_records::plan(&shift.live_name, text, None));
    let facts = item_facts(project, shift);
    // A history that cannot be read leaves the rest of the shift readable.
    let texts = ItemTexts::of(shift, punch.as_deref().unwrap_or_default()).unwrap_or_else(|e| {
        eprintln!(
            "ns ui: the history of the items of {} was not read: {e}",
            shift.live_name
        );
        ItemTexts::default()
    });
    let priorities = super::drafts::priorities(project);
    let items: Vec<Value> = shift
        .items
        .iter()
        .map(|i| {
            let written = listed.as_ref().and_then(|p| {
                p.items
                    .iter()
                    .find(|one| one.id.as_deref() == Some(i.id.as_str()))
            });
            let receipt = written.map_or("", |one| one.receipt.as_str());
            let said = written.map_or("", |one| one.priority.as_str());
            let priority =
                (!said.is_empty()).then(|| priorities.key_of(said).unwrap_or(said).to_owned());
            let revision = punch
                .as_ref()
                .and_then(|text| nightshift_domain::plan_edit::item_written(text, &i.id))
                .map_or_default(|part| nightshift_application::app::plan_edits::revision(&part));
            let form = super::plans::item_form_json(&i.body, receipt, &json!(priority), &revision);
            let fact = facts.iter().find(|(id, _)| id == &i.id).map(|(_, f)| f);
            let mut told = item_json(i, &own_parts, form, fact);
            let changes = texts.changes(&i.id, fact.is_some_and(|f| f.changed_later));
            if !changes.is_empty() {
                told["changes"] = json!(changes.len());
            }
            told
        })
        .collect();
    let more = json!({
        "items": items,
        "itemFields": nightshift_application::app::shift_edits::item_fields(project, &shift.dir),
        "receipts": shift.receipts.iter().map(receipt_json).collect::<Vec<_>>(),
        // A record that cannot be read leaves the shift readable: its items then show no review.
        "reviews": shifts::reviews(shift).unwrap_or_default().iter().map(item_review_json).collect::<Vec<_>>(),
        "agentReviews": agent_reviews.iter().map(agent_review_json).collect::<Vec<_>>(),
        "competitions": attempts.iter().map(item_competition_json).collect::<Vec<_>>(),
        "evidence": shift.evidence.iter().map(|e| json!({
            "id": e.id, "path": e.path, "kind": value("EVIDENCE_KINDS", if e.finding { "finding" } else { "file" }),
        })).collect::<Vec<_>>(),
        "snags": shift.snags.as_ref().map(snags_json),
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
    if let Some(punch) = shifts::punch_text(project, shift) {
        out["planned"] = super::plans::planned_json(project, &shift.live_name, &punch);
        out["reviewRounds"] = shifts::review_rounds(&agent_reviews, shift, &punch)
            .iter()
            .map(json::review_rounds_json)
            .collect();
    }
    if let Some(at) = shift_actions::deadline(project, shift) {
        out["deadline"] = json!(utc_text(at));
    }
    out["profile"] = shifts::held_profile(project, shift);
    // A history that cannot be read leaves the rest of the shift readable.
    out["contractChanges"] = shift_contract::summary(shift).unwrap_or_else(|e| {
        eprintln!(
            "ns ui: the history of the contract of {} was not read: {e}",
            shift.live_name
        );
        Value::Null
    });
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
    let mut read = shifts::one(&project, shift_id);
    if read
        .as_ref()
        .is_ok_and(|(shift, _)| note_list(&project, shift))
    {
        read = shifts::one(&project, shift_id);
    }
    match read.and_then(|(shift, agents)| page(&project, &shift, &agents)) {
        Ok(body) => Answer::json(status("ok"), &body),
        Err(e) => record_error("reading a shift", e),
    }
}

/// Note what changed in the punch list of a live `shift` since it was last noted; whether anything
/// did.
fn note_list(project: &Path, shift: &Shift) -> bool {
    if shift.archive.is_some() || shift.role != shifts::Role::Shift {
        return false;
    }
    shift_edits::note_shift(project, &shift.live_name).unwrap_or_else(|why| {
        eprintln!("ns ui: the punch list was not noted: {why}");
        false
    })
}

/// Everything the page of `shift` shows.
fn page(project: &Path, shift: &Shift, agents: &[Shift]) -> Result<Value, RecordError> {
    let undecided = shifts::undecided(project)?;
    let (checks, review) = shifts::insight(project, shift, agents, &undecided)?;
    // Attempts that cannot be read leave the shift readable: its items then show no candidates.
    let attempts = shifts::competitions(project, shift).unwrap_or_default();
    let mut body = detail(project, shift, agents, &checks, &review, &attempts);
    body["carried"] = shifts::carried(project, shift)?
        .iter()
        .map(carried_json)
        .collect();
    body["checking"] = shifts::checking(project, shift)?.unwrap_or(Value::Null);
    if let Some(history) = shifts::history(shift)? {
        body["history"] =
            history_json(&history, nightshift_application::system::clock::epoch_now());
    }
    body["waitingChanges"] = if shift.archive.is_none() {
        shift_actions::waiting_changes(project, &shift.live_name)
            .iter()
            .map(waiting_json)
            .collect()
    } else {
        json!([])
    };
    if let Some(branch) = shifts::branch(shift)? {
        body["branch"] = json!({
            "name": branch.name,
            "namedBy": value("BRANCH_NAMED_BY", branch.named_by.key()),
            "instruction": branch.instruction,
        });
    }
    if let Some(path) = &shift.punch_list {
        body["punchList"] = json!(path);
    }
    tell_running(&mut body, project, shift);
    if let Some(waits) = open_work_among(project, undecided).waits_of(project, shift) {
        body["waits"] = json!({ "decisions": waits.decisions, "findings": waits.findings });
    }
    Ok(body)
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

/// One review action on the receipt's item: a comment, an acceptance, or sending it back.
fn review(
    project_id: &str,
    shift_id: &str,
    receipt_id: &str,
    body: &[u8],
    by_person: bool,
) -> Answer {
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
    match shift_actions::review(&project, &shift.live_name, &item, &action, by_person) {
        Ok(warning) => match shifts::reviews(&shift) {
            Ok(all) => {
                let mut body = json!({ "review": all.iter().find(|r| r.item_id == item).map(item_review_json) });
                if let Some(w) = warning {
                    body["warning"] = json!(w);
                }
                Answer::json(status("ok"), &body)
            }
            Err(e) => record_error("reading a review", e),
        },
        Err(e) => verb_error(&e),
    }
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

fn receipt_of(outcome: &str, shift_id: &str) -> Value {
    json!({ "outcome": value("SHIFT_OUTCOMES", outcome), "shiftId": shift_id })
}

fn acted(outcome: &str, shift_id: &str) -> Answer {
    Answer::json(status("ok"), &receipt_of(outcome, shift_id))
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

/// The answer when `call` is a shift route; `None` when it is not one.
#[must_use]
pub fn route(call: &Call) -> Option<Answer> {
    let path = crate::path_of(call.url);
    if let Some(h) = path_match(value("SHIFT_PATHS", "shifts"), path) {
        return Some(match call.method {
            "GET" => list(&h[0]),
            "POST" => start(&h[0], call.body, call.by_person),
            _ => Answer::not_found(),
        });
    }
    match call.method {
        "GET" => read_route(call, path),
        "POST" => change_route(call, path),
        _ => None,
    }
}

/// What only the shift's own worktrees hold, before it is archived.
fn worktree_checks(project_id: &str, shift_id: &str) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    let shift = match shifts::one(&project, shift_id) {
        Ok((shift, _)) => shift,
        Err(e) => return record_error("finding a shift to archive", e),
    };
    match health::worktree_checks(&project, &shift) {
        Ok(checks) => Answer::json(status("ok"), &checks),
        Err(why) => internal("looking at a shift's worktrees", &why),
    }
}

/// What deleting the shift would take, and what would stay.
fn delete_preview(project_id: &str, shift_id: &str) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    let shift = match shifts::one(&project, shift_id) {
        Ok((shift, _)) => shift,
        Err(e) => return record_error("finding a shift to delete", e),
    };
    if shift.archive.is_some() {
        return Answer::not_found();
    }
    match shift_actions::preview(&project, &shift) {
        Ok(preview) => Answer::json(status("ok"), &shift_actions::preview_json(&preview)),
        Err(why) => refused(Some(&why)),
    }
}

/// The contract and the gates of a shift, with every change of them.
fn contract(project_id: &str, shift_id: &str) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    let read = shifts::one(&project, shift_id).and_then(|(shift, _)| {
        // What was changed by hand since the last look is noted first, so the history holds it.
        note_list(&project, &shift);
        shift_contract::whole(&project, &shift)
    });
    match read {
        Ok(whole) => Answer::json(status("ok"), &whole),
        Err(e) => record_error("reading a shift's contract", e),
    }
}

/// Every change of one item since the shift began.
fn item_changes_of(project_id: &str, shift_id: &str, item: &str) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    let read = shifts::one(&project, shift_id).and_then(|(shift, _)| {
        // What was changed by hand since the last look is noted first, so the history holds it.
        note_list(&project, &shift);
        let is_noted = item_facts(&project, &shift)
            .iter()
            .any(|(id, facts)| id == item && facts.changed_later);
        item_changes::whole(&project, &shift, item, is_noted)
    });
    match read {
        Ok(whole) => Answer::json(status("ok"), &whole),
        Err(e) => record_error("reading the changes of an item", e),
    }
}

/// Who each agent of a shift works as, by its own lines and what they fall back on.
fn who_works(project_id: &str, shift_id: &str) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    let shift = match shifts::one(&project, shift_id) {
        Ok((shift, _)) => shift,
        Err(e) => return record_error("finding a shift", e),
    };
    match plan_agents::of_shift(&project, &shift) {
        Ok(who) => Answer::json(status("ok"), &who),
        Err(e) => super::plans::failed("reading who a shift's agents work as", e),
    }
}

/// A clip or an image of a shift's evidence.
fn picture(project_id: &str, shift_id: &str, name: &str, range: Option<&str>) -> Answer {
    if shifts::clip_type(name).is_some() {
        clip(project_id, shift_id, name, range)
    } else {
        image(project_id, shift_id, name)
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
    if let Some(h) = at("contract") {
        return Some(contract(&h[0], &h[1]));
    }
    if let Some(h) = at("itemChanges") {
        return Some(item_changes_of(&h[0], &h[1], &h[2]));
    }
    if let Some(h) = at("agents") {
        return Some(who_works(&h[0], &h[1]));
    }
    if let Some(h) = at("worktreeChecks") {
        return Some(worktree_checks(&h[0], &h[1]));
    }
    if let Some(h) = at("deletePreview") {
        return Some(delete_preview(&h[0], &h[1]));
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
        return Some(picture(&h[0], &h[1], &h[2], call.range));
    }
    at("recordFile").map(|h| record_file(&h[0], &h[1]))
}

/// The answer when `call` changes a shift: a receipt's review, an item's chosen attempt, a stop,
/// its deadline, one of its rules, its watchman or a message; `None` when it is not one.
fn change_route(call: &Call, path: &str) -> Option<Answer> {
    let at = |key: &str| path_match(value("SHIFT_PATHS", key), path);
    if let Some(h) = at("receiptReview") {
        return Some(review(&h[0], &h[1], &h[2], call.body, call.by_person));
    }
    if let Some(h) = at("itemCompetition") {
        return Some(choose_candidate(&h[0], &h[1], &h[2], call.body));
    }
    if let Some(h) = at("itemAlreadyDone") {
        return Some(already_done(call, &h[0], &h[1], &h[2]));
    }
    if let Some(h) = at("deleteShift") {
        return Some(delete_shift(call, &h[0], &h[1]));
    }
    if let Some(h) = at("stop") {
        return Some(stop(&h[0], &h[1], call.body));
    }
    if let Some(h) = at("file") {
        return Some(file(&h[0], &h[1], call.body));
    }
    if let Some(h) = at("resume") {
        return Some(resume(&h[0], &h[1], call.body, call.by_person));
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
    if let Some(h) = at("shiftEdit") {
        return Some(edit_items(&h[0], &h[1], call.body));
    }
    if let Some(h) = at("shiftItemToPlan") {
        return Some(item_to_plan(&h[0], &h[1], call.body));
    }
    let h = at("message")?;
    Some(message(&h[0], &h[1], call.body))
}

/// One edit of a running or paused shift's items, contract, gates or agents; the answer is the shift as its page reads it.
fn edit_items(project_id: &str, shift_id: &str, body: &[u8]) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    let parsed = match body_json(body) {
        Ok(Some(v)) => v,
        Ok(None) => return invalid_action(),
        Err(a) => return a,
    };
    let (shift, _) = match shifts::one(&project, shift_id) {
        Ok(found) => found,
        Err(e) => return record_error("finding a shift to change", e),
    };
    let who = nightshift_application::app::shift_edits::who_of(&project, &shift.live_name);
    match nightshift_application::app::shift_edits::edit(&project, shift_id, &parsed, &who) {
        Ok(_) => one(project_id, shift_id),
        Err(e) => super::plans::failed("editing a shift's items", e),
    }
}

/// Moves one item of a running or paused shift to a draft, a waiting plan, or a new plan.
fn item_to_plan(project_id: &str, shift_id: &str, body: &[u8]) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    let parsed = match body_json(body) {
        Ok(Some(v)) => v,
        Ok(None) => return invalid_action(),
        Err(a) => return a,
    };
    let (shift, _) = match shifts::one(&project, shift_id) {
        Ok(found) => found,
        Err(e) => return record_error("finding a shift to change", e),
    };
    let who = nightshift_application::app::shift_edits::who_of(&project, &shift.live_name);
    match nightshift_application::app::shift_edits::send(&project, shift_id, &parsed, &who) {
        Ok(_) => one(project_id, shift_id),
        Err(e) => super::plans::failed("moving an item of a shift", e),
    }
}
