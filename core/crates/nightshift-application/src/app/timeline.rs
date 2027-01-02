//! One shift's timeline, read from its records, and the shifts a set of changed records belongs to.

use std::path::{Path, PathBuf};

use crate::checkout::project_disk;
use crate::crew::helpers;
use crate::filing::filed_shift::MORNING;
use crate::host::allowance;
use crate::project::site::Site;
use crate::project::workspace::{records_folder, records_name};
use crate::receipt::computer_use;
use crate::shift::gate_usage;
use crate::system::clock;
use nightshift_domain::allowance::Observation;
use nightshift_domain::helpers::{Ended, Helper};
use nightshift_domain::layout::{
    LayoutTable, ACTIVE_FILE, AGENTS_FOLDER, LAYOUT_3_SHIFTS_FOLDER, MARKS_FILE, PAUSES_FILE,
    RESUMES_FILE,
};
use nightshift_domain::record;
use nightshift_domain::shift_records::{self as records, AgentRole};
use nightshift_domain::shift_timeline::{self, Moment, Records};

use super::contract::value;
use super::records::{
    agents_of, archive_folder, current_id, file_names, filed_shift, filed_shifts, has_extension,
    in_folder, in_shift, layout, list_text, listed_decisions, shared, shift_dir, text, Filed,
    RecordError,
};

/// A receipt file the timeline reads: a Markdown receipt that is not an index, a morning page, a
/// draft or an original kept beside a renamed one.
pub(super) fn is_receipt(name: &str, skipped: &[String]) -> bool {
    has_extension(name, "md")
        && !name.starts_with('.')
        && !name.starts_with(MORNING)
        && !name.starts_with("x-")
        && !name.to_ascii_lowercase().ends_with(".original.md")
        && !skipped.iter().any(|s| s == name)
}

pub(super) fn is_morning(name: &str) -> bool {
    name.starts_with(MORNING) && has_extension(name, "md")
}

fn is_ledger(name: &str) -> bool {
    !name.starts_with('.') && (has_extension(name, "tsv") || has_extension(name, "md"))
}

fn is_decision(name: &str) -> bool {
    has_extension(name, "md") && !name.starts_with('.') && name != "README.md"
}

/// The shift a decision's front matter says it was parked in: its `shift:` field, or the `run:` an
/// earlier layout wrote.
fn shift_field(markdown: &str) -> String {
    ["shift", "run"]
        .iter()
        .map(|key| record::get(markdown, key).trim().to_owned())
        .find(|name| !name.is_empty())
        .unwrap_or_default()
}

/// The receipts folder's own files, which are not receipts: its index and the shift's pages.
pub(super) fn receipts_pages(table: &LayoutTable) -> Result<Vec<String>, RecordError> {
    [
        "receipts-index",
        "shift-map",
        "architecture",
        "previous-report",
    ]
    .iter()
    .map(|key| in_shift(table, key).map(|p| p.rsplit('/').next().unwrap_or(&p).to_owned()))
    .collect()
}

fn folder(path: &Path) -> Result<bool, RecordError> {
    crate::record::record_files::is_folder(path).map_err(|e| super::records::unreadable(path, &e))
}

fn read_all(dir: &Path, names: Vec<String>) -> Result<Vec<(String, String)>, RecordError> {
    let mut out = Vec::new();
    for name in names {
        if let Some(text) = text(&dir.join(&name))? {
            out.push((name, text));
        }
    }
    Ok(out)
}

/// The shift an id names, its id and the name it has or had while live: an agent's id names
/// its shift.
fn shift_of(
    project: &Path,
    table: &LayoutTable,
    shift_id: &str,
) -> Result<Option<(String, String, PathBuf)>, RecordError> {
    let shift_id = current_id(table, project, shift_id)?;
    let Some((archive, name, dir)) = shift_dir(table, project, &shift_id)? else {
        return Ok(None);
    };
    let Some(archive) = archive else {
        return Ok(Some((name.clone(), name, dir)));
    };
    let filed = Filed { archive, name, dir };
    Ok(Some((filed.id(), filed.live_name(table)?, filed.dir)))
}

