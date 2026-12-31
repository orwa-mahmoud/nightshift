//! The contract and the gates of a shift as its page reads them, with how each changed since the shift
//! began.

use std::path::Path;

use serde_json::{json, Value};

use nightshift_domain::contract_history::{Change, History};

use super::plan_edits::Words;
use super::records::{in_folder, layout, RecordError};
use super::shifts::{self, Shift};
use crate::shift::contract_history;

/// How the contract and the gates of `shift` changed; `None` for a shift that began before this was
/// kept.
fn history(shift: &Shift) -> Result<Option<History>, RecordError> {
    let table = layout()?;
    // A shift filed under an earlier layout has no place for the record, and so none.
    let Ok(file) = in_folder(table, &shift.dir, contract_history::RECORD) else {
        return Ok(None);
    };
    contract_history::of(&file)
        .map_err(|e| RecordError::Unreadable(format!("{}: {e}", file.display())))
}

fn change_json(change: &Change) -> Value {
    json!({ "by": change.by, "at": change.at, "before": change.before, "after": change.after })
}

/// How often each changed, and who changed it last and when; null for a shift that has no history.
///
/// # Errors
/// The history cannot be read.
pub fn summary(shift: &Shift) -> Result<Value, RecordError> {
    let part = |changes: &[Change]| {
        json!({
            "count": changes.len(),
            "last": changes.last().map(|last| json!({ "by": last.by, "at": last.at })),
        })
    };
    Ok(history(shift)?.map_or(
        Value::Null,
        |h| json!({ "contract": part(&h.contract), "gates": part(&h.gates) }),
    ))
}

/// The contract and the gates of `shift`, and every change of them, the newest first.
///
/// # Errors
/// The history cannot be read, or the shift has no list.
pub fn whole(project: &Path, shift: &Shift) -> Result<Value, RecordError> {
    let list = shifts::punch_text(project, shift).ok_or(RecordError::NotFound)?;
    let words = Words::of(&list);
    let all = |changes: &[Change]| changes.iter().rev().map(change_json).collect::<Value>();
    Ok(json!({
        "path": shift.punch_list,
        "opening": words.opening,
        "sections": words.sections,
        "gates": words.gates,
        "history": history(shift)?.map(|h| json!({ "contract": all(&h.contract), "gates": all(&h.gates) })),
    }))
}
