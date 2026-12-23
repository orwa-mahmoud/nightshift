//! How a plan changed: the items added, removed and edited between two versions of it, and moving
//! one item to another place.

use super::{json, plan_records, BTreeMap, ItemState, PlanItem, Value};
use crate::{line_ends, plan_edit};

/// How the plan changed between two of its texts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    Added,
    Removed,
    Edited,
}

impl ChangeKind {
    pub const ALL: [Self; 3] = [Self::Added, Self::Removed, Self::Edited];

    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Removed => "removed",
            Self::Edited => "edited",
        }
    }
}

/// One part of the plan that changed: an item by its id, or its place while it has none; with
/// neither, the part above its items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanChange {
    pub kind: ChangeKind,
    pub item: Option<String>,
    pub title: String,
}

/// What the part above the items is called in a change.
pub const ABOVE_ITEMS: &str = "the plan above its items";

/// An item's key across two texts: its id, or its place while it has none.
pub(super) fn item_key(i: &PlanItem) -> String {
    i.id.clone().unwrap_or_else(|| i.number.to_string())
}

pub(super) fn item_text(i: &PlanItem) -> (String, &'static str, Vec<&str>) {
    let mut body: Vec<&str> = i.body.iter().map(String::as_str).collect();
    while body.last().is_some_and(|l| l.trim().is_empty()) {
        body.pop();
    }
    (i.title.clone(), i.state.as_str(), body)
}

/// The items added, removed and edited from `before` to `after`, and the part above the items
/// when it changed.
#[must_use]
pub fn changes(before: &str, after: &str) -> Vec<PlanChange> {
    let (was, now) = (
        plan_records::plan("", before, None),
        plan_records::plan("", after, None),
    );
    let mut out = Vec::new();
    if was.contract.trim() != now.contract.trim() {
        out.push(PlanChange {
            kind: ChangeKind::Edited,
            item: None,
            title: ABOVE_ITEMS.to_owned(),
        });
    }
    let by_key = |items: &[PlanItem]| -> BTreeMap<String, PlanItem> {
        items.iter().map(|i| (item_key(i), i.clone())).collect()
    };
    let (old, new) = (by_key(&was.items), by_key(&now.items));
    for i in &now.items {
        let key = item_key(i);
        let kind = match old.get(&key) {
            None => Some(ChangeKind::Added),
            Some(o) if item_text(o) != item_text(i) => Some(ChangeKind::Edited),
            Some(_) => None,
        };
        if let Some(kind) = kind {
            out.push(PlanChange {
                kind,
                item: Some(key),
                title: i.title.clone(),
            });
        }
    }
    for i in was.items.iter().filter(|i| !new.contains_key(&item_key(i))) {
        out.push(PlanChange {
            kind: ChangeKind::Removed,
            item: Some(item_key(i)),
            title: i.title.clone(),
        });
    }
    out
}

/// The plan with the whole block of the open item `named`, by its id or its place while it has
/// none, moved to place `to` among the open items, from 0; every other item, closed ones included,
/// keeps its place. Every line of every block stays as written, save that an item called by its
/// place is called by its new one where others wait for it. What stands between items stays where
/// it was.
///
/// # Errors
/// No such open item, or a place past the open items.
pub fn move_item(plan: &str, named: &str, to: usize) -> Result<String, String> {
    let items = plan_records::plan("", plan, None).items;
    let open: Vec<usize> = (0..items.len())
        .filter(|&n| items[n].state == ItemState::Open)
        .collect();
    let moving = open
        .iter()
        .copied()
        .find(|&n| item_key(&items[n]) == named)
        .ok_or_else(|| format!("the plan has no open item {named}"))?;
    if to >= open.len() {
        return Err(format!(
            "the plan has {} open items; place {to} is past them",
            open.len()
        ));
    }
    let mut moved: Vec<usize> = open.iter().copied().filter(|&n| n != moving).collect();
    moved.insert(to, moving);
    let mut order: Vec<usize> = (0..items.len()).collect();
    for (&place, item) in open.iter().zip(moved) {
        order[place] = item;
    }
    let next = plan_edit::ordered(&plan.replace("\r\n", "\n"), &order);
    Ok(line_ends::kept(plan, &next))
}

impl PlanChange {
    /// As the contract's `PlanChange` shapes it.
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({ "kind": self.kind.key(), "itemId": self.item, "title": self.title })
    }
}
