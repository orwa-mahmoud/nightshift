//! A project's runs as the app shows them: every live and filed shift and its agents, read from
//! their records, and the actions a person takes on one, which go through the plugin's own verbs
//! so the records keep one writer.

use std::path::{Path, PathBuf};

use nightshift_domain::layout::{LayoutTable, FINDINGS_FILE, SEGMENTS_FILE, STATE_FOLDER};
use nightshift_domain::punch::ItemState;
use nightshift_domain::shift_history::History;
use nightshift_domain::shift_records::{
    self as records, AgentRole, Sender, ShiftItem, ShiftState, Tokens,
};
use nightshift_domain::shift_review as review;
use nightshift_infra::checkouts;
use nightshift_infra::{record_files, shift_history};
use serde_json::{json, Value};

pub use super::records::RunError;
use super::records::{
    agents_of, current_id, filed_shifts, in_folder, layout, present, relative, run_dir, shared,
    text, unreadable, Filed,
};

use super::contract::{number, value};

/// The receipts folder's own index, which is not a receipt.
const RECEIPTS_INDEX: &str = "README.md";
const RECEIPT_SUFFIX: &str = ".md";
const EVENT_STREAM_SUFFIX: &str = ".jsonl";

/// Which kind of run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Shift,
    Agent(AgentRole),
}

impl Role {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Shift => value("RUN_ROLES", "shift"),
            Self::Agent(AgentRole::Builder) => value("RUN_ROLES", "helper"),
            Self::Agent(AgentRole::Review(_)) => value("RUN_ROLES", "review"),
            Self::Agent(AgentRole::Candidate(_)) => value("RUN_ROLES", "attempt"),
            Self::Agent(AgentRole::Judge(_)) => value("RUN_ROLES", "judge"),
        }
    }

    /// The number of the candidate a Builder makes, or of a Judge; `None` for every other run.
    #[must_use]
    pub fn number(self) -> Option<u32> {
        match self {
            Self::Shift => None,
            Self::Agent(role) => role.number(),
        }
    }
}

/// What a file in a run's receipts folder is.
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

/// A receipt of the run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceiptLink {
    pub id: String,
    pub item_id: Option<String>,
    pub path: String,
    pub kind: ReceiptKind,
}

/// A finding or a file the run kept as evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvidenceLink {
    pub id: String,
    pub path: String,
    pub finding: bool,
}

/// A run's snag log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snags {
    pub path: String,
    pub entries: Vec<String>,
    pub filed: Option<(String, String)>,
}

/// A run's messages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thread {
    pub path: String,
    pub messages: Vec<(Sender, String, String)>,
}

/// A run's shift log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Log {
    pub path: String,
    pub lines: Vec<String>,
}

/// One run, read whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub id: String,
    /// The archive folder a filed run is in, as the layout named it; none for a live run.
    pub archive: Option<String>,
    /// The day a filed run was filed, or ended when its folder names no day.
    pub filed_on: Option<String>,
    pub role: Role,
    pub parent_id: Option<String>,
    pub item_id: Option<String>,
    pub state: ShiftState,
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
    /// The name `ns --shift` takes: the shift's folder, or `<shift>-<role>-<item>` for an agent. A
    /// filed run keeps the one it had while live, which its records name it by.
    pub run_name: String,
    /// The run's folder.
    pub dir: PathBuf,
}

impl Run {
    /// Items in `state`.
    #[must_use]
    pub fn count(&self, state: ItemState) -> usize {
        self.items.iter().filter(|i| i.state == state).count()
    }

    /// A live run that never started and holds no item: the empty list setup leaves, with nothing to show.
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
            .find(|i| i.state == ItemState::Open)
            .map(|i| i.id.as_str())
    }
}

