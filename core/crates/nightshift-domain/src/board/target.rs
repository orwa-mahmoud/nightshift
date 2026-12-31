//! The part of the plan a proposal is about: one of its headings or its items, kept as the plan
//! calls it, so a proposal never points at a part the plan does not have.

use super::plan_changes::item_key;
use super::{plan_records, Change, PlanItem, Scope};
use crate::plan_edit;

/// What the plan has, as a refusal lists it.
fn offered(headings: &[String], items: &[PlanItem]) -> String {
    let listed = |names: Vec<String>| {
        if names.is_empty() {
            "none".to_owned()
        } else {
            names.join(", ")
        }
    };
    format!(
        "its headings: {}; its items: {}",
        listed(headings.to_vec()),
        listed(
            items
                .iter()
                .map(|i| format!("{} ({})", item_key(i), i.title))
                .collect()
        )
    )
}

/// The part of `plan` that `named` says: an item by its id or its number, or a heading in any case
/// and with or without its marks.
fn part_of(plan: &str, named: Option<&str>) -> Result<String, String> {
    let items = plan_records::plan("", plan, None).items;
    let mut headings = plan_edit::section_names(plan);
    headings.extend(plan_edit::own_names(plan));
    let Some(named) = named.map(str::trim) else {
        return Err(format!(
            "a proposal about a section names the heading or the item it changes; {}",
            offered(&headings, &items)
        ));
    };
    if let Some(item) = items.iter().find(|i| i.id.as_deref() == Some(named)) {
        return Ok(item_key(item));
    }
    let bare = named.trim_start_matches('#').trim();
    if let Some(heading) = headings
        .iter()
        .find(|h| h.to_lowercase() == bare.to_lowercase())
    {
        return Ok(heading.clone());
    }
    bare.parse::<u64>()
        .ok()
        .and_then(|number| plan_edit::called(&items, number))
        .map(item_key)
        .ok_or_else(|| {
            format!(
                "the plan has no heading or item {named}; {}",
                offered(&headings, &items)
            )
        })
}

impl Change {
    /// The change as it is made on `plan`: a proposal added about a part of the plan names that
    /// part as the plan calls it. Every other change stays as it is.
    ///
    /// # Errors
    /// A proposal about a section that names no part, or any that names one the plan does not have.
    pub fn on_plan(&self, plan: &str) -> Result<Self, String> {
        let Self::Add {
            title,
            text,
            scope,
            target,
        } = self
        else {
            return Ok(self.clone());
        };
        let target = if target.is_some() || *scope == Scope::Section {
            Some(part_of(plan, target.as_deref())?)
        } else {
            None
        };
        Ok(Self::Add {
            title: title.clone(),
            text: text.clone(),
            scope: *scope,
            target,
        })
    }
}
