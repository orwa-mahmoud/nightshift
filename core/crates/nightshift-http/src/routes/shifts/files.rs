//! The files of a shift the app shows: its pictures, its records and its changes.

use nightshift_application::app::contract::{status, value};
use nightshift_application::app::shifts;
use serde_json::{json, Value};

use super::{ready_project, record_error};
use crate::Answer;

/// A receipt image opened on its own runs no script and loads nothing.
const IMAGE_POLICY: &str = "default-src 'none'; style-src 'unsafe-inline'; img-src data:";

/// A record's file is sent as the text it is.
const RECORD_FILE_TYPE: &str = "text/plain; charset=utf-8";

pub(super) fn image(project_id: &str, shift_id: &str, path: &str) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    match shifts::image(&project, shift_id, path) {
        Ok((bytes, kind)) => Answer::bytes(status("ok"), kind, bytes)
            .with_header("content-security-policy", IMAGE_POLICY)
            .with_header("x-content-type-options", "nosniff")
            .with_header("cache-control", "no-cache"),
        Err(e) => record_error("reading a receipt image", e),
    }
}

/// A record opened as a file: its text, shown as text, running nothing and loading nothing.
pub(super) fn record_file(project_id: &str, path: &str) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    match nightshift_application::app::records::record_text(&project, path) {
        Ok(text) => Answer::bytes(status("ok"), RECORD_FILE_TYPE, text.into_bytes())
            .with_header("content-security-policy", IMAGE_POLICY)
            .with_header("x-content-type-options", "nosniff")
            .with_header("cache-control", "no-cache"),
        Err(e) => record_error("reading a record's file", e),
    }
}

pub(super) fn diff(project_id: &str, shift_id: &str) -> Answer {
    let project = match ready_project(project_id) {
        Ok(p) => p,
        Err(a) => return a,
    };
    match shifts::diff(&project, shift_id) {
        Ok(Ok(d)) => Answer::json(
            status("ok"),
            &json!({
                "diff": { "branch": d.branch, "base": d.base, "stat": d.stat, "patch": d.patch },
                "problem": null,
            }),
        ),
        Ok(Err(why)) => Answer::json(
            status("ok"),
            &json!({ "diff": null, "problem": no_diff_problem(project_id, shift_id, why) }),
        ),
        Err(e) => record_error("reading a shift's diff", e),
    }
}

/// Why a shift has no diff, for the screen to word; Git's own report goes to the log.
fn no_diff_problem(project_id: &str, shift_id: &str, why: shifts::NoDiff) -> Value {
    match why {
        shifts::NoDiff::NoBranch => json!({
            "kind": value("DIFF_PROBLEMS", "noBranch"), "branch": null, "folder": null,
        }),
        shifts::NoDiff::Unreadable {
            branch,
            folder,
            why,
        } => {
            eprintln!(
                "ns ui: reading the diff of shift {shift_id} in project {project_id} failed: git in {} on {branch}: {why}",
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
