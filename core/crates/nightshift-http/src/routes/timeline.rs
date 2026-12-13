//! One shift's timeline.

use serde_json::{json, Value};

use nightshift_application::app::contract::status;
use nightshift_application::app::timeline;
use nightshift_domain::run_timeline::Moment;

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
        Ok((id, moments, decisions)) => Answer::json(
            status("ok"),
            &json!({
                "projectId": project_id,
                "runId": id,
                "events": moments.iter().map(moment_json).collect::<Vec<_>>(),
                "decisions": { "parked": decisions.parked, "answered": decisions.answered },
            }),
        ),
        Err(e) => run_error("reading a timeline", e),
    }
}
