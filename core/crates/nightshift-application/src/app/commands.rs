//! The commands a shift's hosts reported for an item, as the app shows them under its receipt, and
//! one command's output read from the session it ran in.

use std::path::Path;

use nightshift_domain::observed::{self, Discrepancy, Group};
use nightshift_domain::receipt_text::tracked_label;
use nightshift_infra::observed::Output;
use nightshift_infra::site::Site;

use super::records::{in_folder, layout, RecordError};
use super::shifts;

/// What was observed for the item a receipt belongs to: its commands grouped, and the receipt's
/// claims they contradict. Nothing for a receipt that belongs to no item.
///
/// # Errors
/// The shift or the receipt is not there, or cannot be read.
pub fn of_receipt(
    project: &Path,
    shift_id: &str,
    receipt_id: &str,
) -> Result<(Vec<Group>, Vec<Discrepancy>), RecordError> {
    let (link, markdown) = shifts::receipt(project, shift_id, receipt_id)?;
    let (shift, agents) = shifts::one(project, shift_id)?;
    // The receipt names its item where the runtime has marked it; else the punch list does.
    let listed = shift
        .items
        .iter()
        .find(|i| link.item_id.as_deref() == Some(i.id.as_str()))
        .map(|i| format!("{}. {}", i.number, i.title));
    let Some(label) = tracked_label(&markdown).map(str::to_owned).or(listed) else {
        return Ok((Vec::new(), Vec::new()));
    };
    let table = layout()?;
    let events = in_folder(&table, &shift.dir, "events")?;
    let mut seen = nightshift_infra::observed::in_folder(&events, &label);
    // An agent's shift is the one item it was given, so all it ran belongs under that item.
    for agent in agents
        .iter()
        .filter(|h| link.item_id.is_some() && h.item_id == link.item_id)
    {
        let events = in_folder(&table, &agent.dir, "events")?;
        seen.extend(nightshift_infra::observed::whole_folder(&events));
    }
    let site =
        Site::open(project, None).map_err(|e| RecordError::Unreadable(format!("{e:?}")))?;
    let receipt = shifts::receipt_file(&shift.dir, receipt_id)?;
    let told = nightshift_infra::observed::beside(&site, &receipt, &markdown, &mut seen);
    let groups = observed::groups(&seen);
    let found = observed::discrepancies(&told, &groups);
    Ok((groups, found))
}

/// Up to `limit` characters, from `offset`, of what the shift's command `call` printed. `None` when
/// the output cannot be had: the session's transcript is gone or was never seen from this
/// computer, or it keeps no result for the call.
///
/// # Errors
/// The shift is not there, or holds no command with that id.
pub fn output(
    project: &Path,
    shift_id: &str,
    call: &str,
    offset: usize,
    limit: usize,
) -> Result<Option<Output>, RecordError> {
    let (shift, agents) = shifts::one(project, shift_id)?;
    let table = layout()?;
    let folders = std::iter::once(&shift)
        .chain(&agents)
        .map(|r| in_folder(&table, &r.dir, "events"))
        .collect::<Result<Vec<_>, _>>()?;
    let session = folders
        .iter()
        .find_map(|events| nightshift_infra::observed::session_of(events, call))
        .ok_or(RecordError::NotFound)?;
    Ok(
        nightshift_infra::observed::transcript_of(&session).and_then(|transcript| {
            nightshift_infra::observed::output(&transcript, call, offset, limit)
        }),
    )
}
