//! Who already works the shift, and whether it can be started again.

use std::time::Duration;

use crate::planning::starting::Held;
use crate::project::site::Site;
use crate::shift::deadline;
use crate::shift::fence;
use crate::shift::fence::Occupant;
use crate::shift::shift_records;
use nightshift_domain::naming::slug;
use nightshift_domain::punch::{shift_name, ItemState};

use super::find::not_finished;
use super::moving::start_lock;
use super::place::until;
use super::{first_line, warn, Run};

/// The background worker that works the shift already, by its process, when this Start asked for
/// one: it has nothing left to start. Refuses any other Start of a shift somebody works, and one of
/// a shift whose worker was told to stop and has not left yet, naming who it is.
pub(super) fn at_work(r: &Run) -> Result<Option<String>, u8> {
    let name = &r.name;
    let Some(by) = fence::occupant(&r.site) else {
        return Ok(None);
    };
    let paused = fence::site_paused(&r.site);
    if let (Occupant::Worker(pid), false, true) = (&by, paused, r.o.background) {
        return Ok(Some(pid.clone()));
    }
    let works = by.works(name);
    let what = match (&by, paused) {
        (Occupant::Worker(pid), true) if !r.site.is_live() => {
            format!("worker process {pid} has not left {name} yet")
        }
        (Occupant::Worker(pid), true) => {
            format!("worker process {pid} still works {name}, which was told to stop")
        }
        (_, true) => format!("session {works}: it was told to stop, and its turn goes on"),
        (_, false) => format!("session {works}"),
    };
    Err(crate::verbs::refuse(&what, Some(&by.gives_way(&r.site))))
}

/// What this Start asked of a shift whose worker goes on as it was started, each in words.
pub(super) fn not_applied(r: &Run) -> Vec<String> {
    let (o, site) = (r.o, &r.site);
    let mut out = Vec::new();
    let runs_on = shift_records::session_host(site);
    // The host's default connection is the one a worker started on none goes on with.
    let told = |id: &str| crate::crew::agents_config::told(&runs_on, id).unwrap_or_default();
    let connection = crate::crew::worker::connection(site, &runs_on).unwrap_or_default();
    let settings = first_line(&site.path("member-settings").unwrap_or_default());
    for (what, asked, has) in [
        ("host", &o.host, runs_on.clone()),
        ("connection", &o.connection, told(&connection)),
        ("model", &o.model, shift_records::launch_model(site)),
        ("effort", &o.effort, shift_records::launch_effort(site)),
        ("settings", &o.settings, settings),
    ] {
        let same = *asked == has || (what == "connection" && told(asked) == has);
        if !asked.is_empty() && !same {
            let has = if has.is_empty() {
                "what it was started with".to_owned()
            } else {
                has
            };
            out.push(format!(
                "{what} {asked} was not applied: the worker keeps {has}"
            ));
        }
    }
    if !o.extra.is_empty() {
        out.push(format!(
            "arguments {} were not applied: the worker keeps what it was started with",
            o.extra.join(" ")
        ));
    }
    out
}

/// Says that the length asked for changed nothing, and what does.
pub(super) fn length_kept(r: &Run) -> Result<(), u8> {
    let Some(at) = until(r.o)? else {
        return Ok(());
    };
    let now = deadline::in_force(&r.site);
    if now == Some(at) {
        return Ok(());
    }
    warn(&format!(
        "length the shift was not given the end {}: a worker is at work, and it {}",
        deadline::spoken(at),
        now.map_or_else(
            || "goes on without one".to_owned(),
            |now| format!("still ends at {}", deadline::spoken(now))
        )
    ));
    if now.is_some_and(|now| at > now) {
        println!(
            "repair move its end with ns extend --project \"{}\" --shift {} --until {at}",
            r.site.workspace().display(),
            r.name
        );
    } else {
        println!("repair {}", started_anew(r));
    }
    Ok(())
}

/// How a shift at work takes what only a Start gives.
pub(super) fn started_anew(r: &Run) -> String {
    format!(
        "pause it with ns stop-shift --project \"{}\" --shift {}, and start it this way once its worker has left",
        r.site.workspace().display(),
        r.name
    )
}

/// A shift whose items left are all stopped at their budget has nothing to work until its owner
/// opens one again.
fn something_to_do(shift: &str, list: &str) -> Result<(), u8> {
    let items = nightshift_domain::punch::items(list);
    let any_open = items
        .iter()
        .enumerate()
        .any(|(nth, i)| nightshift_domain::punch::item_is_open_work(list, nth, i));
    let any = |state: ItemState| items.iter().any(|i| i.state == state);
    if any_open || !any(ItemState::Stopped) {
        return Ok(());
    }
    Err(crate::verbs::refuse(
        &format!("shift {shift} has no open item: every one left is stopped at its budget"),
        Some("raise the Budget line of an item and change its box back to `- [ ]`, then run this again"),
    ))
}

/// How long Start waits for the worker of a paused shift to be gone, and how often it looks.
const LEAVES_WITHIN: Duration = Duration::from_secs(10);
const LOOKS_EVERY: Duration = Duration::from_millis(200);

/// Waits a short while for a worker that was told to stop, or has just ended the shift, to be gone.
/// One that stays longer is refused by [`at_work`].
fn let_leave(site: &Site) {
    let until = crate::system::clock::instant() + LEAVES_WITHIN;
    while crate::system::clock::instant() < until
        && fence::site_paused(site)
        && matches!(fence::occupant(site), Some(Occupant::Worker(_)))
    {
        crate::system::clock::sleep(LOOKS_EVERY);
    }
}

/// A shift that was started before: the key of its plan, its punch list, and its start lock.
pub(super) fn going_on(site: &Site, shift: &str) -> Result<(String, String, Held), u8> {
    let held = start_lock(&site.for_shift(shift))?;
    // Before the punch list is read: the worker may still write its last words there.
    let_leave(&site.for_shift(shift));
    not_finished(site, shift)?;
    let text = site
        .for_shift(shift)
        .path("punch-list")
        .and_then(|p| crate::shift::punch_file::read(&p).ok())
        .unwrap_or_default();
    something_to_do(shift, &text)?;
    // Found by its identity or its name: the shift's own title is the plan's key, or is no key.
    Ok((slug(&shift_name(&text)), text, held))
}
