//! The findings a project's snags leave open. Every change runs `ns snag`, so a snag keeps its form
//! whoever closes one.

use std::path::Path;

use crate::project::site::Site;
use crate::record::findings::{self, Found};
use crate::system::process::Processes;
use serde_json::Value;

use super::plans::{base, line, object, PlansError};
use super::shifts::{self, Shift};
use super::{contract, verbs};

/// An open finding with the id of its shift's page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub found: Found,
    pub shift_id: Option<String>,
    /// The file that holds it, relative to the project.
    pub path: String,
}

/// The project's open findings, the newest shift's first and the project's own last.
///
/// # Errors
/// The project's records cannot be read.
pub fn open(project: &Path) -> Result<Vec<Listed>, PlansError> {
    open_asking(project, &Processes::listed_once())
}

/// [`open`], with `processes` to answer for the shifts, as [`shifts::all_asking`] takes it.
///
/// # Errors
/// As [`open`].
pub fn open_asking(project: &Path, processes: &Processes) -> Result<Vec<Listed>, PlansError> {
    let found = newest_first(project)?;
    if found.is_empty() {
        return Ok(Vec::new());
    }
    Ok(listed(
        project,
        found,
        &shifts::all_asking(project, processes)?,
    ))
}

/// [`open`], for a caller that has read `shifts`, every shift of the project, already.
///
/// # Errors
/// As [`open`].
pub fn open_among(project: &Path, shifts: &[Shift]) -> Result<Vec<Listed>, PlansError> {
    Ok(listed(project, newest_first(project)?, shifts))
}

/// The open findings the project's logs hold, the newest shift's first and the project's own last.
fn newest_first(project: &Path) -> Result<Vec<Found>, PlansError> {
    let site = Site::open(project, None).map_err(|e| PlansError::Unreadable(format!("{e:?}")))?;
    let mut found = findings::open(&site).map_err(PlansError::Unreadable)?;
    // Shift names carry their day or come in the order they were made; the project's own has none.
    found.sort_by(|a, b| b.shift.cmp(&a.shift));
    Ok(found)
}

/// Each of `found` with its log's path and the id of its shift among `shifts`.
fn listed(project: &Path, found: Vec<Found>, shifts: &[Shift]) -> Vec<Listed> {
    found
        .into_iter()
        .map(|found| Listed {
            shift_id: shifts
                .iter()
                .find(|r| !found.shift.is_empty() && r.live_name == found.shift)
                .map(|r| r.id.clone()),
            path: super::records::relative(project, &found.file),
            found,
        })
        .collect()
}

/// Refuse an `id` no finding can have, in words that name the open ones.
fn check_id(project: &Path, id: &str) -> Result<(), PlansError> {
    if !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Ok(());
    }
    let site = Site::open(project, None).map_err(|e| PlansError::Unreadable(format!("{e:?}")))?;
    findings::named(&site, id)
        .map(drop)
        .map_err(|why| PlansError::Refused(Some(why)))
}

/// Close the finding `id` with the disposition a request names.
///
/// # Errors
/// The request is not one, no plugin, or the verb refused.
pub fn close(project: &Path, id: &str, body: &Value) -> Result<(), PlansError> {
    let fields = object(body, &["as", "note"])?;
    let disposition = line(fields.get("as").ok_or(PlansError::Invalid)?)?;
    if !contract::list("FINDING_DISPOSITIONS").contains(&disposition) {
        return Err(PlansError::Invalid);
    }
    check_id(project, id)?;
    let mut args = base("snag", project);
    args.extend(["close", id, "--as", &disposition].map(str::to_owned));
    if let Some(note) = fields.get("note").map(line).transpose()? {
        args.extend(["--note".to_owned(), note]);
    }
    verbs::run_accepted(project, &args, &[], |c| c == 0)?;
    Ok(())
}

/// Keep the finding `id` for later: the id of its draft, the same one when asked again.
///
/// # Errors
/// The id is no finding's, no plugin, or the verb refused.
pub fn to_draft(project: &Path, id: &str) -> Result<String, PlansError> {
    check_id(project, id)?;
    let mut args = base("snag", project);
    args.extend(["draft", id].map(str::to_owned));
    let said = verbs::run_accepted(project, &args, &[], |c| c == 0)?;
    said.lines()
        .find_map(|l| l.strip_prefix("ok draft ")?.split(' ').nth(1))
        .map(str::to_owned)
        .ok_or(PlansError::Refused(None))
}
