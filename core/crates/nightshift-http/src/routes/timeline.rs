//! One shift's timeline.

use serde_json::{json, Value};

use nightshift_application::app::contract::{status, value};
use nightshift_application::app::runs::Role;
use nightshift_application::app::timeline::{self, Timeline};
use nightshift_domain::run_records::AgentRole;
use nightshift_domain::run_timeline::{format_at, Moment, Seat};
use nightshift_infra::judging::Told;
use nightshift_infra::review_steps;

use super::runs::{ready_project, run_error};
use crate::Answer;

/// A moment as the contract shapes it.
#[must_use]
pub fn moment_json(m: &Moment) -> Value {
    json!({
        "id": m.id,
        "kind": timeline::kind_word(m.kind),
        "at": m.at,
        "itemId": m.item_id,
        "decisionId": m.decision_id,
        "title": m.title,
        "role": m.role.map(|r| Role::Agent(r).word()),
        "lane": m.role.and_then(nightshift_domain::run_records::AgentRole::number),
        "failed": m.failed,
        "left": m.left.map(|w| value("LEAVE_REASONS", w.key())),
        "said": m.said,
    })
}

/// A stretch of work at one item as the contract shapes it.
fn seat_json(s: &Seat) -> Value {
    json!({
        "from": s.from,
        "to": s.to,
        "itemId": s.item_id,
        "role": s.role.map(|r| Role::Agent(r).word()),
        "lane": s.role.and_then(nightshift_domain::run_records::AgentRole::number),
        "host": s.host,
        "model": s.model,
        "subagent": s.subagent,
    })
}

/// A step of a competition: what was recorded, with its time, its item and, for a ballot, the Judge
/// that cast it.
fn step_json(t: &Told) -> Value {
    let judge = t.data.get("step").map(|s| &s["ballot"]["judge"]);
    let judge = judge.and_then(Value::as_u64);
    let role = judge
        .and_then(|n| u32::try_from(n).ok())
        .map(AgentRole::Judge);
    let mut out = t.data.clone();
    out.insert("id".into(), json!(t.id));
    out.insert("at".into(), json!(format_at(t.at, 0)));
    out.insert("itemId".into(), json!(t.item));
    out.insert("role".into(), json!(role.map(|r| Role::Agent(r).word())));
    out.insert("lane".into(), json!(judge));
    Value::Object(out)
}

/// A step of a review: what was recorded, with its time, its item and who did it, nobody named for
/// the Coordinator.
fn review_json(t: &review_steps::Told) -> Value {
    let mut out = t.data.clone();
    out.insert("kind".into(), json!(review_steps::STREAM));
    out.insert("id".into(), json!(t.id));
    out.insert("at".into(), json!(format_at(t.at, 0)));
    out.insert("itemId".into(), json!(t.item));
    out.insert("role".into(), json!(t.role.map(|r| Role::Agent(r).word())));
    out.insert("lane".into(), json!(t.role.and_then(AgentRole::number)));
    Value::Object(out)
}

/// What the shift recorded of its competitions and its reviews, oldest first.
fn records_json(t: &Timeline) -> Vec<Value> {
    let steps = t.steps.iter().map(|s| (s.at, step_json(s)));
    let reviews = t.reviews.iter().map(|s| (s.at, review_json(s)));
    let mut all: Vec<(i64, Value)> = steps.chain(reviews).collect();
    all.sort_by_key(|(at, _)| *at);
    all.into_iter().map(|(_, record)| record).collect()
}

/// The timeline of the shift `run_id` belongs to.
#[must_use]
pub fn answer(project_id: &str, run_id: &str) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    match timeline::counted(&project, run_id) {
        Ok(t) => Answer::json(
            status("ok"),
            &json!({
                "projectId": project_id,
                "runId": t.run_id,
                "events": t.moments.iter().map(moment_json).collect::<Vec<_>>(),
                "decisions": { "parked": t.decisions.parked, "answered": t.decisions.answered },
                "after": t.after.clone().into_iter().map(|(item, after)| (item, json!(after))).collect::<serde_json::Map<String, Value>>(),
                "seats": t.seats.iter().map(seat_json).collect::<Vec<_>>(),
                "records": records_json(&t),
            }),
        ),
        Err(e) => run_error("reading a timeline", e),
    }
}

#[cfg(test)]
mod tests {
    use super::{json, review_json, review_steps, step_json, AgentRole, Told};
    use nightshift_domain::review_step::Step;

    #[test]
    fn a_ballot_names_its_judge_and_every_step_its_item_and_time() {
        let told = |data: serde_json::Value| Told {
            id: "competition-aa11-00004-d89c705a".into(),
            at: 1_797_728_280,
            item: "aa11".into(),
            data: data.as_object().cloned().unwrap_or_default(),
        };
        let ballot = json!({ "kind": "ballot", "ballot": { "judge": 2, "choice": 1 } });
        assert_eq!(
            step_json(&told(json!({ "kind": "competition-step", "step": ballot }))),
            json!({
                "kind": "competition-step", "step": ballot, "itemId": "aa11",
                "id": "competition-aa11-00004-d89c705a", "at": "2026-12-20T00:58:00+00:00",
                "role": "judge", "lane": 2,
            })
        );
        let opened = step_json(&told(
            json!({ "kind": "competition", "candidates": [1, 2] }),
        ));
        assert_eq!(
            (&opened["role"], &opened["lane"]),
            (&json!(null), &json!(null))
        );
    }

    #[test]
    fn a_step_of_a_review_names_who_did_it_and_what_the_work_stood_at() {
        let told = |role, data: serde_json::Value| {
            review_json(&review_steps::Told {
                id: "review-aa11-00006-d89c705a".into(),
                at: 1_797_728_280,
                item: "aa11".into(),
                role,
                step: Step::AskedAgain,
                data: data.as_object().cloned().unwrap_or_default(),
            })
        };
        let data = json!({ "step": "askedAgain", "round": 2, "revisions": { "web": "c2" } });
        assert_eq!(
            told(Some(AgentRole::Review(2)), data),
            json!({
                "kind": "review", "step": "askedAgain", "round": 2, "revisions": { "web": "c2" },
                "id": "review-aa11-00006-d89c705a", "at": "2026-12-20T00:58:00+00:00",
                "itemId": "aa11", "role": "review", "lane": null,
            })
        );
        let merged = told(None, json!({ "step": "integrated" }));
        assert_eq!(
            (&merged["role"], &merged["lane"]),
            (&json!(null), &json!(null))
        );
    }
}