/// The live shift `name`, whose folder is `dir`. A filed shift of the same name has nobody at work.
fn live_site(project: &Path, name: &str, dir: &Path) -> Option<Site> {
    let site = Site::open(project, Some(name.to_owned())).ok()?;
    let log = site.path("shift-log")?;
    log.starts_with(dir).then_some(site)
}

/// A live shift's log with a line for each agent whose process is gone before anyone said so.
fn with_gone(live: Option<&Site>, name: &str, mut log: String) -> String {
    let Some(site) = live else {
        return log;
    };
    for (_, line) in crate::crew::agents::gone_unsaid(site, name, &log) {
        if !log.ends_with('\n') {
            log.push('\n');
        }
        log.push_str(&line);
        log.push('\n');
    }
    log
}

fn read_shift(
    project: &Path,
    table: &LayoutTable,
    id: String,
    name: &str,
    dir: &Path,
) -> Result<Records, RecordError> {
    let at = |key: &str| -> Result<PathBuf, RecordError> { in_folder(table, dir, key) };
    let receipts_dir = at("receipts")?;
    let skipped = receipts_pages(table)?;
    let usage = at("usage")?;
    let ledger_dir = at("item-sessions")?;
    let own_dir = at("parked")?;
    // Where a decision was carried from stays only a reference to it.
    let own: Vec<(String, String)> = read_all(&own_dir, file_names(&own_dir, is_decision)?)?
        .into_iter()
        .filter(|(_, text)| !nightshift_domain::carry::is_reference(text))
        .chain(listed_decisions(project, dir)?)
        .collect();
    let carried_dir = records_folder(project).join(shared(table, "project-decisions")?);
    let carried: Vec<(String, String)> =
        read_all(&carried_dir, file_names(&carried_dir, is_decision)?)?
            .into_iter()
            .filter(|(n, t)| shift_field(t) == name && !own.iter().any(|(o, _)| o == n))
            .collect();
    let mut workers = Vec::new();
    for (role, item, folder) in agents_of(dir)? {
        if let Some(text) = text(&in_folder(table, &folder, "worker-result")?)? {
            workers.push((format!("{}-{item}", role.word()), text));
        }
    }
    workers.sort();
    let live = live_site(project, name, dir);
    Ok(Records {
        shift_id: id,
        punch_list: list_text(&at("punch-list")?)?,
        shift_log: text(&at("shift-log")?)?.map(|log| with_gone(live.as_ref(), name, log)),
        ended: text(&at("ended")?)?,
        pauses: text(&usage.join(PAUSES_FILE))?,
        resumes: text(&usage.join(RESUMES_FILE))?,
        marks: text(&usage.join(MARKS_FILE))?,
        in_hand: text(&usage.join(ACTIVE_FILE))?,
        working: live
            .as_ref()
            .and_then(gate_usage::in_hand)
            .map(|own| own.line),
        mornings: read_all(&receipts_dir, file_names(&receipts_dir, is_morning)?)?
            .into_iter()
            .map(|(_, t)| t)
            .collect(),
        decisions: own.into_iter().chain(carried).collect(),
        receipts: read_all(
            &receipts_dir,
            file_names(&receipts_dir, |n| is_receipt(n, &skipped))?,
        )?,
        ledgers: read_all(&ledger_dir, file_names(&ledger_dir, is_ledger)?)?,
        workers,
    })
}

/// The word the contract gives a moment's kind.
#[must_use]
pub fn kind_word(kind: shift_timeline::Kind) -> String {
    value("TIMELINE_KINDS", kind.key()).to_owned()
}

/// The shift `shift_id` belongs to, its id and its moments.
///
/// # Errors
/// No such shift, or its records cannot be read.
pub fn of(project: &Path, shift_id: &str) -> Result<(String, Vec<Moment>), RecordError> {
    counted(project, shift_id).map(|t| (t.shift_id, t.moments))
}

/// A shift's decisions as its records stand: how many it parked and how many are answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecisionCounts {
    pub parked: usize,
    pub answered: usize,
}

