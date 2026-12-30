//! One shift's timeline.

use serde_json::{json, Value};

use nightshift_application::app::contract::{status, value};
use nightshift_application::app::shifts::Role;
use nightshift_application::app::timeline::{self, AllowanceTold, Timeline};
use nightshift_application::crew::judging::Told;
use nightshift_application::crew::review_steps;
use nightshift_domain::allowance::{Availability, Observation};
use nightshift_domain::helpers::{Helper, Noticed};
use nightshift_domain::shift_records::AgentRole;
use nightshift_domain::shift_timeline::{format_at, Moment, Seat};

use super::shifts::{ready_project, record_error};
use crate::Answer;

/// A moment as the contract shapes it.
#[must_use]
pub fn moment_json(m: &Moment) -> Value {
    let mut out = json!({
        "id": m.id,
        "kind": timeline::kind_word(m.kind),
        "at": m.at,
        "itemId": m.item_id,
        "decisionId": m.decision_id,
        "title": m.title,
        "role": m.role.map(|r| Role::Agent(r).word()),
        "number": m.role.and_then(nightshift_domain::shift_records::AgentRole::number),
        "failed": m.failed,
        "left": m.left.map(|w| value("LEAVE_REASONS", w.key())),
        "said": m.said,
    });
    if let Some(w) = &m.went_to {
        out["wentTo"] = json!({
            "kind": w.kind,
            "id": w.id,
            "name": w.name,
        });
    }
    out
}

/// A stretch of work at one item as the contract shapes it.
fn seat_json(s: &Seat) -> Value {
    json!({
        "from": s.from,
        "to": s.to,
        "itemId": s.item_id,
        "role": s.role.map(|r| Role::Agent(r).word()),
        "number": s.role.and_then(nightshift_domain::shift_records::AgentRole::number),
        "host": s.host,
        "connection": s.connection,
        "model": s.model,
        "subagent": s.subagent,
        "character": s.character.as_ref().map(|c| json!({ "id": c.id, "name": c.name })),
    })
}

