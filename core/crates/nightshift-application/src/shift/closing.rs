//! The closing check: what an item must leave before it is ticked. While receipts are on, its
//! receipt must be there and hold text the worker wrote, not only the lines Nightshift writes into
//! it; while the architecture diagram is on too, the shift's `architecture.md` must be there and not
//! empty. Nothing else about either file is read: headings, wording and fields are the owner's
//! template's. A record that is there but cannot be read, or not as UTF-8, is not called missing,
//! as a receipt that cannot be read never holds the shift. `ns tick` refuses a tick on this answer.
//! Until quitting time, the clock-out gate holds a finished shift on it, and the watchman and
//! Cursor's own clock-out end a ticked shift only once it is empty. A shift held so goes on: its
//! owner's close of its session is recorded.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::fmt::Write as _;

use nightshift_domain::punch::{self, Item, ItemState};
use nightshift_domain::receipt_sessions::is_written;

use crate::project::site::Site;
use crate::receipt::architecture;
use crate::receipt::evidence;
use crate::receipt::receipts;
use crate::shift::punch_file;
use crate::shift::shift_records;

/// A record an item closes with that is not there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Missing {
    /// No receipt at `file`.
    Receipt { label: String, file: String },
    /// A receipt at `file` that holds nothing the worker wrote.
    ReceiptText { label: String, file: String },
    /// No architecture page at `file`.
    Diagram { file: String },
    /// An architecture page at `file` with nothing in it.
    DiagramText { file: String },
}

impl Missing {
    /// What the refusal is about: the item's receipt or the shift's diagram.
    #[must_use]
    pub fn topic(&self) -> &'static str {
        if self.is_receipt() {
            "receipt"
        } else {
            "diagram"
        }
    }

    /// Why the item may not close yet.
    #[must_use]
    pub fn reason(&self) -> String {
        match self {
            Self::Receipt { label, file } => format!("{label} has no receipt at {file}"),
            Self::ReceiptText { label, file } => {
                format!("the receipt of {label} at {file} holds nothing you wrote")
            }
            Self::Diagram { file } => {
                format!("receipts.evidence.architecture is on and {file} is not there")
            }
            Self::DiagramText { file } => {
                format!("receipts.evidence.architecture is on and {file} is empty")
            }
        }
    }

    /// What the worker writes so the item may close.
    #[must_use]
    pub fn repair(&self) -> String {
        match self {
            Self::Receipt { file, .. } => format!("write the item's receipt at {file}"),
            Self::ReceiptText { file, .. } => format!(
                "write the item's receipt in {file}; the lines Nightshift writes there do not count"
            ),
            Self::Diagram { file } | Self::DiagramText { file } => format!(
                "write the architecture diagram at {file}; the first item ticked writes it, whether or not it changed the structure"
            ),
        }
    }

    /// Whether it is the item's receipt that is missing or holds nothing the worker wrote.
    #[must_use]
    pub fn is_receipt(&self) -> bool {
        matches!(self, Self::Receipt { .. } | Self::ReceiptText { .. })
    }
}

/// What `item` lacks before it may be ticked, its receipt first; empty when it lacks nothing.
#[must_use]
pub fn missing(site: &Site, item: &Item) -> Vec<Missing> {
    if !shift_records::receipts_enabled(site) {
        return Vec::new();
    }
    let mut out: Vec<Missing> = receipt_missing(site, item).into_iter().collect();
    if architecture::enabled(site) {
        out.extend(diagram_missing(site));
    }
    out
}

/// Every ticked item of the shift's punch list with what it lacks, in list order; an item that
/// lacks nothing is left out, and so is every item when the list cannot be read.
#[must_use]
pub fn ticked_missing(site: &Site) -> Vec<(Item, Vec<Missing>)> {
    punch::items(&punch_file::text(site))
        .into_iter()
        .filter(|item| item.state == ItemState::Ticked)
        .map(|item| {
            let lacks = missing(site, &item);
            (item, lacks)
        })
        .filter(|(_, lacks)| !lacks.is_empty())
        .collect()
}

