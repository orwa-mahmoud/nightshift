//! What a shift went through: what it worked, its pauses, the work it left and how it stands.

use std::path::{Path, PathBuf};

use crate::kept::Kept;
use crate::shift::shift_history;
use crate::system::clock;
use nightshift_domain::layout::LayoutTable;
use nightshift_domain::plan_records::Decision;
use nightshift_domain::shift_history::{History, Pause};
use nightshift_domain::shift_records::ShiftState;
use nightshift_domain::shift_review as review;

use super::papers::receipts_of;
use super::{one, open_decisions, Role, Shift};
use crate::app::records::{in_folder, layout, list_text, text, RecordError};

const EVENT_STREAM_SUFFIX: &str = ".jsonl";

/// The event streams of a shift folder, each `(name, text)`; none when the shift keeps no log.
pub(super) fn event_streams(
    table: &LayoutTable,
    dir: &Path,
) -> Result<Vec<(String, String)>, RecordError> {
    let folder = in_folder(table, dir, "events")?;
    let mut streams = Vec::new();
    for name in crate::app::records::file_names(&folder, |n| n.ends_with(EVENT_STREAM_SUFFIX))? {
        if let Some(stream) = text(&folder.join(&name))? {
            streams.push((name, stream));
        }
    }
    Ok(streams)
}

/// Every gate check of a shift with its attempts, and its review summary.
pub type Insight = (Vec<review::Check>, review::Review);

/// What a shift's page says beyond its records: every gate check with its attempts, and the
/// review summary. Agents' own logs count toward their shift. `undecided` are the project's
/// decisions that wait for an answer.
///
/// # Errors
/// The shift's records cannot be read.
pub fn insight(
    project: &Path,
    shift: &Shift,
    agents: &[Shift],
    undecided: &[Decision],
) -> Result<Insight, RecordError> {
    /// Those of the shifts whose own folder holds all that is said of them.
    static READ: Kept<PathBuf, Insight> = Kept::new();
    let decisions = open_decisions(project, shift, undecided);
    let read = || read_insight(project, shift, agents, &decisions);
    if decisions.is_empty() && agents.iter().all(|a| a.dir.starts_with(&shift.dir)) {
        return READ.or_read(shift.dir.clone(), &shift.dir, |_| true, read);
    }
    read()
}

fn read_insight(
    project: &Path,
    shift: &Shift,
    agents: &[Shift],
    decisions: &[review::OpenDecision],
) -> Result<Insight, RecordError> {
    let table = layout()?;
    let mut streams = event_streams(table, &shift.dir)?;
    for agent in agents {
        for (name, stream) in event_streams(table, &agent.dir)? {
            streams.push((format!("{}/{name}", agent.live_name), stream));
        }
    }
    let merged = nightshift_domain::events::merge(&streams);
    for line in &merged.unreadable {
        eprintln!(
            "ns ui: a line of the event log of shift {} is not an event: {line}",
            shift.id
        );
    }
    let punch = list_text(&in_folder(table, &shift.dir, "punch-list")?)?;
    let checks = review::checks(punch.as_deref(), &shift.items, &merged.events);
    let receipts: Vec<(String, String)> = receipts_of(table, project, &shift.dir)?
        .into_iter()
        .map(|(id, _, markdown)| (id, markdown))
        .collect();
    let receipts_dir = in_folder(table, &shift.dir, "receipts")?;
    let mut mornings = Vec::new();
    for name in crate::app::records::file_names(&receipts_dir, crate::app::timeline::is_morning)? {
        mornings.extend(text(&receipts_dir.join(name))?);
    }
    let summary = review::review(&shift.items, &receipts, &checks, decisions, &mornings);
    Ok((checks, summary))
}

/// When a shift started, left its work and went on; `None` for an agent, whose shift has it.
///
/// # Errors
/// The layout names no place for the records.
pub fn history(shift: &Shift) -> Result<Option<History>, RecordError> {
    if shift.role != Role::Shift {
        return Ok(None);
    }
    let table = layout()?;
    let at = |key: &str| in_folder(table, &shift.dir, key);
    Ok(Some(shift_history::read_files(&shift_history::Files {
        usage: &at("usage")?,
        policy: &at("shift-policy")?,
        ended: &at("ended")?,
        finished: shift.standing() == ShiftState::Ended,
        sessions: &shift.sessions,
    })))
}

/// When a shift started and when an agent last worked on it, in epoch seconds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Worked {
    pub started: Option<i64>,
    pub last: Option<i64>,
    /// The seconds between both in which it was paused; `None` when its records do not say how
    /// long a pause lasted.
    pub paused: Option<i64>,
}

/// When `shift` started and was last worked on; neither for one that never started, and for an
/// agent, whose shift has them.
///
/// # Errors
/// The layout names no place for the records.
pub fn worked(shift: &Shift) -> Result<Worked, RecordError> {
    let Some(history) = history(shift)? else {
        return Ok(Worked::default());
    };
    // Start writes the settings of a shift before anything works on it.
    let never_started = shift.standing() == ShiftState::NotArmed && shift.last_work.is_none();
    if never_started {
        return Ok(Worked::default());
    }
    let stopped = history.open().map_or(i64::MAX, |pause| pause.from);
    let paused = history.seconds(clock::epoch_now());
    Ok(Worked {
        started: history.started.into_iter().chain(shift.first_session).min(),
        last: shift
            .last_work
            .or(history.finished)
            .map(|at| at.min(stopped)),
        paused: history
            .is_measured()
            .then(|| paused.map_or(0, |(_, paused)| paused)),
    })
}

/// How a shift left its work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LeftWork {
    /// Epoch seconds it did; `None` when its records do not say.
    pub at: Option<i64>,
    /// Every item is closed. One that left items open can be resumed.
    pub finished: bool,
    /// What it and its agents read and wrote; `None` when nothing was counted.
    pub tokens: Option<u64>,
}

/// How the shift `name` of `project`, live or filed, left its work; `None` when there is no such
/// shift.
///
/// # Errors
/// The records are there but cannot be read.
pub fn left_work(project: &Path, name: &str) -> Result<Option<LeftWork>, RecordError> {
    let (shift, agents) = match one(project, name) {
        Err(RecordError::NotFound) => return Ok(None),
        found => found?,
    };
    let at = history(&shift)?.and_then(|told| {
        told.finished
            .or_else(|| told.pauses.last().map(|pause| pause.from))
    });
    let used = agents
        .iter()
        .fold(shift.tokens, |sum, agent| sum.plus(agent.tokens));
    Ok(Some(LeftWork {
        at,
        finished: shift.standing() == ShiftState::Ended,
        tokens: Some(used.input + used.output).filter(|n| *n > 0),
    }))
}

/// The pause a live shift stands in; `None` for one that is not paused, for one stopped with every
/// item ticked, and for an agent.
///
/// # Errors
/// The layout names no place for the records.
pub fn standing_pause(shift: &Shift) -> Result<Option<Pause>, RecordError> {
    if shift.archive.is_some()
        || shift.state != ShiftState::Stopped
        || shift.standing() == ShiftState::Ended
    {
        return Ok(None);
    }
    Ok(history(shift)?
        .and_then(|h| h.pauses.into_iter().next_back())
        .filter(|p| p.to.is_none()))
}
