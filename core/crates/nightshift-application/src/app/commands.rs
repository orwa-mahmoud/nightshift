//! The commands a run's hosts reported for an item, as the app shows them under its receipt, and
//! one command's output read from the session it ran in.

use std::path::Path;

use nightshift_domain::observed::{self, Discrepancy, Group};
use nightshift_domain::receipt_text::tracked_label;
use nightshift_infra::observed::Output;

use super::records::{in_folder, layout, RunError};
use super::runs;

/// What was observed for the item a receipt belongs to: its commands grouped, and the receipt's
/// claims they contradict. Nothing for a receipt that belongs to no item.
///
/// # Errors
/// The run or the receipt is not there, or cannot be read.
pub fn of_receipt(
    project: &Path,
    run_id: &str,
    receipt_id: &str,
) -> Result<(Vec<Group>, Vec<Discrepancy>), RunError> {
    let (link, markdown) = runs::receipt(project, run_id, receipt_id)?;
    let (run, helpers) = runs::one(project, run_id)?;
    // The receipt names its item where the runtime has marked it; else the punch list does.
    let listed = run
        .items
        .iter()
        .find(|i| link.item_id.as_deref() == Some(i.id.as_str()))
        .map(|i| format!("{}. {}", i.number, i.title));
    let Some(label) = tracked_label(&markdown).map(str::to_owned).or(listed) else {
        return Ok((Vec::new(), Vec::new()));
    };
    let table = layout()?;
    let events = in_folder(&table, &run.dir, "events")?;
    let mut seen = nightshift_infra::observed::in_folder(&events, &label);
    // A helper's run is the one item it was given, so all it ran belongs under that item.
    for helper in helpers
        .iter()
        .filter(|h| link.item_id.is_some() && h.item_id == link.item_id)
    {
        let events = in_folder(&table, &helper.dir, "events")?;
        seen.extend(nightshift_infra::observed::whole_folder(&events));
    }
    let groups = observed::groups(&seen);
    let found = observed::discrepancies(&markdown, &groups);
    Ok((groups, found))
}

/// Up to `limit` characters, from `offset`, of what the run's command `call` printed. `None` when
/// the output cannot be had: the session's transcript is gone or was never seen from this
/// computer, or it keeps no result for the call.
///
/// # Errors
/// The run is not there, or holds no command with that id.
pub fn output(
    project: &Path,
    run_id: &str,
    call: &str,
    offset: usize,
    limit: usize,
) -> Result<Option<Output>, RunError> {
    let (run, helpers) = runs::one(project, run_id)?;
    let table = layout()?;
    let folders = std::iter::once(&run)
        .chain(&helpers)
        .map(|r| in_folder(&table, &r.dir, "events"))
        .collect::<Result<Vec<_>, _>>()?;
    let session = folders
        .iter()
        .find_map(|events| nightshift_infra::observed::session_of(events, call))
        .ok_or(RunError::NotFound)?;
    Ok(
        nightshift_infra::observed::transcript_of(&session).and_then(|transcript| {
            nightshift_infra::observed::output(&transcript, call, offset, limit)
        }),
    )
}
