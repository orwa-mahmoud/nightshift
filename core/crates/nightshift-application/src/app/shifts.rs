//! A project's shifts as the app shows them: every live and filed shift and its agents, read from
//! their records, and the actions a person takes on one, which go through the plugin's own verbs
//! so the records keep one writer.

use std::path::{Path, PathBuf};

use nightshift_domain::carry::{self, Kind as Carry, Reference};
use nightshift_domain::fits::SHIFT;
use nightshift_domain::layout::{
    LayoutTable, FINDINGS_FILE, MARKS_FILE, RESUMES_FILE, SEGMENTS_FILE,
};
use nightshift_domain::leaving::Why;
use nightshift_domain::plan_records::Decision;
use nightshift_domain::punch::ItemState;
use nightshift_domain::shift_history::{last_recorded_work, History, Pause};
use nightshift_domain::shift_records::{
    self as records, AgentRole, Sender, ShiftItem, ShiftState, Tokens,
};
use nightshift_domain::shift_review as review;
use nightshift_infra::checkouts;
use nightshift_infra::gate_usage::{self, InHand};
use nightshift_infra::git::PLAIN_DIFF;
use nightshift_infra::process::Processes;
use nightshift_infra::receipts_index::{self, TIMELINE_FILE};
use nightshift_infra::settings_view::Place;
use nightshift_infra::shift_branch::{self, NamedBy};
use nightshift_infra::shifts::Brought;
use nightshift_infra::site::Site;
use nightshift_infra::work_target::Worktree;
use nightshift_infra::workspace::records_folder;
use nightshift_infra::{
    active, agents, computer_use, record_files, shift_history, shift_records, turn, usage,
};
use serde_json::{json, Value};

pub use super::records::RecordError;
use super::records::{
    agents_of, current_id, filed_shifts, folder_of, in_folder, layout, present, relative, shared,
    text, unreadable, Filed,
};

use super::contract::{number, value};

/// The receipts folder's own index, which is not a receipt.
const RECEIPTS_INDEX: &str = "README.md";
const RECEIPT_SUFFIX: &str = ".md";
const EVENT_STREAM_SUFFIX: &str = ".jsonl";

/// Whose records they are: a shift's own, which are its Coordinator's, or an agent's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Shift,
    Agent(AgentRole),
}

impl Role {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Shift => value("AGENT_ROLES", "coordinator"),
            Self::Agent(AgentRole::Builder | AgentRole::Candidate(_)) => {
                value("AGENT_ROLES", "builder")
            }
            Self::Agent(AgentRole::Review(_)) => value("AGENT_ROLES", "reviewer"),
            Self::Agent(AgentRole::Judge(_)) => value("AGENT_ROLES", "judge"),
        }
    }

    /// The number of the candidate a Builder makes, or of a Judge; `None` for everyone else.
    #[must_use]
    pub fn number(self) -> Option<u32> {
        match self {
            Self::Shift => None,
            Self::Agent(role) => role.number(),
        }
    }
}

/// What a file in a shift's receipts folder is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReceiptKind {
    /// An item's receipt.
    Receipt,
    /// The shift's morning page.
    Morning,
    /// Another page the shift keeps there: its map, its architecture, an earlier report.
    Page,
}

impl ReceiptKind {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Receipt => value("RECEIPT_KINDS", "receipt"),
            Self::Morning => value("RECEIPT_KINDS", "morning"),
            Self::Page => value("RECEIPT_KINDS", "page"),
        }
    }
}

/// A receipt of the shift.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceiptLink {
    pub id: String,
    pub item_id: Option<String>,
    pub path: String,
    pub kind: ReceiptKind,
}

/// A finding or a file the shift kept as evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvidenceLink {
    pub id: String,
    pub path: String,
    pub finding: bool,
}

/// A shift's snag log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snags {
    pub path: String,
    pub entries: Vec<String>,
    pub filed: Option<(String, String)>,
}

/// A shift's messages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thread {
    pub path: String,
    pub messages: Vec<(Sender, String, String)>,
}

/// A shift's log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Log {
    pub path: String,
    pub lines: Vec<String>,
}

/// Where a shift that came with a pull goes on: in the clone of whoever started it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Elsewhere {
    /// Who started it there, when its record names them.
    pub by: Option<String>,
}

/// One shift, read whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shift {
    pub id: String,
    /// The archive folder a filed shift is in, as the layout named it; none for a live shift.
    pub archive: Option<String>,
    /// The day a filed shift was archived; none for a live one, and when its records do not say.
    pub filed_on: Option<String>,
    /// The day a filed shift is ordered by among others, which may only be near the day it was
    /// archived.
    pub ordered_on: Option<String>,
    pub role: Role,
    pub parent_id: Option<String>,
    pub item_id: Option<String>,
    pub state: ShiftState,
    /// The items of a finished live shift whose evidence its owner asked for and is not there, as
    /// its list names them.
    pub evidence_missing: Vec<String>,
    /// Another clone of the project started it, and only that one goes on with it.
    pub elsewhere: Option<Elsewhere>,
    /// Why nobody works it although it is armed: whoever did is gone.
    pub gone: Option<Why>,
    /// When its work stopped, while it is armed and neither it nor an agent of it works.
    pub idle_since: Option<i64>,
    /// The ids of the items somebody works on now, in list order.
    pub in_hand: Vec<String>,
    /// How many subagents work inside its sessions now that no record names.
    pub subagents: usize,
    pub title: String,
    pub items: Vec<ShiftItem>,
    pub receipts: Vec<ReceiptLink>,
    pub evidence: Vec<EvidenceLink>,
    pub snags: Option<Snags>,
    pub messages: Option<Thread>,
    pub shift_log: Option<Log>,
    pub tokens: Tokens,
    pub models: Vec<records::Model>,
    pub working_seconds: u64,
    pub paused_seconds: u64,
    /// When the first session its receipts record began.
    pub first_session: Option<i64>,
    /// When it was last worked on, by one of its agents too.
    pub last_work: Option<i64>,
    /// The name `ns --shift` takes: the shift's folder, or `<shift>-<role>-<item>` for an agent. A
    /// filed shift keeps the one it had while live, which its records name it by.
    pub live_name: String,
    /// The shift's folder.
    pub dir: PathBuf,
}

