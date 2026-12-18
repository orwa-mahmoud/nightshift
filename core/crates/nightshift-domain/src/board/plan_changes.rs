//! How a plan changed: the items added, removed and edited between two versions of it, and moving
//! one item to another place.

use super::{json, plan_records, BTreeMap, ItemState, PlanItem, Value};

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

/// One part of the plan that changed: an item by its id, or, with none, the part above its items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanChange {
    pub kind: ChangeKind,
    pub item: Option<String>,
    pub title: String,
}

/// What the part above the items is called in a change.
pub const ABOVE_ITEMS: &str = "the plan above its items";

/// An item's key across two texts: its id, or its number while it has none.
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
                item: i.id.clone(),
                title: i.title.clone(),
            });
        }
    }
    for i in was.items.iter().filter(|i| !new.contains_key(&item_key(i))) {
        out.push(PlanChange {
            kind: ChangeKind::Removed,
            item: i.id.clone(),
            title: i.title.clone(),
        });
    }
    out
}

/// The plan with the open item `id`'s whole block moved to place `to` among the open items, from
/// 0; every other item, closed ones included, keeps its place, and every line of every block,
/// ids, `After` lines, assignments and links, stays as written. The blank lines between items
/// stay where they were.
///
/// # Errors
/// No open item `id`, or a place past the open items.
pub fn move_item(plan: &str, id: &str, to: usize) -> Result<String, String> {
    let lines: Vec<&str> = plan.split_inclusive('\n').collect();
    let bare = |l: &str| l.trim_end_matches(['\n', '\r']).to_owned();
    let head = lines
        .iter()
        .position(|l| {
            bare(l)
                .strip_prefix("## Items")
                .is_some_and(|t| t.trim().is_empty())
        })
        .ok_or_else(|| "the plan has no ## Items section".to_owned())?;
    let end = lines[head + 1..]
        .iter()
        .position(|l| l.starts_with("## "))
        .map_or(lines.len(), |p| head + 1 + p);
    let starts: Vec<usize> = (head + 1..end)
        .filter(|&i| crate::punch::box_state(&bare(lines[i])).is_some())
        .collect();
    let Some(&first) = starts.first() else {
        return Err(format!("the plan has no item {id}"));
    };
    // Each block without its trailing blank lines, and the blank lines after it, which stay put.
    let mut blocks: Vec<(String, String)> = Vec::new();
    for (k, &from) in starts.iter().enumerate() {
        let until = starts.get(k + 1).copied().unwrap_or(end);
        let mut body = until;
        while body > from + 1 && lines[body - 1].trim().is_empty() {
            body -= 1;
        }
        blocks.push((lines[from..body].concat(), lines[body..until].concat()));
    }
    let open: Vec<usize> = blocks
        .iter()
        .enumerate()
        .filter(|(_, (b, _))| {
            crate::punch::box_state(&bare(b.lines().next().unwrap_or(""))) == Some(ItemState::Open)
        })
        .map(|(i, _)| i)
        .collect();
    let moving = open
        .iter()
        .copied()
        .find(|&i| crate::punch::item_id(blocks[i].0.lines().next().unwrap_or("")) == id)
        .ok_or_else(|| format!("the plan has no open item {id}"))?;
    if to >= open.len() {
        return Err(format!(
            "the plan has {} open items; place {to} is past them",
            open.len()
        ));
    }
    let mut order: Vec<usize> = open.iter().copied().filter(|&i| i != moving).collect();
    order.insert(to, moving);
    let mut out: String = lines[..first].concat();
    let mut next_open = order.into_iter();
    for (i, (block, gap)) in blocks.iter().enumerate() {
        let taken = if open.contains(&i) {
            next_open.next().map_or(block, |o| &blocks[o].0)
        } else {
            block
        };
        out.push_str(taken);
        if !taken.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(gap);
    }
    out.push_str(&lines[end..].concat());
    Ok(out)
}

impl PlanChange {
    /// As the contract's `PlanChange` shapes it.
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({ "kind": self.kind.key(), "itemId": self.item, "title": self.title })
    }
}
