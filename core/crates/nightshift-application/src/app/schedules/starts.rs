//! The starts of a schedule as its record keeps them: begun, missed and how each ended.

use super::request::Place;
use nightshift_domain::scheduled;
use nightshift_domain::scheduled::{Schedule, Start};

use super::{ns, ScheduleError};
use crate::app::contract::{value, values};
use crate::app::records::{file_names, has_extension, text};

/// The starts recorded of the schedule `s`, newest first.
///
/// # Errors
/// Their folder is there but cannot be read.
pub fn starts_of(s: &Schedule) -> Result<Vec<Start>, ScheduleError> {
    starts(&Place::of(s), &s.id)
}

/// The starts recorded of one schedule, newest first.
///
/// # Errors
/// Their folder is there but cannot be read.
pub fn starts(place: &Place, id: &str) -> Result<Vec<Start>, ScheduleError> {
    let schedules = place.folder()?;
    let dir = nightshift_infra::schedule_starts::folder(&schedules)
        .map_err(|e| {
            ScheduleError::Unreadable(format!("the runs in {}: {e}", schedules.display()))
        })?
        .join(id);
    let outcomes = values("START_OUTCOMES");
    let mut out = Vec::new();
    for name in file_names(&dir, |n| has_extension(n, "md"))? {
        if let Some(t) = text(&dir.join(name))? {
            out.extend(scheduled::parse_start(&t, &outcomes));
        }
    }
    out.sort_by(|a, b| b.started.cmp(&a.started));
    Ok(out)
}

/// How a start ended.
pub(super) fn outcome(key: &str) -> String {
    value("START_OUTCOMES", key).to_owned()
}

/// Record that every due time of `s` from `first` through `last` was missed while the app was closed.
pub(super) fn add_missed(s: &Schedule, first: i64, last: i64) -> Result<(), ScheduleError> {
    let mut args = vec![
        "add".to_owned(),
        "--schedule".to_owned(),
        s.id.clone(),
        "--started".to_owned(),
        nightshift_domain::calendar::utc_text(first),
        "--outcome".to_owned(),
        outcome("missed"),
    ];
    if last > first {
        args.extend([
            "--ended".to_owned(),
            nightshift_domain::calendar::utc_text(last),
        ]);
    }
    ns(&Place::of(s), &args).map(|_| ())
}

/// Record a start and answer its id: `session` is the conversation a prompt's start began, `shift`
/// the shift a plan's did.
pub(super) fn add_start(
    s: &Schedule,
    started: i64,
    outcome_key: Option<&str>,
    session: Option<&str>,
    shift: Option<&str>,
) -> Result<String, ScheduleError> {
    let mut args = vec![
        "add".to_owned(),
        "--schedule".to_owned(),
        s.id.clone(),
        "--started".to_owned(),
        nightshift_domain::calendar::utc_text(started),
    ];
    for (flag, v) in [
        ("--outcome", outcome_key.map(outcome)),
        ("--session", session.map(str::to_owned)),
        ("--shift", shift.map(str::to_owned)),
    ] {
        if let Some(v) = v {
            args.extend([flag.to_owned(), v]);
        }
    }
    let out = ns(&Place::of(s), &args)?;
    out.lines()
        .find_map(|l| {
            // An installed plugin of an earlier version names it `added start <id>`.
            l.strip_prefix("added run ")
                .or_else(|| l.strip_prefix("added start "))
                .and_then(|r| r.split_whitespace().next())
                .map(str::to_owned)
        })
        .ok_or_else(|| {
            ScheduleError::Refused(format!(
                "ns schedule add did not name the new run of {}",
                s.id
            ))
        })
}

/// How a run ended.
pub(super) struct Ending {
    pub(super) at: i64,
    /// By key: `done`, `failed` or `stopped`.
    pub(super) outcome: &'static str,
    /// What its agents used, when their records say.
    pub(super) tokens: Option<u64>,
}

pub(super) fn finish_start(
    s: &Schedule,
    start: &str,
    ending: &Ending,
) -> Result<(), ScheduleError> {
    let mut args = [
        "change",
        "--start",
        start,
        "--schedule",
        &s.id,
        "--ended",
        &nightshift_domain::calendar::utc_text(ending.at),
        "--outcome",
        &outcome(ending.outcome),
    ]
    .map(str::to_owned)
    .to_vec();
    let place = Place::of(s);
    let Some(tokens) = ending.tokens else {
        return ns(&place, &args).map(drop);
    };
    let bare = args.clone();
    args.extend(["--tokens".to_owned(), tokens.to_string()]);
    match ns(&place, &args) {
        // An installed plugin of an earlier version takes no figure this large. The run ended all
        // the same.
        Err(ScheduleError::Refused(why)) => {
            eprintln!("ns ui: the tokens of the run {start} were not taken: {why}");
            ns(&place, &bare).map(drop)
        }
        recorded => recorded.map(drop),
    }
}