/// The done clock-out's hold: every ticked item's missing record, each reason with its repair
/// once, `None` when none is missing.
#[must_use]
pub fn hold(site: &Site) -> Option<String> {
    let missing = ticked_lacks(site)
        .iter()
        .fold(String::new(), |mut out, lack| {
            let _ = write!(out, " {}: {}.", lack.reason(), lack.repair());
            out
        });
    (!missing.is_empty()).then(|| {
        format!(
            "DO NOT STOP — every item is ticked, but a ticked item's closing records are missing.{missing} Write what is missing, then stop again."
        )
    })
}

/// What the done clock-out holds a shift with every box ticked for: its blocking evidence, else a
/// ticked item's closing records; `None` when nothing is missing.
fn done_hold(site: &Site) -> Option<String> {
    evidence::hold(site).or_else(|| hold(site))
}

/// Whether a shift with every box ticked lacks what the done clock-out holds it for.
#[must_use]
pub fn done_shift_held(site: &Site) -> bool {
    done_hold(site).is_some()
}

/// Whether the shift has no open box; not when its list cannot be read.
fn no_open_box(site: &Site) -> bool {
    site.path("punch-list")
        .is_some_and(|p| punch_file::count(&p, ' ') == Some(0))
}

/// Whether the shift has no open box and nothing holds its clock-out.
#[must_use]
pub fn shift_done(site: &Site) -> bool {
    no_open_box(site) && !done_shift_held(site)
}

/// What a session that takes over a shift is told when no box is open and something still holds the
/// shift: what is missing and where it goes. `None` while there is an item to work, or nothing to
/// write.
#[must_use]
pub fn left_to_write(site: &Site) -> Option<String> {
    no_open_box(site).then(|| done_hold(site)).flatten()
}

/// The shift-log line for a done shift that quitting time ends with closing records missing. It
/// names each one, as the morning page's interruptions show; `None` when none is missing.
#[must_use]
pub fn quitting_time_line(site: &Site) -> Option<String> {
    let missing: Vec<String> = ticked_lacks(site).iter().map(Missing::reason).collect();
    (!missing.is_empty()).then(|| {
        format!(
            "quitting time — the done shift ends with closing records missing: {}",
            missing.join("; ")
        )
    })
}

/// Every record the ticked items lack, each once, in list order; empty when none is missing.
fn ticked_lacks(site: &Site) -> Vec<Missing> {
    let mut out: Vec<Missing> = Vec::new();
    let lacks = ticked_missing(site)
        .into_iter()
        .flat_map(|(_, lacks)| lacks);
    for lack in lacks {
        // Every ticked item owes the one diagram: it is named once.
        if !out.contains(&lack) {
            out.push(lack);
        }
    }
    out
}

fn receipt_missing(site: &Site, item: &Item) -> Option<Missing> {
    let id = (!item.id.is_empty()).then_some(item.id.as_str());
    let base = receipts::base(site, &item.label, id);
    let path = receipts::dir(site).join(format!("{base}.md"));
    let label = item.label.clone();
    let file = format!("{}/{base}.md", site.name("receipts"));
    if !path.holds_file() {
        return Some(Missing::Receipt { label, file });
    }
    let bytes = fs::read(&path).ok()?;
    (!is_written(&String::from_utf8_lossy(&bytes))).then_some(Missing::ReceiptText { label, file })
}

fn diagram_missing(site: &Site) -> Option<Missing> {
    let page = site.path("architecture")?;
    let file = site.name("architecture");
    if !page.holds_file() {
        return Some(Missing::Diagram { file });
    }
    let bytes = fs::read(&page).ok()?;
    String::from_utf8_lossy(&bytes)
        .trim()
        .is_empty()
        .then_some(Missing::DiagramText { file })
}