impl Shift {
    /// Adds the time of what is in hand, which its receipts say only once it is done.
    fn count_in_hand(&mut self, held: impl IntoIterator<Item = InHand>) {
        for spend in held
            .into_iter()
            .filter_map(|own| nightshift_domain::session_spend::parse(&own.line))
        {
            self.working_seconds += spend.working_seconds.unwrap_or(0);
            self.paused_seconds += spend.paused_seconds.unwrap_or(0);
        }
    }

    /// Items in `state`, without those closed without being worked.
    #[must_use]
    pub fn count(&self, state: ItemState) -> usize {
        self.items.iter().filter(|i| i.stands(state)).count()
    }

    /// Items closed without being worked.
    #[must_use]
    pub fn closed(&self) -> usize {
        self.items.iter().filter(|i| i.closing.is_some()).count()
    }

    /// How it stands, as a person reads it, where its markers alone say less: a shift nobody ended
    /// whose items are all closed has ended, and so has one stopped with every item ticked; one
    /// that was worked, has items open and is armed no more, as after a reset, has stopped.
    #[must_use]
    pub fn standing(&self) -> ShiftState {
        let worked = self.role == Role::Shift && self.count(ItemState::Ticked) > 0;
        match self.state {
            ShiftState::NotArmed if worked && self.count(ItemState::Open) == 0 => ShiftState::Ended,
            ShiftState::NotArmed if worked => ShiftState::Stopped,
            ShiftState::Stopped if worked && self.is_ticked_off() => ShiftState::Ended,
            state => state,
        }
    }

    /// Whether every item it has is ticked or closed.
    fn is_ticked_off(&self) -> bool {
        records::work_left(&self.items) == Some(false)
    }

    /// A live shift that never started and holds no item, with nothing to show.
    #[must_use]
    pub fn is_empty_and_unstarted(&self) -> bool {
        self.archive.is_none()
            && self.state == ShiftState::NotArmed
            && self.items.is_empty()
            && self.working_seconds == 0
    }

    /// The first open item's id.
    #[must_use]
    pub fn open_item_id(&self) -> Option<&str> {
        self.items
            .iter()
            .find(|i| i.stands(ItemState::Open))
            .map(|i| i.id.as_str())
    }
}

/// Every plain file under `folder`, sorted.
fn files_under(folder: &Path) -> Result<Vec<PathBuf>, RecordError> {
    fn walk(dir: &Path, found: &mut Vec<PathBuf>) -> Result<(), RecordError> {
        let (folders, files) = record_files::entries(dir).map_err(|e| unreadable(dir, &e))?;
        let mut names: Vec<(String, bool)> = folders
            .into_iter()
            .map(|f| (f, true))
            .chain(files.into_iter().map(|f| (f, false)))
            .collect();
        names.sort();
        for (name, is_dir) in names {
            let path = dir.join(name);
            if is_dir {
                walk(&path, found)?;
            } else {
                found.push(path);
            }
        }
        Ok(())
    }
    if !record_files::is_folder(folder).map_err(|e| unreadable(folder, &e))? {
        return Ok(Vec::new());
    }
    let mut found = Vec::new();
    walk(folder, &mut found)?;
    found.sort();
    Ok(found)
}

/// Who a shift folder is before its records are read.
struct Identity {
    id: String,
    archive: Option<String>,
    filed_on: Option<String>,
    ordered_on: Option<String>,
    role: Role,
    parent_id: Option<String>,
    item_id: Option<String>,
    live_name: String,
}

/// The receipts of a shift folder: `(id, project-relative path, text)`, by name.
fn receipts_of(
    table: &LayoutTable,
    project: &Path,
    dir: &Path,
) -> Result<Vec<(String, String, String)>, RecordError> {
    let folder = in_folder(table, dir, "receipts")?;
    let (_, files) = record_files::entries(&folder).map_err(|e| unreadable(&folder, &e))?;
    let mut out = Vec::new();
    for name in files {
        let Some(id) = name
            .strip_suffix(RECEIPT_SUFFIX)
            .filter(|_| name != RECEIPTS_INDEX)
        else {
            continue;
        };
        let file = folder.join(&name);
        if let Some(markdown) = text(&file)? {
            out.push((id.to_owned(), relative(project, &file), markdown));
        }
    }
    Ok(out)
}

/// The files a shift kept as evidence, under its receipts' folders and its evidence folder, and the
/// findings its findings file names, by id.
fn evidence_of(
    table: &LayoutTable,
    project: &Path,
    dir: &Path,
    receipts: &[(String, String, String)],
) -> Result<Vec<EvidenceLink>, RecordError> {
    let at = |key: &str| -> Result<PathBuf, RecordError> { in_folder(table, dir, key) };
    let receipts_dir = at("receipts")?;
    let evidence_dir = at("evidence")?;
    let findings_file = evidence_dir.join(FINDINGS_FILE);
    let mut evidence = Vec::new();
    for (id, _, _) in receipts {
        for file in files_under(&receipts_dir.join(id))? {
            evidence.push(EvidenceLink {
                id: records::evidence_file_id(&relative(dir, &file)),
                path: relative(project, &file),
                finding: false,
            });
        }
    }
    for file in files_under(&evidence_dir)?
        .into_iter()
        .filter(|f| *f != findings_file)
    {
        evidence.push(EvidenceLink {
            id: records::evidence_file_id(&relative(dir, &file)),
            path: relative(project, &file),
            finding: false,
        });
    }
    if let Some(findings) = text(&findings_file)? {
        let path = relative(project, &findings_file);
        evidence.extend(
            records::finding_ids(&findings)
                .into_iter()
                .map(|id| EvidenceLink {
                    id,
                    path: path.clone(),
                    finding: true,
                }),
        );
    }
    evidence.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(evidence)
}

