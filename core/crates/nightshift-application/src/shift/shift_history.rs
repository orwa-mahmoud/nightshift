//! Where a shift stands between its sessions: whether work is left when it stops, the pause that
//! opens then, the first tool call that ends it, and the history both leave in the usage records
//! and the event log. A shift with work left is paused and its folder stays as it is; one with
//! none is finished.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::io;
use std::path::Path;

use nightshift_domain::events::Kind;
use nightshift_domain::layout::{MARKS_FILE, PAUSES_FILE, RESUMES_FILE};
use nightshift_domain::policy::ShiftPolicy;
use nightshift_domain::punch;
use nightshift_domain::shift_history::{History, PauseWhy, Stretch};
use nightshift_domain::shift_records::{self, Markers, ShiftState};

use crate::host::usage;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::receipt::evidence::{self, Lacking};
use crate::record::records;
use crate::shift::events;

/// Whether an item of the shift is open or halted by its budget; `None` when it has no list to say
/// so, and for an agent, which reads its shift's.
#[must_use]
pub fn unfinished(site: &Site) -> Option<bool> {
    if site.parent_shift().is_some() {
        return None;
    }
    let list = site.path("punch-list").filter(|p| p.holds_file())?;
    // A list that cannot be read is not a finished one.
    let Ok(text) = crate::shift::punch_file::read(&list) else {
        return Some(true);
    };
    shift_records::work_left(&shift_records::items(Some(&text)))
}

/// The shift's state from its markers and its list.
#[must_use]
pub fn state(site: &Site) -> ShiftState {
    let plain = |key: &str| site.path(key).is_some_and(|p| is_plain_file(&p));
    let markers = Markers {
        stop: plain("stop"),
        ended: plain("ended"),
        armed: site.path("armed").is_some_and(|p| p.holds_file()),
    };
    shift_records::shift_state(markers, false, unfinished(site))
}

/// Whether the shift's work is done, its session clocked out or not: every item is ticked, and the
/// evidence its owner asked for is there.
#[must_use]
pub fn done(site: &Site) -> bool {
    state(site) == ShiftState::Ended
        || (unfinished(site) == Some(false) && evidence::hold(site).is_none())
}

/// Whether the shift is finished as a person reads it: it is armed no more and every item is
/// ticked, whether or not anybody ended it. What evidence it lacks is [`lacking_evidence`].
#[must_use]
pub fn finished(site: &Site) -> bool {
    match state(site) {
        ShiftState::Armed => false,
        ShiftState::Ended => true,
        ShiftState::Stopped | ShiftState::NotArmed => unfinished(site) == Some(false),
    }
}

/// The items of a finished shift whose evidence its owner asked for and is not there; none for a
/// shift that still has work, and for an agent.
#[must_use]
pub fn lacking_evidence(site: &Site) -> Vec<Lacking> {
    if unfinished(site) == Some(false) && finished(site) {
        evidence::lacking(site)
    } else {
        Vec::new()
    }
}

/// Whether the shift left its work with items still to do: it can be resumed, and nothing of it
/// is filed until its owner files it for good.
#[must_use]
pub fn paused(site: &Site) -> bool {
    state(site) == ShiftState::Stopped && unfinished(site) == Some(true)
}

/// Why a shift that ends now leaves its work, and what the owner said: its stop-work order says
/// so, and without one every item left is halted by its budget.
fn why(site: &Site) -> (PauseWhy, String) {
    let Some(order) = site.path("stop").filter(|p| is_plain_file(p)) else {
        return (PauseWhy::Budget, String::new());
    };
    let line = records::first_line(&order).unwrap_or_default();
    let said = line.rsplit_once(" · ").map_or(line.as_str(), |(s, _)| s);
    match said.trim() {
        "deadline" => (PauseWhy::Deadline, String::new()),
        "stalled" => (PauseWhy::Stalled, String::new()),
        said => (PauseWhy::Owner, said.to_owned()),
    }
}