/// One shift's timeline as the route serves it.
#[derive(Debug, Clone)]
pub struct Timeline {
    pub shift_id: String,
    pub moments: Vec<Moment>,
    pub decisions: DecisionCounts,
    /// Each item that comes after others, by id, with the ids of those items.
    pub after: Vec<(String, Vec<String>)>,
    /// Who held each item and when.
    pub seats: Vec<shift_timeline::Seat>,
    /// The agents that worked on it without a place of their own among its agents, the first to
    /// begin first.
    pub helpers: Vec<Helper>,
    /// The steps of its items' competitions, in the order they happened.
    pub steps: Vec<crate::crew::judging::Told>,
    /// The steps of its items' reviews, in the order they happened.
    pub reviews: Vec<crate::crew::review_steps::Told>,
    /// What each agent's host said is left of its allowance, oldest first.
    pub allowances: Vec<AllowanceTold>,
}

/// What the host of one agent said is left of the allowance it draws on.
#[derive(Debug, Clone, PartialEq)]
pub struct AllowanceTold {
    pub id: String,
    /// The agent by its role and item; `None` for the Coordinator.
    pub agent: Option<(AgentRole, String)>,
    pub said: Observation,
}

/// The agents noticed at work on a shift. One whose record says no end worked until now when its
/// shift is at work and its process is gone, and until the shift's last moment when that is over.
fn helpers_of(
    live: Option<&Site>,
    table: &LayoutTable,
    dir: &Path,
    records: &Records,
) -> Result<Vec<Helper>, RecordError> {
    let at = |key: &str| in_folder(table, dir, key);
    let mut found = helpers::kept_in(&at(helpers::RECORDS)?, &at("shift-log")?)?;
    let at_work = live.filter(|site| site.is_live());
    let last = || {
        let ended = shift_timeline::build(records, kind_word);
        ended.last().and_then(|m| clock::recorded_at(&m.at))
    };
    for helper in found.iter_mut().filter(|helper| helper.to.is_none()) {
        if at_work.is_some_and(|site| helpers::works(site, helper)) {
            continue;
        }
        let end = at_work.map_or_else(last, |_| Some(clock::epoch_now()));
        helper.to = Some(end.unwrap_or(helper.from).max(helper.from));
        helper.ended = Some(Ended::Unknown);
    }
    Ok(found)
}

/// What was recorded of allowances in the shift's own events and in each of its agents'. Every
/// agent keeps its events in its own folder, which is what tells whose they are.
fn allowances(table: &LayoutTable, dir: &Path) -> Result<Vec<AllowanceTold>, RecordError> {
    let agents = agents_of(dir)?
        .into_iter()
        .map(|(role, item, folder)| (Some((role, item)), folder));
    let mut out = Vec::new();
    for (agent, folder) in std::iter::once((None, dir.to_path_buf())).chain(agents) {
        let told = allowance::told_in(&in_folder(table, &folder, "events")?);
        out.extend(told.into_iter().map(|(id, said)| AllowanceTold {
            id,
            agent: agent.clone(),
            said,
        }));
    }
    out.sort_by_key(|t| t.said.at);
    Ok(out)
}

/// The shift `shift_id` belongs to: its id, its moments, its decisions counted, the order its
/// items come in and who held them.
///
/// # Errors
/// No such shift, or its records cannot be read.
pub fn counted(project: &Path, shift_id: &str) -> Result<Timeline, RecordError> {
    let table = layout()?;
    let current = current_id(table, project, shift_id)?;
    let Some((archive, name, _)) = shift_dir(table, project, &current)? else {
        return Err(RecordError::NotFound);
    };
    if archive.is_none() {
        if let Err(why) = crate::app::shift_edits::note_shift(project, &name) {
            eprintln!("ns: the punch list was not noted: {why}");
        }
    }
    let (id, name, dir) = shift_of(project, table, shift_id)?.ok_or(RecordError::NotFound)?;
    let records = read_shift(project, table, id.clone(), &name, &dir)?;
    let (parked, answered) = shift_timeline::decision_counts(&records.decisions);
    Ok(Timeline {
        moments: shift_timeline::build(&records, kind_word),
        decisions: DecisionCounts { parked, answered },
        after: shift_timeline::order(records.punch_list.as_deref()),
        seats: shift_timeline::seats(&records),
        steps: crate::crew::judging::steps_in(&in_folder(table, &dir, "events")?),
        reviews: crate::crew::review_steps::steps_in(&in_folder(table, &dir, "events")?),
        allowances: allowances(table, &dir)?,
        helpers: helpers_of(
            Site::open(project, Some(name.clone()))
                .ok()
                .filter(|_| archive.is_none())
                .as_ref(),
            table,
            &dir,
            &records,
        )?,
        shift_id: id,
    })
}