/// When the shift or agent whose folder is `dir` was last at work: its last tool call or the last
/// work its usage records name. `None` when neither was kept.
fn last_work_in(table: &LayoutTable, dir: &Path) -> Result<Option<i64>, RecordError> {
    let usage = in_folder(table, dir, "usage")?;
    let recorded = |name: &str| -> Result<String, RecordError> {
        Ok(text(&usage.join(name))?.unwrap_or_default())
    };
    let call = text(&in_folder(table, dir, "pulse")?)?
        .as_deref()
        .and_then(shift_records::epoch_of_pulse);
    Ok(call.max(last_recorded_work(
        &recorded(MARKS_FILE)?,
        &recorded(RESUMES_FILE)?,
    )))
}

/// The links to a shift's `receipts`, by name, each joined with the one of `items` it is about.
fn receipt_links(
    table: &LayoutTable,
    receipts: &[(String, String, String)],
    items: &mut [ShiftItem],
) -> Result<Vec<ReceiptLink>, RecordError> {
    let receipt_ids: Vec<String> = receipts.iter().map(|(id, _, _)| id.clone()).collect();
    let links = records::link_receipts(items, &receipt_ids);
    let pages = super::timeline::receipts_pages(table)?;
    let mut out: Vec<ReceiptLink> = links
        .into_iter()
        .zip(receipts)
        .map(|((id, item_id), (_, path, _))| {
            let file = format!("{id}{RECEIPT_SUFFIX}");
            let kind = if super::timeline::is_morning(&file) {
                ReceiptKind::Morning
            } else if super::timeline::is_receipt(&file, &pages) {
                ReceiptKind::Receipt
            } else {
                ReceiptKind::Page
            };
            ReceiptLink {
                id,
                item_id,
                path: path.clone(),
                kind,
            }
        })
        .collect();
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(out)
}

fn load(
    table: &LayoutTable,
    project: &Path,
    dir: &Path,
    who: Identity,
    session_texts: &[String],
) -> Result<Shift, RecordError> {
    let at = |key: &str| -> Result<PathBuf, RecordError> { in_folder(table, dir, key) };
    let receipts = receipts_of(table, project, dir)?;
    let evidence = evidence_of(table, project, dir, &receipts)?;

    let punch = text(&at("punch-list")?)?;
    let mut items = records::items(punch.as_deref());
    let receipt_links = receipt_links(table, &receipts, &mut items)?;

    let segments = text(&at("usage")?.join(SEGMENTS_FILE))?;
    let (tokens, mut models) = records::segments(segments.as_deref());
    if models.is_empty() {
        models = records::worker_model(text(&at("worker-result")?)?.as_deref());
    }
    let read_with_path = |key: &str| -> Result<Option<(String, String)>, RecordError> {
        let file = at(key)?;
        Ok(text(&file)?.map(|t| (t, relative(project, &file))))
    };
    let snags = read_with_path("snag-log")?.map(|(t, path)| {
        let (entries, filed) = records::snags(&t);
        Snags {
            path,
            entries,
            filed,
        }
    });
    let messages = read_with_path("messages")?.map(|(t, path)| Thread {
        path,
        messages: records::messages(&t),
    });
    let shift_log = read_with_path("shift-log")?.map(|(t, path)| Log {
        path,
        lines: records::shift_log(&t),
    });
    let markers = records::Markers {
        stop: present(&at("stop")?)?,
        ended: present(&at("ended")?)?,
        armed: present(&at("armed")?)?,
    };
    let state = records::shift_state(markers, who.archive.is_some(), records::work_left(&items));
    let shift_name = records::agent_name_parts(&who.live_name)
        .map_or_else(|| who.live_name.clone(), |(s, _, _)| s);
    let sessions: Vec<&str> = session_texts.iter().map(String::as_str).collect();
    let (working_seconds, paused_seconds) =
        records::session_time(&sessions, &who.live_name, &shift_name);
    let (first_session, last_session) =
        records::session_span(&sessions, &who.live_name, &shift_name);
    let last_work = last_work_in(table, dir)?.or(last_session);
    Ok(Shift {
        title: records::punch_title(punch.as_deref())
            .or_else(|| who.item_id.clone())
            .unwrap_or_else(|| who.live_name.clone()),
        id: who.id,
        archive: who.archive,
        filed_on: who.filed_on,
        ordered_on: who.ordered_on,
        role: who.role,
        parent_id: who.parent_id,
        item_id: who.item_id,
        state,
        evidence_missing: Vec::new(),
        elsewhere: None,
        gone: None,
        idle_since: None,
        in_hand: Vec::new(),
        subagents: 0,
        items,
        receipts: receipt_links,
        evidence,
        snags,
        messages,
        shift_log,
        tokens,
        models,
        working_seconds,
        paused_seconds,
        first_session,
        last_work,
        live_name: who.live_name,
        dir: dir.to_path_buf(),
    })
}

/// A shift's folder and its agents: the live shift `name`, or a filed one named by its folder.
fn shift_and_agents(
    table: &LayoutTable,
    project: &Path,
    dir: &Path,
    name: &str,
    filed: Option<&Filed>,
    out: &mut Vec<Shift>,
) -> Result<(), RecordError> {
    if !records::is_shift_name(name) {
        return Ok(());
    }
    let archive = filed.map(|f| f.archive.as_str());
    let (called, filed_on, ordered_on) = match filed {
        Some(f) => (f.live_name(table)?, f.archived_on(), f.day(table)?),
        None => (name.to_owned(), None, None),
    };
    let id = records::listed_shift_id(archive, name);
    // An agent writes its sessions into its shift's receipts, so both read them from there.
    let sessions: Vec<String> = receipts_of(table, project, dir)?
        .into_iter()
        .map(|(_, _, t)| t)
        .collect();
    let who = Identity {
        id: id.clone(),
        archive: archive.map(str::to_owned),
        filed_on: filed_on.clone(),
        ordered_on: ordered_on.clone(),
        role: Role::Shift,
        parent_id: None,
        item_id: None,
        live_name: called.clone(),
    };
    let mut shift = load(table, project, dir, who, &sessions)?;
    let mut its_agents = Vec::new();
    for (role, item, folder) in agents_of(dir)? {
        let live_name = records::agent_name(&called, role, &item);
        let who = Identity {
            id: records::listed_shift_id(archive, &records::agent_name(name, role, &item)),
            archive: archive.map(str::to_owned),
            filed_on: filed_on.clone(),
            ordered_on: ordered_on.clone(),
            role: Role::Agent(role),
            parent_id: Some(id.clone()),
            item_id: Some(item),
            live_name,
        };
        let agent = load(table, project, &folder, who, &sessions)?;
        shift.last_work = shift.last_work.max(agent.last_work);
        its_agents.push(agent);
    }
    out.push(shift);
    out.append(&mut its_agents);
    Ok(())
}

