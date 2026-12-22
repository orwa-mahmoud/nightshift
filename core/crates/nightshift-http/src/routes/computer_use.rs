//! What one shift uses of the computer, and what a whole project does.

use nightshift_application::app::computer_use;
use nightshift_application::app::contract::status;

use super::shifts::{ready_project, record_error};
use crate::Answer;

/// What the shift `shift_id` belongs to uses of the computer.
pub(super) fn answer(project_id: &str, shift_id: &str) -> Answer {
    let project = match ready_project(project_id) {
        Ok(project) => project,
        Err(answer) => return answer,
    };
    match computer_use::of(&project, shift_id) {
        Ok(used) => Answer::json(status("ok"), &used.json()),
        Err(e) => record_error("reading what a shift uses of the computer", e),
    }
}

/// What the shifts of the project use together, and each of them.
pub(super) fn project_answer(project_id: &str) -> Answer {
    let project = match ready_project(project_id) {
        Ok(project) => project,
        Err(answer) => return answer,
    };
    match computer_use::of_project(&project) {
        Ok(used) => Answer::json(status("ok"), &used.json()),
        Err(e) => record_error("reading what a project uses of the computer", e),
    }
}
