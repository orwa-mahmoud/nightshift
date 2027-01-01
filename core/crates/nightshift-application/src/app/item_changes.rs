//! How each item of a shift changed since the shift began, as its page reads it: every step the shift kept,
//! and the starting text against a later one where the steps between were not kept.

use std::path::Path;

use serde_json::{json, Value};

use nightshift_domain::item_history::{self, Change, Step};
use nightshift_domain::plan_edit::{self, ItemPart, Part};
use nightshift_domain::punch::{list_view, view_items, ViewItem};

use super::contract::value;
use super::records::{in_folder, layout, RecordError};
use super::shifts::{self, Role, Shift};
use crate::project::state_dir::is_plain_file;
use crate::shift::contract_history;
use crate::system::fs;

/// What a shift's records hold of its items' texts.
#[derive(Debug, Default)]
pub struct ItemTexts {
    start: Vec<String>,
    steps: Vec<Step>,
    now: Vec<ViewItem>,
}

/// The text of the record `key` of `shift`; empty for a shift that has none, or whose layout had no
/// place for it.
fn record(shift: &Shift, key: &str) -> Result<String, RecordError> {
    let Ok(file) = in_folder(layout()?, &shift.dir, key) else {
        return Ok(String::new());
    };
    if !is_plain_file(&file) {
        return Ok(String::new());
    }
    fs::read_to_string(&file)
        .map_err(|e| RecordError::Unreadable(format!("{}: {e}", file.display())))
}

impl ItemTexts {
    /// What the records of `shift` hold, with its list as it is now, `list`. An agent's own list is a
    /// part of its shift's, and has no history.
    ///
    /// # Errors
    /// A record cannot be read.
    pub fn of(shift: &Shift, list: &str) -> Result<Self, RecordError> {
        if shift.role != Role::Shift {
            return Ok(Self::default());
        }
        Ok(Self {
            start: record(shift, "list-start")?
                .lines()
                .map(str::to_owned)
                .collect(),
            steps: item_history::read(&record(shift, contract_history::RECORD)?),
            now: view_items(&list_view(list)),
        })
    }

    /// The changes of the item `id`, oldest first. `is_noted` says that the shift's log names a change
    /// of it: one the records hold nothing of is told as a change of nobody.
    #[must_use]
    pub fn changes(&self, id: &str, is_noted: bool) -> Vec<Change> {
        let Some(now) = self.now.iter().find(|item| item.key == id) else {
            return Vec::new();
        };
        let start = item_history::text_in(&self.start, id, &now.label);
        let mut changes = item_history::changes(&self.steps, id, start.as_deref(), &now.text);
        if changes.is_empty() && is_noted {
            changes.push(Change {
                made: None,
                before: now.text.clone(),
                after: now.text.clone(),
                places: None,
            });
        }
        changes
    }
}

fn change_json(change: &Change, own: &[String]) -> Value {
    let parts: Vec<Value> = plan_edit::changed_parts(&change.before, &change.after, own)
        .iter()
        .map(|changed| {
            let (part, name) = match &changed.part {
                ItemPart::Title => (value("ITEM_OWN_PARTS", "title"), None),
                ItemPart::Done => (value("ITEM_OWN_PARTS", "done"), None),
                ItemPart::Who => (value("ITEM_OWN_PARTS", "who"), None),
                ItemPart::Section(Part::Own(name)) => (value("ITEM_SECTIONS", "own"), Some(name)),
                ItemPart::Section(part) => (value("ITEM_SECTIONS", part.key()), None),
            };
            json!({ "part": part, "name": name, "before": changed.before, "after": changed.after })
        })
        .collect();
    json!({
        "by": change.made.as_ref().map(|(by, _)| by),
        "at": change.made.as_ref().map(|(_, at)| at),
        "places": change.places.map(|(from, to)| json!({ "from": from, "to": to })),
        "isSameText": change.before == change.after,
        "parts": parts,
    })
}

/// Every change of the item `id` of `shift`, the newest first. `is_noted` as for [`ItemTexts::changes`].
///
/// # Errors
/// A record cannot be read, or the shift has no such item.
pub fn whole(
    project: &Path,
    shift: &Shift,
    id: &str,
    is_noted: bool,
) -> Result<Value, RecordError> {
    if !shift.items.iter().any(|item| item.id == id) {
        return Err(RecordError::NotFound);
    }
    let list = shifts::punch_text(project, shift).ok_or(RecordError::NotFound)?;
    let own = shifts::item_parts(project, shift);
    let changes: Vec<Value> = ItemTexts::of(shift, &list)?
        .changes(id, is_noted)
        .iter()
        .rev()
        .map(|change| change_json(change, &own))
        .collect();
    Ok(json!({ "changes": changes }))
}
