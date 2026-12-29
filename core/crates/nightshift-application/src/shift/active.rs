//! The item being worked: the open item whose receipt the model wrote last since Start, else the
//! item the running span is charged to, else the first open one. An agent works the one item its
//! record names; its coordinator never takes an item a running agent holds, and while one runs, an
//! item the list gives to a worker waits for that worker.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use nightshift_domain::naming::number;
use nightshift_domain::punch::items;

use crate::crew::agents::{self, held_items};
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::receipt::receipts;
use crate::record::records;

/// The receipt file an open item would be found at, as the pulse looks for it cheaply.
fn receipt_of(dir: &Path, label: &str, id: &str) -> Option<PathBuf> {
    if !id.is_empty() {
        if let Some(found) = receipts::find_id(dir, id) {
            return Some(found);
        }
    }
    let nn = number(label);
    if nn.is_empty() {
        return receipts::legacy_file(dir, label);
    }
    let exact = format!("{nn}.md");
    let head = format!("{nn}-");
    let numbered = fs::read_dir(dir).is_ok_and(|entries| {
        entries.filter_map(Result::ok).any(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let md = Path::new(&name).extension().is_some_and(|x| x == "md");
            (name == exact || (name.starts_with(&head) && md)) && e.path().holds_file()
        })
    });
    numbered
        .then(|| receipts::legacy_file(dir, label).unwrap_or_else(|| dir.join(format!("{nn}.md"))))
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
    (crate::system::fs::modified(&reference), active)
}

/// When somebody last wrote an item's receipt, if after `reference`. One that holds only what the
/// runtime writes says nothing of who works.
fn receipt_touched(
    dir: &Path,
    label: &str,
    id: &str,
    reference: Option<SystemTime>,
) -> Option<SystemTime> {
    let file = receipt_of(dir, label, id).filter(|f| is_plain_file(f))?;
    crate::system::fs::modified(&file)
        .filter(|when| reference.is_none_or(|r| *when > r))
        .filter(|_| receipts::is_written(&file))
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
    if !punch.holds_file() {
        return None;
    }
    let text = crate::shift::punch_file::read(&punch).unwrap_or_default();
    let open: Vec<_> = items(&text)
        .into_iter()
        .enumerate()
        .filter(|(nth, i)| nightshift_domain::punch::item_is_open_work(&text, *nth, i))
        .map(|(_, i)| i)
        .collect();
    let named = site.selected_shift().unwrap_or_default();
    if let Some(mine) = site.layout().agent_field(&named, "item") {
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

/// Whether the item `label`, as [`item`] gives it, was really taken up. An agent is at the one its
/// record names, and a Coordinator that works alone at the one it was told to start. One that hands
/// items out is charged for the first open item it may take, so there only what somebody wrote in
/// the item's receipt says that it took it up.
#[must_use]
pub fn is_taken_up(site: &Site, label: &str) -> bool {
    let shift = site.selected_shift().unwrap_or_default();
    site.layout().agent_field(&shift, "item").is_some()
        || agents::of(site, &shift).is_empty()
        || receipts::is_written(&receipts::path(site, label, None))
}

/// The ids of the items somebody is at now, in list order: each one an agent works, and the
/// Coordinator's own once it was taken up.
#[must_use]
pub fn at_work(site: &Site) -> Vec<String> {
    let shift = site.selected_shift().unwrap_or_default();
    let held = held_items(site, &shift);
    let own = item(site).filter(|label| !label.is_empty() && is_taken_up(site, label));
    items(&crate::shift::punch_file::text(site))
        .into_iter()
        .filter(|i| held.contains(&i.id) || own.as_ref() == Some(&i.label))
        .map(|i| {
            if i.id.is_empty() {
                number(&i.label)
            } else {
                i.id
            }
        })
        .collect()
}
