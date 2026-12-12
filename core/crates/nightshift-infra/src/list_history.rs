//! The history of the punch list during a shift: the list is compared with the view last recorded,
//! every change is named in one shift-log line, and the list as it is now becomes the record.
//! Nothing is refused; the owner reads how the list moved and judges it.

use std::fs;

use nightshift_domain::punch::{list_changes, list_view};

use crate::site::Site;
use crate::state_dir::is_plain_file;
use crate::{shift_log, write};

fn log(site: &Site, line: &str) {
    if let Err(e) = shift_log::append(site, line) {
        eprintln!("ns: the shift log was not written: {e}");
    }
}

/// Note how the list moved since the recorded view. Returns whether anything moved; with no view
/// recorded yet the list is recorded and nothing is logged.
#[must_use]
pub fn note(site: &Site) -> bool {
    let Some(seen) = site.path("list-seen") else {
        return false;
    };
    if fs::symlink_metadata(&seen).is_ok_and(|m| m.file_type().is_symlink()) {
        return false;
    }
    let list = site.path("punch-list").filter(|p| is_plain_file(p));
    let Some(text) = list.and_then(|p| fs::read_to_string(p).ok()) else {
        if !seen.is_file() {
            return false;
        }
        if let Err(e) = fs::remove_file(&seen) {
            eprintln!("ns: {} was not removed: {e}", seen.display());
        }
        log(site, "punch list changed: the punch list is gone");
        return true;
    };
    let now = list_view(&text);
    let before: Option<Vec<String>> = fs::read_to_string(&seen)
        .ok()
        .map(|t| t.lines().map(str::to_owned).collect());
    let written = seen.parent().is_some_and(|d| fs::create_dir_all(d).is_ok())
        && write::replace(&seen, &now.iter().fold(String::new(), |o, l| o + l + "\n")).is_ok();
    if !written {
        return false;
    }
    let Some(before) = before else { return false };
    let changes = list_changes(&before, &now);
    if changes.is_empty() {
        return false;
    }
    let summary: Vec<String> = changes
        .iter()
        .filter_map(|(kind, label)| match kind.as_str() {
            "contract" => Some("the contract above ## Items changed".to_owned()),
            "added" | "removed" | "reworded" => Some(format!("{kind} \"{label}\"")),
            _ => None,
        })
        .collect();
    log(site, &format!("punch list changed: {}", summary.join("; ")));
    true
}