/// Every shift of the project at `project`, live then filed, each agent titled by its item and
/// all sorted by id.
///
/// # Errors
/// The records are there but cannot be read.
pub fn all(project: &Path) -> Result<Vec<Shift>, RecordError> {
    all_asking(project, &Processes::listed_once())
}

/// [`all`], with `processes` to say which of those who work them still run, for an answer that reads
/// several projects.
///
/// # Errors
/// As [`all`].
pub fn all_asking(project: &Path, processes: &Processes) -> Result<Vec<Shift>, RecordError> {
    let table = layout()?;
    let root = records_folder(project);
    let mut out = Vec::new();
    if !record_files::is_folder(&root).map_err(|e| unreadable(&root, &e))? {
        return Ok(out);
    }
    let live = root.join(shared(&table, "shifts")?);
    for name in record_files::entries(&live)
        .map_err(|e| unreadable(&live, &e))?
        .0
    {
        shift_and_agents(&table, project, &live.join(&name), &name, None, &mut out)?;
    }
    for filed in filed_shifts(&table, project)? {
        shift_and_agents(
            &table,
            project,
            &filed.dir,
            &filed.name,
            Some(&filed),
            &mut out,
        )?;
    }
    let titles: Vec<(String, String)> = out
        .iter()
        .filter_map(|shift| {
            let parent = out
                .iter()
                .find(|p| Some(&p.id) == shift.parent_id.as_ref())?;
            let item = parent
                .items
                .iter()
                .find(|i| Some(&i.id) == shift.item_id.as_ref())?;
            Some((shift.id.clone(), item.title.clone()))
        })
        .collect();
    for (id, title) in titles {
        if let Some(shift) = out.iter_mut().find(|r| r.id == id) {
            shift.title = title;
        }
    }
    tell_now(project, &mut out, processes);
    tell_elsewhere(project, &mut out);
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(out)
}

/// The shifts of `all` that `name` names: by id, or by the name each has while live.
///
/// # Errors
/// None is named so, and the shifts there are.
pub fn named<'a>(all: &'a [Shift], name: &str) -> Result<Vec<&'a Shift>, String> {
    let found: Vec<&Shift> = all
        .iter()
        .filter(|shift| shift.live_name == name || shift.id == name)
        .collect();
    if found.is_empty() {
        return Err(no_shift(all, name));
    }
    Ok(found)
}

/// Why `name` names none of the shifts `all`, and the ones there are, live and filed.
#[must_use]
pub fn no_shift(all: &[Shift], name: &str) -> String {
    let planned = all.iter().filter(|shift| shift.role == Role::Shift);
    SHIFT.refusal(name, planned.map(|shift| &shift.id))
}

/// Says of each armed shift and agent whether the one that works it is gone, and of a shift what is
/// in hand and which subagents work besides its agents, as `ns status` tells it; and of a finished
/// shift which items lack their evidence.
fn tell_now(project: &Path, shifts: &mut [Shift], processes: &Processes) {
    let mut asked = shifts
        .iter_mut()
        .filter(|s| s.archive.is_none())
        .filter(|s| s.state == ShiftState::Armed || (s.role == Role::Shift && s.is_ticked_off()))
        .peekable();
    if asked.peek().is_none() {
        return;
    }
    let site = match Site::open(project, None) {
        Ok(site) => site.asking(processes),
        Err(e) => {
            eprintln!(
                "ns ui: who works the shifts of {} could not be read: {e}",
                project.display()
            );
            return;
        }
    };
    for shift in asked {
        if let Role::Agent(_) = shift.role {
            let own = site.for_shift(&shift.live_name);
            shift.gone = agents::gone_why(&site, &shift.live_name);
            shift.idle_since = idle_since(&own, shift.gone.is_some());
            shift.count_in_hand(gate_usage::in_hand(&own));
            continue;
        }
        let own = site.for_shift(&shift.live_name);
        if shift.state != ShiftState::Armed {
            let lacking = shift_history::lacking_evidence(&own);
            shift.evidence_missing = lacking.into_iter().map(|item| item.label).collect();
            continue;
        }
        shift.gone = agents::coordinator_gone(&own).then_some(Why::Crashed);
        shift.in_hand = active::at_work(&own);
        shift.subagents = computer_use::untold_now(&own);
        if shift.subagents == 0 && !agent_works(&own, &shift.live_name) {
            shift.idle_since = idle_since(&own, shift.gone.is_some());
        }
        shift.count_in_hand(gate_usage::all_in_hand(&own));
    }
}

/// Whether an agent of the shift `name` is at work.
fn agent_works(site: &Site, name: &str) -> bool {
    agents::of(site, name).iter().any(|agent| {
        let own = site.for_shift(agent);
        own.is_live() && idle_since(&own, agents::gone_why(site, agent).is_some()).is_none()
    })
}

/// When the work of a run that is `gone` or paused stopped; `None` while it goes on.
fn idle_since(site: &Site, gone: bool) -> Option<i64> {
    let left = gone.then(|| turn::last_work(site)).flatten();
    [left, usage::paused_since(site)]
        .into_iter()
        .flatten()
        .min()
}

