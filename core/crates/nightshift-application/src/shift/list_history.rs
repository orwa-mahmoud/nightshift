//! The history of the punch list during a shift: the list is compared with the view last recorded,
//! every change is named in one shift-log line, and the list as it is now becomes the record.
//! Nothing is refused; the owner reads how the list moved and judges it.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::io;
use std::path::Path;

use nightshift_domain::layout::SHIFTS_FOLDER;
use nightshift_domain::punch::{list_changes, list_view};

use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::shift::shift_log;
use crate::system::write;

/// Make `view` the record at `seen`.
fn record(seen: &Path, view: &[String]) -> io::Result<()> {
    if let Some(dir) = seen.parent() {
        fs::create_dir_all(dir)?;
    }
    write::replace(seen, &view.iter().fold(String::new(), |o, l| o + l + "\n"))
}

/// Record the list as it is now, once Nightshift itself wrote its paths another way: that is no
/// change of what the list asks for. A list no view was recorded of stays so.
pub fn settle(site: &Site) {
    let Some(seen) = site.path("list-seen").filter(|p| is_plain_file(p)) else {
        return;
    };
    let kept = site
        .path("punch-list")
        .map(|list| crate::shift::punch_file::read(&list))
        .transpose()
        .and_then(|text| text.map_or(Ok(()), |text| record(&seen, &list_view(&text))));
    if let Err(e) = kept {
        eprintln!("ns: {} was not written: {e}", seen.display());
    }
}

/// Let `write` write the paths in the record `rel`, named from the records folder, another way, and
/// answer whether it changed it. When that is the punch list of a shift whose list is followed,
/// what else changed in it is told first, and its paths written another way are no change of what
/// it asks.
///
/// # Errors
/// What `write` answers.
pub fn rewriting_paths<E>(
    site: &Site,
    rel: &str,
    write: impl FnOnce() -> Result<bool, E>,
) -> Result<bool, E> {
    let shift = rel
        .strip_prefix(SHIFTS_FOLDER)
        .and_then(|below| below.strip_prefix('/')?.split_once('/'))
        .map(|(shift, _)| site.for_shift(shift))
        .filter(|shift| {
            let list = crate::shift::punch_file::list_of(&site.state().root().join(rel));
            shift.path("punch-list") == Some(list)
        })
        .filter(|shift| {
            shift
                .path("list-seen")
                .is_some_and(|seen| seen.holds_file())
        });
    let Some(shift) = shift else {
        return write();
    };
    let _ = note(&shift);
    let changed = write()?;
    if changed {
        settle(&shift);
    }
    Ok(changed)
}

/// Note how the list moved since the recorded view. Returns whether anything moved; with no view
/// recorded yet the list is recorded and nothing is logged.
#[must_use]
pub fn note(site: &Site) -> bool {
    let Some(seen) = site.path("list-seen") else {
        return false;
    };
    if seen.is_link() {
        return false;
    }
    let list = site.path("punch-list").filter(|p| is_plain_file(p));
    let Some(text) = list.and_then(|p| crate::shift::punch_file::read(&p).ok()) else {
        if !seen.holds_file() {
            return false;
        }
        if let Err(e) = fs::remove_file(&seen) {
            eprintln!("ns: {} was not removed: {e}", seen.display());
        }
        shift_log::note(site, "punch list changed: the punch list is gone");
        return true;
    };
    let now = list_view(&text);
    let before: Option<Vec<String>> = fs::read_to_string(&seen)
        .ok()
        .map(|t| t.lines().map(str::to_owned).collect());
    if let Err(e) = record(&seen, &now) {
        eprintln!("ns: {} was not written: {e}", seen.display());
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
            "contract" => Some("the contract changed".to_owned()),
            "added" | "removed" | "reworded" => Some(format!("{kind} \"{label}\"")),
            _ => None,
        })
        .collect();
    shift_log::note(site, &format!("punch list changed: {}", summary.join("; ")));
    true
}
