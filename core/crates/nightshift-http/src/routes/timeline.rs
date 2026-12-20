//! One shift's timeline.

use serde_json::{json, Value};

use nightshift_application::app::contract::{status, value};
use nightshift_application::app::runs::Role;
use nightshift_application::app::timeline;
use nightshift_domain::shift_timeline::{Moment, Seat};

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
        "lane": m.role.and_then(nightshift_domain::shift_records::AgentRole::number),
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
        "lane": s.role.and_then(nightshift_domain::shift_records::AgentRole::number),
        "host": s.host,
        "model": s.model,
        "subagent": s.subagent,
    })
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
                "after": t.after.into_iter().map(|(item, after)| (item, json!(after))).collect::<serde_json::Map<String, Value>>(),
                "seats": t.seats.iter().map(seat_json).collect::<Vec<_>>(),
            }),
        ),
        Err(e) => run_error("reading a timeline", e),
    }
}