/// Says of each live shift nobody works here whether another clone started it, and who did.
fn tell_elsewhere(project: &Path, shifts: &mut [Shift]) {
    let mut asked = shifts
        .iter_mut()
        .filter(|s| s.archive.is_none() && s.role == Role::Shift)
        .filter(|s| s.state == ShiftState::NotArmed)
        .peekable();
    if asked.peek().is_none() {
        return;
    }
    let read = || {
        let site = Site::open(project, None).map_err(|e| e.to_string())?;
        let brought = Brought::to(&site)?;
        let table = layout().map_err(|e| format!("{e:?}"))?;
        Ok::<_, String>((site, brought, table))
    };
    let (site, brought, table) = match read() {
        Ok(all) => all,
        Err(why) => {
            eprintln!(
                "ns ui: which shifts of {} another clone started could not be read: {why}",
                project.display()
            );
            return;
        }
    };
    for shift in asked.filter(|s| brought.has(&site, &s.live_name)) {
        // What it owes stays with whoever works it: raw evidence is never shared by itself.
        shift.evidence_missing.clear();
        shift.elsewhere = Some(Elsewhere {
            by: super::history::started_by(&table, &shift.dir),
        });
    }
}

/// The shift `id` and the agents that belong to it; an earlier id of a filed shift names it too.
///
/// # Errors
/// No such shift, or its records cannot be read.
pub fn one(project: &Path, id: &str) -> Result<(Shift, Vec<Shift>), RecordError> {
    let id = &current_id(&layout()?, project, id)?;
    let mut all = all(project)?;
    let at = all
        .iter()
        .position(|r| r.id == *id)
        .ok_or(RecordError::NotFound)?;
    let shift = all.remove(at);
    let agents = all
        .into_iter()
        .filter(|r| r.parent_id.as_deref() == Some(id))
        .collect();
    Ok((shift, agents))
}

/// The event streams of a shift folder, each `(name, text)`; none when the shift keeps no log.
fn event_streams(table: &LayoutTable, dir: &Path) -> Result<Vec<(String, String)>, RecordError> {
    let folder = in_folder(table, dir, "events")?;
    let mut streams = Vec::new();
    for name in super::records::file_names(&folder, |n| n.ends_with(EVENT_STREAM_SUFFIX))? {
        if let Some(stream) = text(&folder.join(&name))? {
            streams.push((name, stream));
        }
    }
    Ok(streams)
}

/// The decisions among `all` that were parked for `shift`: those in its own folder, and those
/// carried to the project's inbox that name it.
pub(super) fn parked_for<'a>(
    project: &Path,
    shift: &'a Shift,
    all: &'a [Decision],
) -> impl Iterator<Item = &'a Decision> {
    let own = format!("{}/", relative(&records_folder(project), &shift.dir));
    all.iter().filter(move |d| {
        d.path.starts_with(&own)
            || (d.path.starts_with(super::plans::DECISIONS_DIR) && d.shift == shift.live_name)
    })
}

/// The open decisions parked for `shift`.
fn open_decisions(project: &Path, shift: &Shift) -> Result<Vec<review::OpenDecision>, RecordError> {
    let all = super::plans::all_decisions(project).map_err(|e| match e {
        super::plans::PlansError::Unreadable(why) => RecordError::Unreadable(why),
        other => RecordError::Unreadable(format!("the decisions of {}: {other:?}", shift.id)),
    })?;
    Ok(parked_for(project, shift, &all)
        .filter(|d| d.state.is_open() && !d.notice)
        .map(|d| review::OpenDecision {
            id: d.id.clone(),
            title: d.title.clone(),
            item: d.item.clone(),
        })
        .collect())
}

/// When the shift's checks run and where they stand, for its page: the cadence, when they last ran,
/// how many items are done since, and whether they are due. `None` when the shift leaves the cadence
/// to words of its own, or names no check though it asks for some.
///
/// # Errors
/// The shift's records cannot be read.
pub fn checking(project: &Path, shift: &Shift) -> Result<Option<Value>, RecordError> {
    let table = layout()?;
    let punch = text(&in_folder(&table, &shift.dir, "punch-list")?)?.unwrap_or_default();
    let gates = nightshift_domain::morning_read::gate_commands(&punch);
    let site = site_of(project, shift)?;
    let Some(checks) = nightshift_infra::pulse::checks::checks_of(&site, &punch) else {
        return Ok(None);
    };
    // With no check named there is no cadence to tell, except that none was asked for.
    if gates.is_empty() && checks != nightshift_domain::shift_choices::Checks::Never {
        return Ok(None);
    }
    let events = nightshift_domain::events::merge(&event_streams(&table, &shift.dir)?).events;
    let ticked: Vec<String> = nightshift_domain::punch::items(&punch)
        .into_iter()
        .filter(|i| i.state == ItemState::Ticked)
        .map(|i| i.label)
        .collect();
    let now = nightshift_infra::clock::epoch_now();
    // The first thing the log says happened: a background start records none of its own.
    let started = events.iter().map(|e| e.at).min().unwrap_or(now);
    let at =
        nightshift_domain::shift_choices::standing(checks, &events, &gates, &ticked, started, now);
    let live = shift.state == ShiftState::Armed;
    Ok(Some(json!({
        "checks": checks.to_json(),
        "lastRanAt": at.last.map(nightshift_domain::calendar::utc_text),
        "itemsSince": at.items_since,
        "due": live && at.due,
    })))
}

