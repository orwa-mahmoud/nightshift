//! What an ended shift left for later: its open items, decisions and findings, and where each went.

use std::path::Path;

use nightshift_domain::carry;
use nightshift_domain::carry::{Kind as Carry, Reference};
use nightshift_domain::shift_records::ShiftItem;

use super::papers::RECEIPT_SUFFIX;
use super::{Role, Shift};
use crate::app::records::{in_folder, layout, relative, text, RecordError};

/// A record a filed shift left open, and where it went when the shift was filed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Carried {
    pub kind: Carry,
    pub reference: Reference,
    /// The item it was in the shift's list; `None` for a decision or a snag.
    pub item_id: Option<String>,
    /// The id of the draft, the decision or the snag it is now; `None` for a snag that is still a
    /// bullet of the project's log.
    pub record_id: Option<String>,
    /// Where it is now, relative to the project.
    pub path: String,
}

impl Carried {
    /// What the `reference` in the shift's record `file` says of a record of this `kind`.
    fn of(
        project: &Path,
        file: &Path,
        kind: Carry,
        reference: Reference,
    ) -> Result<Self, RecordError> {
        let path = referred_path(project, file, &reference);
        Ok(Self {
            kind,
            item_id: None,
            record_id: record_id(kind, &project.join(&path))?,
            path,
            reference,
        })
    }
}

/// The path, relative to the project, of what the `reference` in `file` links to.
fn referred_path(project: &Path, file: &Path, reference: &Reference) -> String {
    let folder = relative(project, file.parent().unwrap_or(project));
    // Resolving a link leaves out the `/` a full path opens with.
    let opening = &folder[..folder.len() - folder.trim_start_matches('/').len()];
    let target = reference.target.split('#').next().unwrap_or_default();
    format!(
        "{opening}{}",
        nightshift_domain::archive::resolve(&folder, target)
    )
}

/// The id of the carried record of this `kind` at `file`. A decision's own header can name another
/// than its file does; one that is no longer there keeps the id of its file.
fn record_id(kind: Carry, file: &Path) -> Result<Option<String>, RecordError> {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let by_name = || nightshift_domain::decision::file_id(&name);
    Ok(match kind {
        Carry::Item | Carry::Snag => by_name(),
        Carry::Decision => text(file)?
            .and_then(|record| nightshift_domain::plan_records::decision(&name, &record))
            .map(|decision| decision.id)
            .or_else(by_name),
    })
}

/// The work a filed shift left open, as the references it keeps say where each went; none for a
/// live shift.
///
/// # Errors
/// The shift's records cannot be read.
pub fn carried(project: &Path, shift: &Shift) -> Result<Vec<Carried>, RecordError> {
    if shift.archive.is_none() || shift.role != Role::Shift {
        return Ok(Vec::new());
    }
    let table = layout()?;
    let mut out = carried_items(
        project,
        &in_folder(&table, &shift.dir, "punch-list")?,
        shift,
    )?;
    let log = in_folder(&table, &shift.dir, "snag-log")?;
    for reference in references(&text(&log)?.unwrap_or_default()) {
        out.push(Carried::of(project, &log, Carry::Snag, reference)?);
    }
    for (key, kind) in [("snags", Carry::Snag), ("parked", Carry::Decision)] {
        let folder = in_folder(&table, &shift.dir, key)?;
        for name in crate::app::records::file_names(&folder, |n| n.ends_with(RECEIPT_SUFFIX))? {
            let file = folder.join(name);
            let left = text(&file)?.filter(|t| carry::is_reference(t));
            for reference in references(&left.unwrap_or_default()) {
                out.push(Carried::of(project, &file, kind, reference)?);
            }
        }
    }
    Ok(out)
}

/// The items of the filed `shift`, whose list is the file `list`, that became drafts.
fn carried_items(project: &Path, list: &Path, shift: &Shift) -> Result<Vec<Carried>, RecordError> {
    let moved = |item: &ShiftItem| Some((item.id.clone(), item.moved.clone()?));
    shift
        .items
        .iter()
        .filter_map(moved)
        .map(|(id, reference)| {
            Ok(Carried {
                item_id: Some(id),
                ..Carried::of(project, list, Carry::Item, reference)?
            })
        })
        .collect()
}

/// Every reference the record `text` holds, a line each.
fn references(text: &str) -> Vec<Reference> {
    text.lines().filter_map(carry::read_reference).collect()
}