/// The last pause recorded, when nothing has worked since it.
fn open_pause(site: &Site) -> Option<PauseWhy> {
    let dir = usage::dir(site).filter(|_| usage::pause_stands(site))?;
    let text = fs::read_to_string(dir.join(PAUSES_FILE)).ok()?;
    PauseWhy::parse(text.lines().last()?.split('\t').nth(1)?)
}

/// Whether the shift is paused and nothing has worked on it since.
#[must_use]
pub fn is_open(site: &Site) -> bool {
    open_pause(site).is_some()
}

/// The shift leaves its work at `at`. One that is already paused stays paused since it first
/// stopped, whoever stops it again. Returns whether a pause began.
///
/// # Errors
/// The pause could not be recorded.
pub fn pause(site: &Site, why: PauseWhy, said: &str, at: i64) -> io::Result<bool> {
    if is_open(site) {
        return Ok(false);
    }
    let said = said.replace(['\t', '\r', '\n'], " ");
    let said = if said == crate::shift::control::STOPPED_BY_OWNER {
        ""
    } else {
        said.trim()
    };
    let line = if said.is_empty() {
        why.reason().to_owned()
    } else {
        format!("{}\t{said}", why.reason())
    };
    usage::open_pause(site, &line, at)?;
    let kind = if why == PauseWhy::Owner {
        Kind::OwnerStop
    } else {
        Kind::Paused
    };
    let reason = if said.is_empty() {
        why.reason().to_owned()
    } else {
        format!("{}: {said}", why.reason())
    };
    events::record_at(
        site,
        &events::writer("runtime"),
        events::note(kind, "", "", &reason),
        at,
    );
    Ok(true)
}

/// How long after work was last seen the records of that same work may still be written, in seconds.
const SETTLES: i64 = 60;

/// The first moment after the work that ended at `from` was written down: a pause that began earlier
/// would end with those records.
fn settled(site: &Site, from: i64) -> i64 {
    usage::recorded_moments(site)
        .filter(|at| (from..from + SETTLES).contains(at))
        .max()
        .unwrap_or(from)
        + 1
}

/// The session on the shift is gone, and the last sign of its work was at `last`: what passes until
/// something works again is a pause in the shift's readings. One that stands already, from a turn
/// that failed or a session that said it ended, is that gap. Gives when it began.
///
/// # Errors
/// The pause could not be recorded.
pub fn session_gone(site: &Site, last: i64) -> io::Result<i64> {
    if let Some(at) = usage::last_pause(site).filter(|_| usage::pause_stands(site)) {
        return Ok(at);
    }
    let from = settled(site, last);
    usage::pause(site, usage::SESSION_GONE, Some(from))?;
    Ok(from)
}

/// Nothing worked on the shift from `from` to `to`, and it is at work again: the gap is a pause in
/// its history and its readings. One that falls inside a pause or a usage limit adds nothing.
///
/// # Errors
/// The pause could not be recorded.
pub fn quiet(site: &Site, from: i64, to: i64) -> io::Result<()> {
    if usage::dir(site).is_none() || usage::pause_stands(site) {
        return Ok(());
    }
    let from = settled(site, from);
    if from >= to {
        return Ok(());
    }
    let reason = PauseWhy::Quiet.reason();
    usage::open_pause(site, reason, from)?;
    usage::resume(site, Some(to))?;
    let writer = events::writer("runtime");
    for (kind, reason, at) in [
        (Kind::Paused, reason, from),
        (Kind::Started, "the shift resumed", to),
    ] {
        events::record_at(site, &writer, events::note(kind, "", "", reason), at);
    }
    Ok(())
}

/// The shift ends with work left at `at`, for the reason its stop-work order gives.
pub fn pause_at_end(site: &Site, at: i64) {
    let (why, said) = why(site);
    if let Err(e) = pause(site, why, &said, at) {
        crate::shift::shift_log::note(site, &format!("the pause was not recorded: {e}"));
    }
}

/// A tool call came: the shift, or the session in it, is at work again.
///
/// # Errors
/// The resume could not be recorded.
pub fn worked(site: &Site) -> io::Result<()> {
    if !usage::pause_stands(site) {
        return Ok(());
    }
    let resumed = is_open(site);
    usage::resume(site, None)?;
    if resumed {
        events::record(
            site,
            &events::writer("runtime"),
            events::note(Kind::Started, "", "", "the shift resumed"),
        );
    }
    Ok(())
}