/// What a shift's page says beyond its records: every gate check with its attempts, and the
/// review summary. Agents' own logs count toward their shift.
///
/// # Errors
/// The shift's records cannot be read.
pub fn insight(
    project: &Path,
    shift: &Shift,
    agents: &[Shift],
) -> Result<(Vec<review::Check>, review::Review), RecordError> {
    let table = layout()?;
    let mut streams = event_streams(&table, &shift.dir)?;
    for agent in agents {
        for (name, stream) in event_streams(&table, &agent.dir)? {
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
    let punch = text(&in_folder(&table, &shift.dir, "punch-list")?)?;
    let checks = review::checks(punch.as_deref(), &shift.items, &merged.events);
    let receipts: Vec<(String, String)> = receipts_of(&table, project, &shift.dir)?
        .into_iter()
        .map(|(id, _, markdown)| (id, markdown))
        .collect();
    let receipts_dir = in_folder(&table, &shift.dir, "receipts")?;
    let mut mornings = Vec::new();
    for name in super::records::file_names(&receipts_dir, super::timeline::is_morning)? {
        mornings.extend(text(&receipts_dir.join(name))?);
    }
    let decisions = open_decisions(project, shift)?;
    let summary = review::review(&shift.items, &receipts, &checks, &decisions, &mornings);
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
    let at = |key: &str| in_folder(&table, &shift.dir, key);
    Ok(Some(shift_history::read_files(&shift_history::Files {
        usage: &at("usage")?,
        policy: &at("shift-policy")?,
        ended: &at("ended")?,
        finished: shift.state == ShiftState::Ended,
    })))
}

/// When a shift started and when an agent last worked on it, in epoch seconds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Worked {
    pub started: Option<i64>,
    pub last: Option<i64>,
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
    let never_started = shift.standing() == ShiftState::NotArmed
        && shift.elsewhere.is_none()
        && shift.last_work.is_none();
    if never_started {
        return Ok(Worked::default());
    }
    let paused = history.open().map_or(i64::MAX, |pause| pause.from);
    Ok(Worked {
        started: history.started.or(shift.first_session),
        last: shift
            .last_work
            .or(history.finished)
            .map(|at| at.min(paused)),
    })
}

/// The marker the live shift `name` of `project` keeps while it is at work.
///
/// # Errors
/// The layout names no place for it.
pub fn armed_marker(project: &Path, name: &str) -> Result<PathBuf, RecordError> {
    let table = layout()?;
    let dir = records_folder(project)
        .join(shared(&table, "shifts")?)
        .join(name);
    in_folder(&table, &dir, "armed")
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

/// The live `shift` where its own records are.
fn site_of(project: &Path, shift: &Shift) -> Result<Site, RecordError> {
    Site::open(project, None)
        .map(|site| site.for_shift(&shift.live_name))
        .map_err(|e| RecordError::Unreadable(format!("the layout table: {e:?}")))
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

/// A record a filed shift left open, and where it went when the shift was filed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Carried {
    pub kind: Carry,
    pub reference: Reference,
    /// The item it was in the shift's list; `None` for a decision or a snag.
    pub item_id: Option<String>,
    /// The id of the draft or the decision it is now; `None` for a snag, which has none.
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
        Carry::Snag => None,
        Carry::Item => by_name(),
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
    let parked = in_folder(&table, &shift.dir, "parked")?;
    for name in super::records::file_names(&parked, |n| n.ends_with(RECEIPT_SUFFIX))? {
        let file = parked.join(name);
        let left = text(&file)?.filter(|t| carry::is_reference(t));
        for reference in references(&left.unwrap_or_default()) {
            out.push(Carried::of(project, &file, Carry::Decision, reference)?);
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

/// A receipt's id, project-relative path, item and text.
///
/// # Errors
/// No such shift or receipt, or it cannot be read.
pub fn receipt(
    project: &Path,
    shift_id: &str,
    receipt_id: &str,
) -> Result<(ReceiptLink, String), RecordError> {
    let (shift, _) = one(project, shift_id)?;
    let link = shift
        .receipts
        .into_iter()
        .find(|r| r.id == receipt_id)
        .ok_or(RecordError::NotFound)?;
    let markdown = text(&receipt_file(&shift.dir, receipt_id)?)?.ok_or(RecordError::NotFound)?;
    Ok((link, markdown))
}

/// Where the shift in `dir` keeps the receipt `receipt_id`.
///
/// # Errors
/// The layout table cannot be read.
pub fn receipt_file(dir: &Path, receipt_id: &str) -> Result<PathBuf, RecordError> {
    Ok(in_folder(&layout()?, dir, "receipts")?.join(format!("{receipt_id}{RECEIPT_SUFFIX}")))
}

/// The type a receipts-relative image path is served as; `None` for a path that steps outside its
/// folder or names a type the app does not serve.
#[must_use]
pub fn image_type(path: &str) -> Option<&'static str> {
    if path.is_empty() || path.contains('\\') || path.contains('\0') || path.starts_with('/') {
        return None;
    }
    if path
        .split('/')
        .any(|p| p.is_empty() || p == "." || p == "..")
    {
        return None;
    }
    let extension = path.rsplit('.').next()?.to_ascii_lowercase();
    super::contract::entries("RECEIPT_IMAGE_TYPES")
        .iter()
        .find(|(k, _)| *k == extension)
        .map(|(_, v)| *v)
}

/// The timeline of a shift that is still in its place, drawn from its records; `None` where `file`,
/// the one drawn before, is the one to show, as for a shift in the archive.
fn timeline_now(project: &Path, shift_id: &str, file: &Path) -> Option<String> {
    let site = Site::open(project, Some(shift_id.to_owned())).ok()?;
    let is_its_own = nightshift_infra::receipts::dir(&site).join(TIMELINE_FILE) == file;
    is_its_own
        .then(|| receipts_index::timeline_now(&site))
        .flatten()
}

/// An image from the shift's receipts folder and its type.
///
/// # Errors
/// No such shift or image, a path the app does not serve, or an image too large to send.
pub fn image(
    project: &Path,
    shift_id: &str,
    path: &str,
) -> Result<(Vec<u8>, &'static str), RecordError> {
    let kind = image_type(path).ok_or(RecordError::NotFound)?;
    let dir = folder_of(project, shift_id)?.ok_or(RecordError::NotFound)?;
    let table = layout()?;
    let file = in_folder(&table, &dir, "receipts")?.join(path);
    if path == TIMELINE_FILE {
        if let Some(drawn) = timeline_now(project, shift_id, &file) {
            return Ok((drawn.into_bytes(), kind));
        }
    }
    let bytes = record_files::bytes(&file, number("RECEIPT_IMAGE_MAX_BYTES"))
        .map_err(|e| unreadable(&file, &e))?
        .ok_or(RecordError::NotFound)?;
    Ok((bytes, kind))
}

/// The branch a shift works on, who named it, and what the person said about its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Branch {
    pub name: String,
    pub named_by: NamedBy,
    pub instruction: Option<String>,
}

/// The branch `shift` works on; `None` for an agent and for a shift with no branch on record. A
/// workspace's repositories share one name.
///
/// # Errors
/// The shift's records cannot be read.
pub fn branch(shift: &Shift) -> Result<Option<Branch>, RecordError> {
    if shift.role != Role::Shift {
        return Ok(None);
    }
    let table = layout()?;
    let at = |key: &str| in_folder(&table, &shift.dir, key);
    let only = at("shift-worktree")?;
    let record = checkouts::records_in(only.parent().unwrap_or(&shift.dir))
        .into_iter()
        .next();
    let worktree = record.as_deref().and_then(on_record);
    let record = record.map(|file| text(&file)).transpose()?.flatten();
    let file = at("shift-branch")?;
    let Some(found) = records::shift_branch(record.as_deref(), text(&file)?.as_deref()) else {
        return Ok(None);
    };
    let name = worktree.map_or(found.branch, |w| w.branch);
    let (named_by, instruction) = shift_branch::named_by(&at("branch-choice")?, &file);
    Ok(Some(Branch {
        name,
        named_by,
        instruction,
    }))
}

/// The worktree the file `record` names, its branch under the name it has now.
fn on_record(record: &Path) -> Option<Worktree> {
    Worktree::read(record)
        .ok()
        .flatten()
        .filter(|w| !w.branch.is_empty())
}

/// What a shift changed on its branch since it started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diff {
    pub branch: String,
    pub base: String,
    pub stat: String,
    pub patch: String,
}

/// Why a shift shows no diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoDiff {
    /// The shift's records name no branch.
    NoBranch,
    /// Git could not read `branch` in `folder`; `why` is Git's own report.
    Unreadable {
        branch: String,
        folder: PathBuf,
        why: String,
    },
}

/// The shift's diff, or why there is none. A workspace's is that of each repository in turn, every
/// path under its repository's name.
///
/// # Errors
/// No such shift, or its records cannot be read.
pub fn diff(project: &Path, shift_id: &str) -> Result<Result<Diff, NoDiff>, RecordError> {
    let (shift, _) = one(project, shift_id)?;
    let table = layout()?;
    let only = in_folder(&table, &shift.dir, "shift-worktree")?;
    let runtime = only.parent().unwrap_or(&shift.dir);
    let several: Vec<PathBuf> = checkouts::records_in(runtime)
        .into_iter()
        .filter(|record| *record != only)
        .collect();
    if several.is_empty() {
        let worktree = text(&only)?;
        let branch = text(&in_folder(&table, &shift.dir, "shift-branch")?)?;
        return Ok(
            match records::shift_branch(worktree.as_deref(), branch.as_deref()) {
                Some(at) => diff_of(project, &named_now(at, &only), ""),
                None => Err(NoDiff::NoBranch),
            },
        );
    }
    let mut all: Option<Diff> = None;
    for record in several {
        let name = record
            .file_name()
            .map_or_default(|n| n.to_string_lossy().into_owned());
        let Some(at) = records::shift_branch(text(&record)?.as_deref(), None) else {
            continue;
        };
        let one = match diff_of(project, &named_now(at, &record), &name) {
            Ok(one) => one,
            Err(why) => return Ok(Err(why)),
        };
        let base = format!("{name} {}", one.base.chars().take(7).collect::<String>());
        let stat = format!("{name}\n{}", one.stat);
        match &mut all {
            None => all = Some(Diff { base, stat, ..one }),
            Some(sum) => {
                sum.base.push_str(", ");
                sum.base.push_str(&base);
                sum.stat.push('\n');
                sum.stat.push_str(&stat);
                sum.patch.push_str(&one.patch);
            }
        }
    }
    Ok(all.ok_or(NoDiff::NoBranch))
}

/// `at` with the name its branch has now, as the worktree the file `record` names is on it.
fn named_now(mut at: records::ShiftBranch, record: &Path) -> records::ShiftBranch {
    if let Some(w) = on_record(record) {
        at.branch = w.branch;
    }
    at
}

/// The diff of the branch `at`, with the paths in its patch under `repository` when it is named.
fn diff_of(project: &Path, at: &records::ShiftBranch, repository: &str) -> Result<Diff, NoDiff> {
    let cwd = at
        .checkout
        .as_deref()
        .map_or_else(|| project.to_path_buf(), PathBuf::from);
    // The whole of each answer: the person reads the full patch and an agent pages through it.
    let git = |args: &[&str]| -> Result<String, String> {
        nightshift_infra::git::exchange(&cwd, args, &[], |code| code == 0)
            .map(|(_, out)| String::from_utf8_lossy(&out).into_owned())
    };
    let read = || -> Result<Diff, String> {
        let base = match at.base.clone() {
            Some(b) => b,
            None => git(&["merge-base", "HEAD", &at.branch])?.trim().to_owned(),
        };
        let range = format!("{base}...{}", at.branch);
        let patch = if repository.is_empty() {
            git(&[PLAIN_DIFF.as_slice(), &[range.as_str()]].concat())?
        } else {
            let (from, to) = (
                format!("--src-prefix=a/{repository}/"),
                format!("--dst-prefix=b/{repository}/"),
            );
            git(&[PLAIN_DIFF.as_slice(), &[from.as_str(), &to, &range]].concat())?
        };
        Ok(Diff {
            branch: at.branch.clone(),
            base: base.clone(),
            stat: git(&["diff", "--no-color", "--stat", &range])?,
            patch,
        })
    };
    read().map_err(|why| NoDiff::Unreadable {
        branch: at.branch.clone(),
        folder: cwd.clone(),
        why,
    })
}

/// The name the actions on the shift `shift_id` take. A filed shift takes none: a live one that has its
/// name now is another shift.
///
/// # Errors
/// No such live shift, or its records cannot be read.
pub fn action_name(project: &Path, shift_id: &str) -> Result<String, RecordError> {
    let (shift, _) = one(project, shift_id)?;
    if shift.archive.is_some() {
        return Err(RecordError::NotFound);
    }
    Ok(shift.live_name)
}

/// Where the settings of the shift `shift_id`, or of the shift an agent's id belongs to, are read: by
/// its name while it works or can go on, and in its folder once it is done or filed.
///
/// # Errors
/// No such shift, or its records cannot be read.
pub fn settings_place(project: &Path, shift_id: &str) -> Result<Place, RecordError> {
    let (mut shift, _) = one(project, shift_id)?;
    if let Some(parent) = shift.parent_id.take() {
        shift = one(project, &parent)?.0;
    }
    let over = shift.archive.is_some() || shift.state == ShiftState::Ended;
    Ok(if over {
        Place::Over(shift.dir)
    } else {
        Place::Shift(shift.live_name)
    })
}

/// The Builder of one candidate, or one Judge, as the shift's page shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Competitor {
    pub number: usize,
    /// Who works it: the seat its records hold, else the one the item names.
    pub seat: String,
    /// `waiting` until it started, then `running`, `ended` or `stopped`.
    pub state: String,
    pub agent: Option<String>,
    pub branch: String,
    pub commits: String,
    /// Its own account, relative to the project, when it wrote one.
    pub account: Option<String>,
}

