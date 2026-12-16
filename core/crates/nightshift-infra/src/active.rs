//! The item being worked: the open item whose receipt the model wrote last since Start, else the
//! item the running span is charged to, else the first open one. A helper works the one item its
//! record names; its coordinator never takes an item a running helper holds, and while one runs, an
//! item the list gives to a worker waits for that worker.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use nightshift_domain::naming::{number, receipt_basename};
use nightshift_domain::punch::{items, ItemState};

use crate::helpers::held_items;
use crate::receipts;
use crate::records;
use crate::site::Site;
use crate::state_dir::is_plain_file;

fn modified(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// The receipt file an open item would be found at, as the pulse looks for it cheaply.
fn receipt_of(dir: &Path, label: &str, id: &str) -> Option<PathBuf> {
    if !id.is_empty() {
        if let Some(found) = receipts::find_id(dir, id) {
            return Some(found);
        }
    }
    let nn = number(label);
    if nn.is_empty() {
        return Some(dir.join(format!("{}.md", receipt_basename(label))));
    }
    let exact = format!("{nn}.md");
    let head = format!("{nn}-");
    let numbered = fs::read_dir(dir).is_ok_and(|entries| {
        entries.filter_map(Result::ok).any(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let md = Path::new(&name).extension().is_some_and(|x| x == "md");
            (name == exact || (name.starts_with(&head) && md)) && e.path().is_file()
        })
    });
    if !numbered {
        return None;
    }
    let by_label = dir.join(format!("{}.md", receipt_basename(label)));
    Some(if by_label.is_file() {
        by_label
    } else {
        dir.join(format!("{nn}.md"))
    })
}

/// When the current item started, from the `item-start` marker in `usage`, and the item the
/// `active` marker names; neither without the start marker.
fn item_start(usage: &Path) -> (Option<SystemTime>, String) {
    let reference = usage.join("item-start");
    if !is_plain_file(&reference) {
        return (None, String::new());
    }
    let active = usage.join("active");
    let active = if is_plain_file(&active) {
        records::first_line(&active).unwrap_or_default()
    } else {
        String::new()
    };
    (modified(&reference), active)
}

/// When an item's receipt was last written, if after `reference`.
fn receipt_touched(
    dir: &Path,
    label: &str,
    id: &str,
    reference: Option<SystemTime>,
) -> Option<SystemTime> {
    let file = receipt_of(dir, label, id).filter(|f| is_plain_file(f))?;
    modified(&file).filter(|when| reference.is_none_or(|r| *when > r))
}

/// The ids of the open items the list gives to a worker of their own.
fn given(punch: &str) -> Vec<String> {
    let plan = nightshift_domain::plan_records::plan("", punch, None);
    let all = plan.roles.worker.is_some();
    plan.items
        .into_iter()
        .filter(|i| all || i.roles.worker.is_some())
        .filter_map(|i| i.id)
        .collect()
}

/// The label of the item being worked, or `None` without a punch list.
#[must_use]
pub fn item(site: &Site) -> Option<String> {
    let punch = site.path("punch-list")?;
    if !punch.is_file() {
        return None;
    }
    let text = fs::read_to_string(&punch).unwrap_or_default();
    let open: Vec<_> = items(&text)
        .into_iter()
        .filter(|i| i.state == ItemState::Open)
        .collect();
    let named = std::env::var("NIGHTSHIFT_RUN").unwrap_or_default();
    if let Some(mine) = site.layout().helper_field(&named, "item") {
        return Some(
            open.iter()
                .find(|i| i.id == mine)
                .map_or_default(|i| i.label.clone()),
        );
    }
    let held = held_items(site, &named);
    let given = if held.is_empty() {
        Vec::new()
    } else {
        given(&text)
    };
    let dir = receipts::dir(site);
    let (reference, active) = item_start(&site.path("usage").unwrap_or_default());
    let (mut first, mut current, mut best): (
        Option<&str>,
        Option<&str>,
        Option<(&str, SystemTime)>,
    ) = (None, None, None);
    for item in &open {
        if !item.id.is_empty() && held.contains(&item.id) {
            continue;
        }
        if !given.contains(&item.id) {
            first.get_or_insert(&item.label);
        }
        if item.label == active {
            current = Some(&item.label);
        }
        let Some(when) = receipt_touched(&dir, &item.label, &item.id, reference) else {
            continue;
        };
        if best.is_none_or(|(_, b)| when > b) {
            best = Some((&item.label, when));
        }
    }
    Some(
        best.map(|(l, _)| l)
            .or(current)
            .or(first)
            .unwrap_or_default()
            .to_owned(),
    )
}