/// What the history of a shift is read from, wherever its folder is.
pub struct Files<'a> {
    /// The usage readings' folder.
    pub usage: &'a Path,
    pub policy: &'a Path,
    pub ended: &'a Path,
    /// Whether the shift is done: its end is then when it finished, or when its readings end.
    pub finished: bool,
    /// The shift's own sessions, which measure a pause that no record of a resume ends.
    pub sessions: &'a [Stretch],
}

/// When the last of the `marks` was made.
fn last_mark(marks: &str) -> Option<i64> {
    marks
        .lines()
        .filter_map(|line| line.split('\t').next()?.parse().ok())
        .max()
}

/// The history the records at `files` tell.
#[must_use]
pub fn read_files(files: &Files<'_>) -> History {
    let text = |name: &str| {
        let file = files.usage.join(name);
        if is_plain_file(&file) {
            fs::read_to_string(file).unwrap_or_default()
        } else {
            String::new()
        }
    };
    let policy = is_plain_file(files.policy)
        .then(|| fs::read_to_string(files.policy).ok())
        .flatten();
    let planned = match ShiftPolicy::read(policy.as_deref()) {
        ShiftPolicy::Ok(s) => s
            .document
            .get("createdAt")
            .and_then(serde_json::Value::as_str)
            .and_then(nightshift_domain::calendar::utc_epoch),
        _ => None,
    };
    let finished = files
        .finished
        .then(|| records::field(files.ended, "endedAt"))
        .flatten()
        .and_then(|at| at.trim().parse().ok())
        .or_else(|| last_mark(&text(MARKS_FILE)).filter(|_| files.finished));
    let mut history = History::read_beside(
        &text(MARKS_FILE),
        &text(RESUMES_FILE),
        &text(PAUSES_FILE),
        (planned, finished),
        files.sessions,
    );
    // Start has prepared the shift to go on, and nothing has worked yet.
    if files.usage.join(usage::PAUSE_OPEN).holds_file() {
        if let Some(last) = history.pauses.last_mut() {
            let lasts = text(PAUSES_FILE)
                .lines()
                .last()
                .and_then(|l| PauseWhy::parse(l.split('\t').nth(1)?))
                .is_some();
            if lasts {
                last.to = None;
                last.measured = true;
            }
        }
    }
    // One stopped with nothing left to do is no pause: that is where it finished.
    if files.finished {
        if let Some(stop) = history.pauses.pop_if(|last| last.to.is_none()) {
            history.finished = history.finished.or(Some(stop.from));
        }
    }
    history
}

/// The history of the live shift `site` works on. Every resume of a shift at work is recorded, so
/// its pauses need no session to measure them.
#[must_use]
pub fn read(site: &Site) -> History {
    let at = |key: &str| site.path(key).unwrap_or_default();
    read_files(&Files {
        usage: &at("usage"),
        policy: &at("shift-policy"),
        ended: &at("ended"),
        finished: state(site) == ShiftState::Ended,
        sessions: &[],
    })
}

/// The open items whose hard budget is spent as they stand now. A limit recorded as reached is
/// dropped first for every open item whose budget the owner has raised above what it spent.
///
/// # Errors
/// The budget record could not be rewritten.
pub fn settle_budgets(site: &Site) -> io::Result<Vec<String>> {
    let text = crate::shift::punch_file::text(site);
    let mut spent = Vec::new();
    for (nth, item) in punch::items(&text).into_iter().enumerate() {
        if !punch::item_is_open_work(&text, nth, &item)
            || crate::shift::shift_records::budget_reached(site, &item.label, "hard").is_none()
        {
            continue;
        }
        if crate::host::pulse::hard_budget_spent(site, &item.label) {
            spent.push(item.label);
        } else {
            crate::shift::shift_records::budget_forget(site, &item.label)?;
        }
    }
    Ok(spent)
}