/// An item's competition: what it asks for, how each candidate stands, and every verdict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemCompetition {
    pub item_id: String,
    pub plan: nightshift_domain::competition::Plan,
    pub candidates: Vec<Competitor>,
    pub judges: Vec<Competitor>,
    pub verdicts: Vec<nightshift_domain::competition::Verdict>,
    /// The Judges' ballots and their count; `None` while no Judge was asked.
    pub judging: Option<nightshift_domain::judging::Judging>,
}

/// The competition of every item of the shift that has one. A candidate whose agent is gone shows
/// as the record kept it.
///
/// # Errors
/// The layout keeps no receipts folder.
pub fn competitions(project: &Path, shift: &Shift) -> Result<Vec<ItemCompetition>, RecordError> {
    use nightshift_infra::competition as on_disk;
    let folder = in_folder(&layout()?, &shift.dir, "receipts")?;
    // A filed shift has no live agents to read; its record says how each candidate ended.
    let site = shift
        .archive
        .is_none()
        .then(|| nightshift_infra::site::Site::open(project, Some(shift.live_name.clone())).ok())
        .flatten();
    Ok(shift
        .items
        .iter()
        .filter_map(|item| {
            let plan = item.competition.clone()?;
            let base = item.receipt_id.clone().or_else(|| {
                site.as_ref().map(|s| {
                    nightshift_infra::receipts::base(
                        s,
                        &format!("{}. {}", item.number, item.title),
                        Some(&item.id),
                    )
                })
            });
            let record = base
                .as_ref()
                .map_or_default(|b| on_disk::load(&folder.join(b).join(on_disk::FILE)));
            let live = |judges: bool| {
                site.as_ref()
                    .map_or_default(|s| on_disk::agents(s, &shift.live_name, &item.id, judges))
            };
            let now = live(false);
            let candidates = (1..=plan.count)
                .map(|n| {
                    let kept = record.candidates.iter().find(|l| l.number == n);
                    let account = base
                        .as_ref()
                        .map(|b| {
                            folder
                                .join(b)
                                .join(on_disk::account_name(u32::try_from(n).unwrap_or(0)))
                        })
                        .filter(|f| f.is_file())
                        .map(|f| relative(project, &f));
                    match (now.iter().find(|l| l.number as usize == n), kept) {
                        (Some(l), _) => Competitor {
                            number: n,
                            seat: l.seat.clone(),
                            state: l.state.word().to_owned(),
                            agent: Some(l.agent.clone()),
                            branch: l.branch.clone(),
                            commits: site.as_ref().map_or_default(|s| l.work(s).0),
                            account,
                        },
                        (None, Some(l)) => Competitor {
                            number: n,
                            seat: l.seat.clone(),
                            state: l.state.clone(),
                            agent: Some(l.agent.clone()).filter(|r| !r.is_empty()),
                            branch: l.branch.clone(),
                            commits: l.commits.clone(),
                            account,
                        },
                        (None, None) => Competitor {
                            number: n,
                            seat: plan.seats[n - 1].clone(),
                            state: "waiting".to_owned(),
                            agent: None,
                            branch: String::new(),
                            commits: String::new(),
                            account,
                        },
                    }
                })
                .collect();
            let judges = live(true)
                .into_iter()
                .map(|l| Competitor {
                    number: l.number as usize,
                    seat: l.seat,
                    state: l.state.word().to_owned(),
                    agent: Some(l.agent),
                    branch: String::new(),
                    commits: String::new(),
                    account: None,
                })
                .collect();
            Some(ItemCompetition {
                item_id: item.id.clone(),
                plan,
                candidates,
                judges,
                verdicts: record.verdicts,
                judging: record.judging,
            })
        })
        .collect())
}

/// One item's review record, with the receipt it is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemReview {
    pub item_id: String,
    pub receipt_id: String,
    pub review: nightshift_domain::review::Review,
}

/// The review record of every item of the shift that has a receipt; an item nobody commented on or
/// judged has an empty one.
///
/// # Errors
/// The layout keeps no receipts folder.
pub fn reviews(shift: &Shift) -> Result<Vec<ItemReview>, RecordError> {
    let folder = in_folder(&layout()?, &shift.dir, "receipts")?;
    Ok(shift
        .items
        .iter()
        .filter_map(|item| {
            let receipt_id = item.receipt_id.clone()?;
            let file = folder
                .join(&receipt_id)
                .join(nightshift_infra::reviews::FILE);
            Some(ItemReview {
                item_id: item.id.clone(),
                review: nightshift_infra::reviews::load(&file),
                receipt_id,
            })
        })
        .collect())
}
