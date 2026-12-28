//! The architecture diagram's history: at each tick, the item's receipt links the diagram as it
//! stood after the item, copied beside the receipt whenever it changed.

use crate::system::fs;

use crate::checkout::work_target::policy_shift_id;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::receipt::receipt_files::{write_beside, write_block};
use crate::record::records;
use crate::shift::shift_records::receipts;

const PAGE: &str = "architecture.md";
const PICTURE: &str = "architecture.svg";

/// Whether the owner turned the architecture diagram on.
#[must_use]
pub fn enabled(site: &Site) -> bool {
    receipts(site, "evidence.architecture") == "on"
}

/// Whether the agent may draw its own picture where a drawn one does not explain the change.
#[must_use]
pub fn own_pictures(site: &Site) -> bool {
    receipts(site, "evidence.ownPictures") == "on"
}

/// Link the diagram as it stands after the ticked item, keeping a copy when it changed.
///
/// # Errors
/// The receipt's block could not be written.
pub fn tick(site: &Site, label: &str) -> std::io::Result<()> {
    if !enabled(site) {
        return Ok(());
    }
    let receipt = crate::receipt::receipts::path(site, label, None);
    if !is_plain_file(&receipt) {
        return Ok(());
    }
    let dir = crate::receipt::receipts::dir(site);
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
    let current = fs::read(&page)?;
    // The picture the page may show, drawn by the agent beside it.
    let picture = fs::read(dir.join(PICTURE)).ok();
    let kept = |name: &str| fs::read(dir.join(&last).join(name)).ok();
    let same =
        !last.is_empty() && kept(PAGE).as_ref() == Some(&current) && kept(PICTURE) == picture;
    if !same {
        let copied = picture
            .map_or(Ok(String::new()), |drawn| {
                write_beside(&receipt, PICTURE, &drawn)
            })
            .and_then(|_| write_beside(&receipt, PAGE, &current));
        match copied {
            Ok(folder) => {
                last = folder;
                let recorded = records::set(&state, "shift", &sid)
                    .and_then(|()| records::set(&state, "last", &last));
                if let Err(e) = recorded {
                    eprintln!("ns: the architecture state was not recorded: {e}");
                }
            }
            Err(e) => eprintln!(
                "ns: the diagram was not copied beside {}: {e}",
                receipt.display()
            ),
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

/// The line the gate adds to its reminder when the diagram is on.
#[must_use]
pub fn notice(site: &Site) -> String {
    if !enabled(site) {
        return String::new();
    }
    let own = if own_pictures(site) {
        " (when Mermaid does not show it clearly, draw your own architecture.svg beside it and show that first on the page)"
    } else {
        ""
    };
    format!(
        "after the commit and before the tick, write {}/architecture.md if it is not there or is empty, otherwise update it only if this item changed the structure{own}",
        site.name("receipts")
    )
}