/// The filed shift whose records `filed`, a path inside the archive, belongs to, by id.
fn filed_touched(
    table: &LayoutTable,
    project: &Path,
    filed: &str,
) -> Result<Option<String>, RecordError> {
    let mut parts = filed.split('/');
    let archive = parts.next().unwrap_or("");
    let name = match (parts.next(), parts.next()) {
        (Some(LAYOUT_3_SHIFTS_FOLDER), Some(name)) => name,
        _ => archive,
    };
    Ok(filed_shift(table, project, archive, name)?
        .map(|_| records::listed_shift_id(Some(archive), name)))
}

/// The shifts a carried decision `file` names, live or filed, by id. `shifts` and `carried` are
/// the shifts folder and the carried decisions' folder, each with its closing slash.
fn carried_touched(
    table: &LayoutTable,
    project: &Path,
    (shifts, carried): (&str, &str),
    file: &str,
) -> Result<Vec<String>, RecordError> {
    let root = records_folder(project);
    let Some(text) = text(&root.join(carried).join(file))? else {
        return Ok(Vec::new());
    };
    let shift = shift_field(&text);
    if shift.is_empty() {
        return Ok(Vec::new());
    }
    let mut ids = Vec::new();
    if folder(&root.join(shifts).join(&shift))? {
        ids.push(shift.clone());
    }
    for filed in filed_shifts(table, project)? {
        if filed.live_name(table)? == shift {
            ids.push(filed.id());
        }
    }
    Ok(ids)
}

/// The shifts whose timelines the records at `paths` may have changed, by id: a live or filed
/// shift's own records, and a carried decision's shift. Each path opens with the records folder as
/// the project names it.
///
/// # Errors
/// The records cannot be read.
pub fn shifts_touched(project: &Path, paths: &[String]) -> Result<Vec<String>, RecordError> {
    let table = layout()?;
    let state = format!("{}/", records_name(project));
    let shifts = format!("{}/", shared(table, "shifts")?);
    let archive = format!("{}/", archive_folder(table, project)?);
    let carried = format!("{}/", shared(table, "project-decisions")?);
    let mut ids = Vec::new();
    for path in paths {
        let Some(rest) = path.strip_prefix(&state) else {
            continue;
        };
        if let Some(live) = rest.strip_prefix(&shifts) {
            let name = live.split('/').next().unwrap_or("");
            if records::is_shift_name(name) {
                ids.push(name.to_owned());
            }
        } else if let Some(filed) = rest.strip_prefix(&archive) {
            ids.extend(filed_touched(table, project, filed)?);
        } else if let Some(file) = rest
            .strip_prefix(&carried)
            .filter(|f| !f.contains('/') && has_extension(f, "md"))
        {
            ids.extend(carried_touched(table, project, (&shifts, &carried), file)?);
        }
    }
    ids.sort();
    ids.dedup();
    Ok(ids)
}