/// Every plain file under `folder`, sorted.
fn files_under(folder: &Path) -> Result<Vec<PathBuf>, RunError> {
    fn walk(dir: &Path, found: &mut Vec<PathBuf>) -> Result<(), RunError> {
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

/// Who a run folder is before its records are read.
struct Identity {
    id: String,
    archive: Option<String>,
    filed_on: Option<String>,
    role: Role,
    parent_id: Option<String>,
    item_id: Option<String>,
    run_name: String,
}

/// The receipts of a run folder: `(id, project-relative path, text)`, by name.
fn receipts_of(
    table: &LayoutTable,
    project: &Path,
    dir: &Path,
) -> Result<Vec<(String, String, String)>, RunError> {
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

/// The files a run kept as evidence, under its receipts' folders and its evidence folder, and the
/// findings its findings file names, by id.
fn evidence_of(
    table: &LayoutTable,
    project: &Path,
    dir: &Path,
    receipts: &[(String, String, String)],
) -> Result<Vec<EvidenceLink>, RunError> {
    let at = |key: &str| -> Result<PathBuf, RunError> { in_folder(table, dir, key) };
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

fn load(
    table: &LayoutTable,
    project: &Path,
    dir: &Path,
    who: Identity,
    session_texts: &[String],
) -> Result<Run, RunError> {
    let at = |key: &str| -> Result<PathBuf, RunError> { in_folder(table, dir, key) };
    let receipts = receipts_of(table, project, dir)?;
    let evidence = evidence_of(table, project, dir, &receipts)?;

    let punch = text(&at("punch-list")?)?;
    let mut items = records::items(punch.as_deref());
    let receipt_ids: Vec<String> = receipts.iter().map(|(id, _, _)| id.clone()).collect();
    let links = records::link_receipts(&mut items, &receipt_ids);
    let pages = super::timeline::receipts_pages(table)?;
    let mut receipt_links: Vec<ReceiptLink> = links
        .into_iter()
        .zip(&receipts)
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
    receipt_links.sort_by(|a, b| a.id.cmp(&b.id));

    let segments = text(&at("usage")?.join(SEGMENTS_FILE))?;
    let (tokens, mut models) = records::segments(segments.as_deref());
    if models.is_empty() {
        models = records::worker_model(text(&at("worker-result")?)?.as_deref());
    }
    let read_with_path = |key: &str| -> Result<Option<(String, String)>, RunError> {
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
    let state = records::shift_state(
        markers,
        who.archive.is_some(),
        records::unfinished(items.iter().map(|i| i.state)),
    );
    let shift_name = records::agent_name_parts(&who.run_name)
        .map_or_else(|| who.run_name.clone(), |(s, _, _)| s);
    let sessions: Vec<&str> = session_texts.iter().map(String::as_str).collect();
    let (working_seconds, paused_seconds) =
        records::session_time(&sessions, &who.run_name, &shift_name);
    Ok(Run {
        title: records::punch_title(punch.as_deref())
            .or_else(|| who.item_id.clone())
            .unwrap_or_else(|| who.id.clone()),
        id: who.id,
        archive: who.archive,
        filed_on: who.filed_on,
        role: who.role,
        parent_id: who.parent_id,
        item_id: who.item_id,
        state,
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
        run_name: who.run_name,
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
    out: &mut Vec<Run>,
) -> Result<(), RunError> {
    if !records::is_shift_name(name) {
        return Ok(());
    }
    let archive = filed.map(|f| f.archive.as_str());
    let (called, filed_on) = match filed {
        Some(f) => (f.live_name(table)?, f.day(table)?),
        None => (name.to_owned(), None),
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
        role: Role::Shift,
        parent_id: None,
        item_id: None,
        run_name: called.clone(),
    };
    out.push(load(table, project, dir, who, &sessions)?);
    for (role, item, folder) in agents_of(dir)? {
        let run_name = records::agent_name(&called, role, &item);
        let who = Identity {
            id: records::listed_shift_id(archive, &records::agent_name(name, role, &item)),
            archive: archive.map(str::to_owned),
            filed_on: filed_on.clone(),
            role: Role::Agent(role),
            parent_id: Some(id.clone()),
            item_id: Some(item),
            run_name,
        };
        out.push(load(table, project, &folder, who, &sessions)?);
    }
    Ok(())
}

/// Every run of the project at `project`, live then filed, each agent titled by its item and
/// all sorted by id.
///
/// # Errors
/// The records are there but cannot be read.
pub fn all(project: &Path) -> Result<Vec<Run>, RunError> {
    let table = layout()?;
    let root = project.join(STATE_FOLDER);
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
        .filter_map(|run| {
            let parent = out.iter().find(|p| Some(&p.id) == run.parent_id.as_ref())?;
            let item = parent
                .items
                .iter()
                .find(|i| Some(&i.id) == run.item_id.as_ref())?;
            Some((run.id.clone(), item.title.clone()))
        })
        .collect();
    for (id, title) in titles {
        if let Some(run) = out.iter_mut().find(|r| r.id == id) {
            run.title = title;
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(out)
}

/// The run `id` and the agents that belong to it; an earlier id of a filed run names it too.
///
/// # Errors
/// No such run, or its records cannot be read.
pub fn one(project: &Path, id: &str) -> Result<(Run, Vec<Run>), RunError> {
    let id = &current_id(&layout()?, project, id)?;
    let mut all = all(project)?;
    let at = all
        .iter()
        .position(|r| r.id == *id)
        .ok_or(RunError::NotFound)?;
    let run = all.remove(at);
    let agents = all
        .into_iter()
        .filter(|r| r.parent_id.as_deref() == Some(id))
        .collect();
    Ok((run, agents))
}

/// The event streams of a run folder, each `(name, text)`; none when the run keeps no log.
fn event_streams(table: &LayoutTable, dir: &Path) -> Result<Vec<(String, String)>, RunError> {
    let folder = in_folder(table, dir, "events")?;
    let mut streams = Vec::new();
    for name in super::records::file_names(&folder, |n| n.ends_with(EVENT_STREAM_SUFFIX))? {
        if let Some(stream) = text(&folder.join(&name))? {
            streams.push((name, stream));
        }
    }
    Ok(streams)
}

/// The open decisions parked for `run`: those in its own folder, and those carried to the
/// project's inbox that name it.
fn open_decisions(project: &Path, run: &Run) -> Result<Vec<review::OpenDecision>, RunError> {
    let own = format!("{}/", relative(&project.join(STATE_FOLDER), &run.dir));
    let all = super::plans::all_decisions(project).map_err(|e| match e {
        super::plans::PlansError::Unreadable(why) => RunError::Unreadable(why),
        other => RunError::Unreadable(format!("the decisions of {}: {other:?}", run.id)),
    })?;
    Ok(all
        .into_iter()
        .filter(|d| d.status == super::plans::OPEN && !d.notice)
        .filter(|d| {
            d.path.starts_with(&own)
                || (d.path.starts_with(super::plans::DECISIONS_DIR) && d.run == run.run_name)
        })
        .map(|d| review::OpenDecision {
            id: d.id,
            title: d.title,
            item: d.item,
        })
        .collect())
}

/// When the run's checks run and where they stand, for its page: the cadence, when they last ran,
/// how many items are done since, and whether they are due. `None` when the run leaves the cadence
/// to words of its own, or names no check.
///
/// # Errors
/// The run's records cannot be read.
pub fn checking(project: &Path, run: &Run) -> Result<Option<Value>, RunError> {
    let table = layout()?;
    let punch = text(&in_folder(&table, &run.dir, "punch-list")?)?.unwrap_or_default();
    let gates = nightshift_domain::morning_read::gate_commands(&punch);
    let site = nightshift_infra::site::Site::open(project, None)
        .map_err(|e| RunError::Unreadable(format!("the layout table: {e:?}")))?
        .for_shift(&run.run_name);
    let Some(checks) = nightshift_infra::pulse::checks::checks_of(&site, &punch) else {
        return Ok(None);
    };
    if gates.is_empty() {
        return Ok(None);
    }
    let events = nightshift_domain::events::merge(&event_streams(&table, &run.dir)?).events;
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
    let live = run.state == ShiftState::Armed;
    Ok(Some(json!({
        "checks": checks.to_json(),
        "lastRanAt": at.last.map(nightshift_domain::calendar::utc_text),
        "itemsSince": at.items_since,
        "due": live && at.due,
    })))
}

/// What a run's page says beyond its records: every gate check with its attempts, and the
/// review summary. Agents' own logs count toward their shift.
///
/// # Errors
/// The run's records cannot be read.
pub fn insight(
    project: &Path,
    run: &Run,
    agents: &[Run],
) -> Result<(Vec<review::Check>, review::Review), RunError> {
    let table = layout()?;
    let mut streams = event_streams(&table, &run.dir)?;
    for agent in agents {
        for (name, stream) in event_streams(&table, &agent.dir)? {
            streams.push((format!("{}/{name}", agent.run_name), stream));
        }
    }
    let merged = nightshift_domain::events::merge(&streams);
    for line in &merged.unreadable {
        eprintln!(
            "ns ui: a line of the event log of shift {} is not an event: {line}",
            run.id
        );
    }
    let punch = text(&in_folder(&table, &run.dir, "punch-list")?)?;
    let checks = review::checks(punch.as_deref(), &run.items, &merged.events);
    let receipts: Vec<(String, String)> = receipts_of(&table, project, &run.dir)?
        .into_iter()
        .map(|(id, _, markdown)| (id, markdown))
        .collect();
    let receipts_dir = in_folder(&table, &run.dir, "receipts")?;
    let mut mornings = Vec::new();
    for name in super::records::file_names(&receipts_dir, super::timeline::is_morning)? {
        mornings.extend(text(&receipts_dir.join(name))?);
    }
    let decisions = open_decisions(project, run)?;
    let summary = review::review(&run.items, &receipts, &checks, &decisions, &mornings);
    Ok((checks, summary))
}

/// When a shift started, left its work and went on; `None` for an agent, whose shift has it.
///
/// # Errors
/// The layout names no place for the records.
pub fn history(run: &Run) -> Result<Option<History>, RunError> {
    if run.role != Role::Shift {
        return Ok(None);
    }
    let table = layout()?;
    let at = |key: &str| in_folder(&table, &run.dir, key);
    Ok(Some(shift_history::read_files(&shift_history::Files {
        usage: &at("usage")?,
        policy: &at("shift-policy")?,
        ended: &at("ended")?,
        finished: run.state == ShiftState::Ended,
    })))
}

/// A receipt's id, project-relative path, item and text.
///
/// # Errors
/// No such run or receipt, or it cannot be read.
pub fn receipt(
    project: &Path,
    run_id: &str,
    receipt_id: &str,
) -> Result<(ReceiptLink, String), RunError> {
    let (run, _) = one(project, run_id)?;
    let link = run
        .receipts
        .into_iter()
        .find(|r| r.id == receipt_id)
        .ok_or(RunError::NotFound)?;
    let table = layout()?;
    let file =
        in_folder(&table, &run.dir, "receipts")?.join(format!("{receipt_id}{RECEIPT_SUFFIX}"));
    let markdown = text(&file)?.ok_or(RunError::NotFound)?;
    Ok((link, markdown))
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

/// An image from the run's receipts folder and its type.
///
/// # Errors
/// No such run or image, a path the app does not serve, or an image too large to send.
pub fn image(
    project: &Path,
    run_id: &str,
    path: &str,
) -> Result<(Vec<u8>, &'static str), RunError> {
    let kind = image_type(path).ok_or(RunError::NotFound)?;
    let dir = run_dir(project, run_id)?.ok_or(RunError::NotFound)?;
    let table = layout()?;
    let file = in_folder(&table, &dir, "receipts")?.join(path);
    let bytes = record_files::bytes(&file, number("RECEIPT_IMAGE_MAX_BYTES"))
        .map_err(|e| unreadable(&file, &e))?
        .ok_or(RunError::NotFound)?;
    Ok((bytes, kind))
}

/// What a run changed on its branch since it started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diff {
    pub branch: String,
    pub base: String,
    pub stat: String,
    pub patch: String,
}

/// Why a run shows no diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoDiff {
    /// The run's records name no branch.
    NoBranch,
    /// Git could not read `branch` in `folder`; `why` is Git's own report.
    Unreadable {
        branch: String,
        folder: PathBuf,
        why: String,
    },
}

/// The run's diff, or why there is none. A workspace's is that of each repository in turn, every
/// path under its repository's name.
///
/// # Errors
/// No such run, or its records cannot be read.
pub fn diff(project: &Path, run_id: &str) -> Result<Result<Diff, NoDiff>, RunError> {
    let (run, _) = one(project, run_id)?;
    let table = layout()?;
    let only = in_folder(&table, &run.dir, "shift-worktree")?;
    let runtime = only.parent().unwrap_or(&run.dir);
    let several: Vec<PathBuf> = checkouts::records_in(runtime)
        .into_iter()
        .filter(|record| *record != only)
        .collect();
    if several.is_empty() {
        let worktree = text(&only)?;
        let branch = text(&in_folder(&table, &run.dir, "shift-branch")?)?;
        return Ok(
            match records::shift_branch(worktree.as_deref(), branch.as_deref()) {
                Some(at) => diff_of(project, &at, ""),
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
        let one = match diff_of(project, &at, &name) {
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
            git(&["diff", &range])?
        } else {
            let (from, to) = (
                format!("--src-prefix=a/{repository}/"),
                format!("--dst-prefix=b/{repository}/"),
            );
            git(&["diff", &from, &to, &range])?
        };
        Ok(Diff {
            branch: at.branch.clone(),
            base: base.clone(),
            stat: git(&["diff", "--stat", &range])?,
            patch,
        })
    };
    read().map_err(|why| NoDiff::Unreadable {
        branch: at.branch.clone(),
        folder: cwd.clone(),
        why,
    })
}

/// The name the actions on the run `run_id` take. A filed run takes none: a live one that has its
/// name now is another shift.
///
/// # Errors
/// No such live run, or its records cannot be read.
pub fn action_name(project: &Path, run_id: &str) -> Result<String, RunError> {
    let (run, _) = one(project, run_id)?;
    if run.archive.is_some() {
        return Err(RunError::NotFound);
    }
    Ok(run.run_name)
}

/// One lane of an item's attempts as the run page shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttemptLane {
    pub number: usize,
    /// Who works it: the seat its run recorded, else the one the item names.
    pub seat: String,
    /// `waiting` until its run exists, then `running`, `ended` or `stopped`.
    pub state: String,
    pub run: Option<String>,
    pub branch: String,
    pub commits: String,
    /// Its own account, relative to the project, when it wrote one.
    pub account: Option<String>,
}

/// An item's several attempts: what it asks for, how each lane stands, and every verdict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemAttempts {
    pub item_id: String,
    pub plan: nightshift_domain::competition::Plan,
    pub lanes: Vec<AttemptLane>,
    pub judges: Vec<AttemptLane>,
    pub verdicts: Vec<nightshift_domain::competition::Verdict>,
    /// The Judges' ballots and their count; `None` while no Judge was asked.
    pub judging: Option<nightshift_domain::judging::Judging>,
}

/// The attempts of every item of the run that asks for several. A lane whose run is gone shows
/// as the record kept it.
///
/// # Errors
/// The layout keeps no receipts folder.
pub fn attempts(project: &Path, run: &Run) -> Result<Vec<ItemAttempts>, RunError> {
    use nightshift_infra::competition as on_disk;
    let folder = in_folder(&layout()?, &run.dir, "receipts")?;
    // A filed run has no live agents to read; its record says how each lane ended.
    let site = run
        .archive
        .is_none()
        .then(|| nightshift_infra::site::Site::open(project, Some(run.run_name.clone())).ok())
        .flatten();
    Ok(run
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
                    .map_or_default(|s| on_disk::agents(s, &run.run_name, &item.id, judges))
            };
            let now = live(false);
            let lanes = (1..=plan.count)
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
                        (Some(l), _) => AttemptLane {
                            number: n,
                            seat: l.seat.clone(),
                            state: l.state.word().to_owned(),
                            run: Some(l.agent.clone()),
                            branch: l.branch.clone(),
                            commits: l.commits.clone(),
                            account,
                        },
                        (None, Some(l)) => AttemptLane {
                            number: n,
                            seat: l.seat.clone(),
                            state: l.state.clone(),
                            run: Some(l.agent.clone()).filter(|r| !r.is_empty()),
                            branch: l.branch.clone(),
                            commits: l.commits.clone(),
                            account,
                        },
                        (None, None) => AttemptLane {
                            number: n,
                            seat: plan.seats[n - 1].clone(),
                            state: "waiting".to_owned(),
                            run: None,
                            branch: String::new(),
                            commits: String::new(),
                            account,
                        },
                    }
                })
                .collect();
            let judges = live(true)
                .into_iter()
                .map(|l| AttemptLane {
                    number: l.number as usize,
                    seat: l.seat,
                    state: l.state.word().to_owned(),
                    run: Some(l.agent),
                    branch: String::new(),
                    commits: String::new(),
                    account: None,
                })
                .collect();
            Some(ItemAttempts {
                item_id: item.id.clone(),
                plan,
                lanes,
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

/// The review record of every item of the run that has a receipt; an item nobody commented on or
/// judged has an empty one.
///
/// # Errors
/// The layout keeps no receipts folder.
pub fn reviews(run: &Run) -> Result<Vec<ItemReview>, RunError> {
    let folder = in_folder(&layout()?, &run.dir, "receipts")?;
    Ok(run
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
