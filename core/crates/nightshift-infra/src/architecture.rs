//! The architecture diagram's history: at each tick, the item's receipt links the diagram as it
//! stood after the item, copied beside the receipt whenever it changed.

use std::fs;

use crate::receipt_files::write_block;
use crate::records;
use crate::shift_records::receipts;
use crate::site::Site;
use crate::state_dir::is_plain_file;
use crate::work_target::policy_shift_id;

/// Whether the owner turned the architecture diagram on.
#[must_use]
pub fn enabled(site: &Site) -> bool {
    receipts(site, "evidence.architecture") == "on"
}

/// Link the diagram as it stands after the ticked item, keeping a copy when it changed.
///
/// # Errors
/// The receipt's block could not be written.
pub fn tick(site: &Site, label: &str) -> std::io::Result<()> {
    if !enabled(site) {
        return Ok(());
    }
    let receipt = crate::receipts::path(site, label, None);
    if !is_plain_file(&receipt) {
        return Ok(());
    }
    let dir = crate::receipts::dir(site);
    let (Some(page), Some(state)) = (site.path("architecture"), site.path("architecture-state"))
    else {
        return Ok(());
    };
    let sid = policy_shift_id(site).unwrap_or_default();
    let mut last = if records::field(&state, "shift").unwrap_or_default() == sid {
        records::field(&state, "last").unwrap_or_default()
    } else {
        String::new()
    };
    if !is_plain_file(&page) {
        return Ok(());
    }
    let base = receipt
        .file_stem()
        .map_or_default(|s| s.to_string_lossy().into_owned());
    let current = fs::read(&page)?;
    let same = !last.is_empty()
        && fs::read(dir.join(&last).join("architecture.md")).is_ok_and(|kept| kept == current);
    if !same {
        let folder = dir.join(&base);
        let linked = fs::symlink_metadata(&folder).is_ok_and(|m| m.file_type().is_symlink());
        if !linked
            && fs::create_dir_all(&folder).is_ok()
            && fs::write(folder.join("architecture.md"), &current).is_ok()
        {
            last.clone_from(&base);
            let recorded = records::set(&state, "shift", &sid)
                .and_then(|()| records::set(&state, "last", &last));
            if let Err(e) = recorded {
                eprintln!("ns: the architecture state was not recorded: {e}");
            }
        }
    }
    let body = if last.is_empty() {
        "**Architecture after this item:** unavailable — the diagram could not be copied\n"
            .to_owned()
    } else {
        format!("**Architecture after this item:** [architecture.md](./{last}/architecture.md)\n")
    };
    write_block(&receipt, "architecture", &body)
}

/// Every ticked item whose receipt says it updated the diagram, with what changed.
#[must_use]
pub fn changes(site: &Site) -> Vec<(String, String)> {
    let Some(punch) = site
        .path("punch-list")
        .and_then(|p| fs::read_to_string(p).ok())
    else {
        return Vec::new();
    };
    let dir = crate::receipts::dir(site);
    nightshift_domain::punch::items(&punch)
        .into_iter()
        .filter(|i| i.state.as_str() == "ticked")
        .filter_map(|i| {
            let id = (!i.id.is_empty()).then_some(i.id.as_str());
            let f = dir.join(format!("{}.md", crate::receipts::base(site, &i.label, id)));
            let text = fs::read_to_string(f).ok()?;
            let what = text.lines().find_map(|l| {
                let l = l.strip_suffix('\r').unwrap_or(l);
                l.trim_start_matches(|c: char| c == '-' || c == '*' || c.is_whitespace())
                    .strip_prefix("Diagram: updated — ")
                    .map(str::to_owned)
            })?;
            Some((i.label, what))
        })
        .collect()
}

/// The line the gate adds to its reminder when the diagram is on.
#[must_use]
pub fn notice(site: &Site) -> String {
    if !enabled(site) {
        return String::new();
    }
    format!(
        "after the commit and before the tick, write {}/architecture.md if it is not there or is empty, otherwise update it only if this item changed the structure, then write `Diagram: updated — <what changed>` or `Diagram: unchanged — <why>` in the receipt",
        site.name("receipts")
    )
}