/// An agent that was noticed at work, as the contract shapes it.
fn helper_json(h: &Helper) -> Value {
    json!({
        "id": h.key,
        "from": h.from,
        "to": h.to,
        "ended": h.ended.map(|e| value("HELPER_ENDS", e.word())),
        "itemId": h.item,
        "host": h.host,
        "model": h.model,
        "name": h.name,
        "task": h.task,
        "subagent": h.noticed == Noticed::Subagent,
        "tokens": h.tokens,
        "agents": h.agents,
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
    out.insert("number".into(), json!(judge));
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
    out.insert("number".into(), json!(t.role.and_then(AgentRole::number)));
    Value::Object(out)
}

/// What a host said of an allowance as the contract shapes it. An account is the digest its record
/// holds; the session that spoke stays in the records, since the agent's role and item name it.
fn allowance_json(t: &AllowanceTold, seats: &[Seat]) -> Value {
    let Observation {
        at,
        source,
        reading,
        ..
    } = &t.said;
    let role = t.agent.as_ref().map(|(role, _)| *role);
    // The connection the agent was on when its host said it.
    let connection = seats
        .iter()
        .filter(|s| s.role == role && s.host == source.host && s.from <= *at)
        .filter(|s| t.agent.as_ref().is_none_or(|(_, item)| *item == s.item_id))
        .max_by_key(|s| s.from)
        .and_then(|s| s.connection.as_deref());
    let resets = reading.as_ref().and_then(|r| r.resets_at);
    let availability = reading
        .as_ref()
        .map_or(Availability::Unknown, |r| r.availability);
    json!({
        "id": t.id,
        "at": format_at(*at, 0),
        "itemId": t.agent.as_ref().map(|(_, item)| item),
        "role": role.map(|r| Role::Agent(r).word()),
        "number": role.and_then(AgentRole::number),
        "kind": value("RECORD_KINDS", "allowance"),
        "reading": {
            "host": source.host,
            "connection": connection,
            "account": source.account,
            "limit": reading.as_ref().map_or("", |r| r.limit.as_str()),
            "window": reading.as_ref().map(|r| r.window.word()),
            "remainingPercent": reading.as_ref().and_then(|r| r.remaining),
            "resetsAt": resets.map(|at| format_at(at, 0)),
            "availability": availability.word(),
        },
    })
}

/// Everything the shift recorded besides its moments, oldest first.
fn records_json(t: &Timeline) -> Vec<Value> {
    let steps = t.steps.iter().map(|s| (s.at, step_json(s)));
    let said = t
        .allowances
        .iter()
        .map(|a| (a.said.at, allowance_json(a, &t.seats)));
    let reviews = t.reviews.iter().map(|s| (s.at, review_json(s)));
    let mut all: Vec<(i64, Value)> = steps.chain(said).chain(reviews).collect();
    all.sort_by_key(|(at, _)| *at);
    all.into_iter().map(|(_, record)| record).collect()
}

/// A shift's timeline as the contract shapes it.
#[must_use]
pub fn timeline_json(project_id: &str, t: Timeline) -> Value {
    json!({
        "projectId": project_id,
        "shiftId": t.shift_id,
        "events": t.moments.iter().map(moment_json).collect::<Vec<_>>(),
        "decisions": { "parked": t.decisions.parked, "answered": t.decisions.answered },
        "records": records_json(&t),
        "seats": t.seats.iter().map(seat_json).collect::<Vec<_>>(),
        "helpers": t.helpers.iter().map(helper_json).collect::<Vec<_>>(),
        "after": t.after.into_iter().map(|(item, after)| (item, json!(after))).collect::<serde_json::Map<String, Value>>(),
    })
}

/// The timeline of the shift `shift_id` belongs to.
#[must_use]
pub fn answer(project_id: &str, shift_id: &str) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    match timeline::counted(&project, shift_id) {
        Ok(t) => Answer::json(status("ok"), &timeline_json(project_id, t)),
        Err(e) => record_error("reading a timeline", e),
    }
}

#[cfg(test)]
mod tests {
    use super::{json, moment_json, review_json, review_steps, step_json, AgentRole, Told};
    use nightshift_domain::list_note::WentTo;
    use nightshift_domain::review_step::Step;
    use nightshift_domain::shift_timeline::{Kind, Moment};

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
                "role": "judge", "number": 2,
            })
        );
        let opened = step_json(&told(
            json!({ "kind": "competition", "candidates": [1, 2] }),
        ));
        assert_eq!(
            (&opened["role"], &opened["number"]),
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
                "itemId": "aa11", "role": "reviewer", "number": null,
            })
        );
        let merged = told(None, json!({ "step": "integrated" }));
        assert_eq!(
            (&merged["role"], &merged["number"]),
            (&json!(null), &json!(null))
        );
    }

    fn moment(went_to: Option<WentTo>) -> Moment {
        Moment {
            id: "m1".into(),
            kind: Kind::ItemMoved,
            at: "2026-12-20T00:58:00+00:00".into(),
            item_id: Some("aa11".into()),
            decision_id: None,
            title: Some("Wire the lamp".into()),
            role: None,
            failed: false,
            left: None,
            said: Some("Sam".into()),
            went_to,
        }
    }

    #[test]
    fn a_moved_item_names_where_it_went_and_every_other_moment_leaves_that_out() {
        let moved = moment_json(&moment(Some(WentTo {
            kind: "plan".into(),
            id: "evening".into(),
            name: "Evening work".into(),
        })));
        assert_eq!(
            moved["wentTo"],
            json!({ "kind": "plan", "id": "evening", "name": "Evening work" })
        );
        let started = moment_json(&moment(None));
        assert!(started.get("wentTo").is_none(), "{started}");
    }
}
