//! A plan's proposal board: read it, and make one change from the board revision it names.

use serde_json::{json, Value};

use nightshift_application::app::board::BoardError;
use nightshift_application::app::contract::{error, path_match, status, value};

use super::{internal, Call};
use crate::{Answer, Shared};

fn refused(code: &str, mut body: Value) -> Answer {
    body["error"] = json!(value("BOARD_ERROR_CODES", code));
    let to = if code == "notAuthorized" {
        "forbidden"
    } else {
        "conflict"
    };
    Answer::json(status(to), &body)
}

fn failed(e: BoardError) -> Answer {
    match e {
        BoardError::Unknown(_) => Answer::error(status("notFound"), error("notFound"), None),
        BoardError::Invalid(why) => {
            Answer::error(status("badRequest"), error("invalidRequest"), Some(&why))
        }
        BoardError::Store(why) => internal("keeping a proposal board", &why),
        BoardError::Stale(board) => refused("boardChanged", json!({ "board": board })),
        BoardError::PlanChanged { board, plan } => refused(
            "planChanged",
            json!({ "board": board, "plan": { "revision": plan.revision, "text": plan.text } }),
        ),
        BoardError::ApprovalOutdated { board, changes } => refused(
            "approvalOutdated",
            json!({ "board": board, "changes": changes }),
        ),
        BoardError::NotAuthorized { board, reason } => {
            refused("notAuthorized", json!({ "board": board, "detail": reason }))
        }
    }
}

/// The board's route.
pub fn route(shared: &Shared, call: &Call) -> Option<Answer> {
    let holes = path_match(value("BOARD_PATHS", "board"), crate::path_of(call.url))?;
    let (project, plan) = (&holes[0], &holes[1]);
    let answered = match call.method {
        "GET" => shared.boards.detail(project, plan),
        "POST" => {
            let Ok(body) = serde_json::from_slice::<Value>(call.body) else {
                return Some(Answer::error(
                    status("badRequest"),
                    error("invalidRequest"),
                    Some("a board change is a JSON object"),
                ));
            };
            shared.boards.change(project, plan, &body, call.by_person)
        }
        _ => return None,
    };
    Some(answered.map_or_else(failed, |board| Answer::json(status("ok"), &board)))
}
