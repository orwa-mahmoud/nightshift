//! Marking an open item of a paused shift as already done, and taking that mark back, done by
//! `ns tick --already-done` and `--take-back`.

use std::path::Path;

use serde_json::Value;

use super::{args, object, Invalid};
use crate::app::shifts::Shift;
use crate::app::verbs;
use crate::app::verbs::VerbError;

/// Mark `item` of `shift` as already done by the owner.
///
/// # Errors
/// No plugin, or the verb refused.
pub fn mark(project: &Path, shift: &Shift, item: &str) -> Result<(), VerbError> {
    tick(project, shift, item, "--already-done")
}

/// Take back the owner's mark of `item` of `shift`.
///
/// # Errors
/// No plugin, or the verb refused.
pub fn take_back(project: &Path, shift: &Shift, item: &str) -> Result<(), VerbError> {
    tick(project, shift, item, "--take-back")
}

fn tick(project: &Path, shift: &Shift, item: &str, flag: &str) -> Result<(), VerbError> {
    let path = project.to_string_lossy();
    let a = args(&[
        "tick",
        "--project",
        &path,
        "--shift",
        &shift.live_name,
        flag,
        item,
    ]);
    verbs::run_accepted_on(&shift.live_name, project, &a, |c| c == 0).map(drop)
}

/// Whether the request takes the mark back.
///
/// # Errors
/// A field that cannot take its value.
pub fn parse_take_back(body: Option<&Value>) -> Result<bool, Invalid> {
    let Some(body) = body else {
        return Ok(false);
    };
    if body.is_null() {
        return Ok(false);
    }
    let fields = object(body, &["takeBack"])?;
    match fields.get("takeBack") {
        None => Ok(false),
        Some(Value::Bool(v)) => Ok(*v),
        _ => Err(Invalid("takeBack".into())),
    }
}