/// Whether nothing an open screen shows follows from a change at `path`, inside the records folder.
/// An agent's runtime folder and the event streams change with every tool call: of those only the
/// streams a timeline tells count, and the folder that holds them as it appears. What a shift uses
/// of the computer is written every half minute, and the disk of its project as somebody asks for
/// it; the pages that show them read them again by themselves.
///
/// # Errors
/// The layout keeps no events folder, or none for what a shift or a project uses of the computer.
pub fn is_silent(path: &str) -> Result<bool, RecordError> {
    let table = layout()?;
    let used = in_shift(table, computer_use::RECORD)?;
    if path.ends_with(&format!("/{used}")) || path.contains(&format!("/{used}/")) {
        return Ok(true);
    }
    let disk = shared(table, project_disk::PLACE)?;
    if path == disk || path.starts_with(&format!("{disk}/")) {
        return Ok(true);
    }
    // What the list was last noted as shows nowhere; a change of the list itself is heard.
    for note in ["list-seen", "list-start"] {
        if path.ends_with(&format!("/{}", in_shift(table, note)?)) {
            return Ok(true);
        }
    }
    let events = in_shift(table, "events")?;
    let runtime = events.split('/').next().unwrap_or(&events);
    let Some((folder, name)) = path.rsplit_once('/') else {
        return Ok(false);
    };
    if folder.ends_with(&format!("/{events}")) {
        let told = [
            allowance::STREAM,
            crate::crew::judging::STREAM,
            crate::crew::review_steps::STREAM,
        ];
        return Ok(!told.iter().any(|stream| name.starts_with(stream)));
    }
    let is_agents =
        folder.ends_with(&format!("/{runtime}")) && folder.contains(&format!("/{AGENTS_FOLDER}/"));
    Ok(is_agents && !events.ends_with(&format!("/{name}")))
}

/// The records a shift at work writes as it goes, by their layout keys.
const PROGRESS: [&str; 14] = [
    "usage",
    "shift-log",
    "item-sessions",
    "reading",
    "resources",
    "helpers",
    "worker-output",
    "pulse",
    "messages-seen",
    "turn-end",
    "open-calls",
    "watchman-tick",
    "watchman-log",
    "events",
];

/// Whether a change at `path`, inside the records folder, is only a shift going on with its work: no
/// plan, decision, finding or setting reads otherwise after it.
///
/// # Errors
/// The layout keeps no place for one of the records.
pub fn is_progress(path: &str) -> Result<bool, RecordError> {
    let table = layout()?;
    for key in PROGRESS {
        let place = format!("/{}", in_shift(table, key)?);
        if path.ends_with(&place) || path.contains(&format!("{place}/")) {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use nightshift_domain::shift_timeline::Kind;

    use super::{is_progress, is_silent, kind_word};

    #[test]
    fn a_shift_going_on_is_told_from_a_change_of_what_it_holds() {
        let progress = |path: &str| is_progress(path).expect("the layout reads");
        for goes_on in [
            "shifts/night/runtime/shift-log.md",
            "shifts/night/runtime/usage/marks.tsv",
            "shifts/night/runtime/.watchman-tick",
        ] {
            assert!(progress(goes_on), "{goes_on}");
        }
        for changed in [
            "shifts/night/runtime/.ended",
            "shifts/night/runtime/shift-policy.json",
            "shifts/night/inbox/decisions/a1b2.md",
            "shifts/night/items/01-one-a1a1.md",
        ] {
            assert!(!progress(changed), "{changed}");
        }
    }

    #[test]
    fn only_the_streams_a_timeline_tells_are_heard_among_those_written_with_every_call() {
        let silent = |path: &str| is_silent(path).expect("the layout reads");
        for heard in [
            "shifts/night/shift-log.md",
            "shifts/night/runtime/stall",
            "shifts/night/runtime/events/competition-m1.jsonl",
            "shifts/night/runtime/events/review-m1.jsonl",
            "shifts/night/agents/builder-aa11/runtime/events",
            "shifts/night/agents/builder-aa11/runtime/events/allowance-m1.jsonl",
        ] {
            assert!(!silent(heard), "{heard}");
        }
        for unheard in [
            "shifts/night/runtime/events/runtime-m1.jsonl",
            "shifts/night/runtime/computer-use",
            "shifts/night/runtime/computer-use/samples.tsv",
            "shifts/night/runtime/computer-use/reading",
            "runtime/project-disk",
            "runtime/project-disk/measured",
            "shifts/night/agents/builder-aa11/runtime/worker-output",
            "shifts/night/agents/builder-aa11/runtime/events/session-s1-m1.jsonl",
        ] {
            assert!(silent(unheard), "{unheard}");
        }
    }

    #[test]
    fn a_stopped_item_has_its_own_word_on_the_wire() {
        assert_eq!(kind_word(Kind::ItemStopped), "item-stopped");
        assert_eq!(kind_word(Kind::ItemFinished), "item-finished");
    }
}
