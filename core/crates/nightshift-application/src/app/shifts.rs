//! A project's shifts as the app shows them: every live and filed shift and its agents, read from
//! their records, and the actions a person takes on one, which go through the plugin's own verbs
//! so the records keep one writer.

mod branch;
mod carried;
mod pages;
mod papers;
mod past;
mod reviewed;
mod telling;

use crate::record::snags;
use std::path::{Path, PathBuf};

use crate::at_once;
use crate::crew::helpers;
use crate::kept::Kept;
use crate::planning::plan_choice;
use crate::project::site::Site;
use crate::project::workspace::records_folder;
use crate::record::record_files;
use crate::rules::settings_view::Place;
use crate::shift::gate_usage::InHand;
use crate::shift::leaving::Staying;
use crate::system::clock;
use crate::system::process::Processes;
pub use branch::{branch, diff, Branch, Diff, NoDiff};
pub use carried::{carried, Carried};
use nightshift_domain::fits::SHIFT;
use nightshift_domain::layout::{shift_dir, LayoutTable, SEGMENTS_FILE};
use nightshift_domain::leaving::Why;
use nightshift_domain::model_work::{self, ModelWork};
use nightshift_domain::plan_edit;
use nightshift_domain::plan_records::Decision;
use nightshift_domain::punch::ItemState;
use nightshift_domain::session_spend::{self, RanOn};
use nightshift_domain::shift_history::Stretch;
use nightshift_domain::shift_records::{
    self as records, AgentRole, Sender, SessionTime, ShiftItem, ShiftState, Tokens,
};
use nightshift_domain::shift_review as review;
pub use pages::{clip, clip_type, image, image_type, receipt, receipt_file, ClipSent};
pub use reviewed::{
    agent_reviews, competitions, review_rounds, reviews, AgentReview, Competitor, ItemCompetition,
    ItemReview, ReviewRounds,
};
use serde_json::{json, Value};
use telling::tell_now;

use super::contract::value;
pub use super::records::RecordError;
use super::records::{
    agents_of, current_id, filed_shifts, in_folder, layout, list_text, present, relative, shared,
    text, unreadable, Filed,
};
use papers::{evidence_of, last_work_in, receipt_links, receipts_of};
use past::event_streams;

pub use papers::{EvidenceLink, ReceiptKind, ReceiptLink};
pub use past::{history, insight, left_work, standing_pause, worked, LeftWork, Worked};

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

/// One finding of a shift's snag log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnagEntry {
    /// The id of its file, or the one worked out from its words while it is a line of the log.
    pub id: String,
    /// The id of the item it was found on; none when it names none of the shift.
    pub item: Option<String>,
    /// The bullet as one line, without its mark.
    pub text: String,
    pub title: String,
    /// What the log says after the title, as written.
    pub evidence: String,
    /// How it was settled, as the log writes it; none while it is open.
    pub disposition: Option<String>,
    /// The day it was found, as `YYYY-MM-DD`; empty when the log gives none.
    pub day: String,
    /// The file that holds it, relative to the project: its own, or the log.
    pub path: String,
}

/// A shift's snag log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snags {
    pub path: String,
    pub entries: Vec<SnagEntry>,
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
    /// Why nobody works it although it is armed: whoever did is gone.
    pub gone: Option<Why>,
    /// When its work stopped, while it is armed and neither it nor an agent of it works.
    pub idle_since: Option<i64>,
    /// Who still works on it although it was told to stop, an agent by its id.
    pub stopping: Vec<Staying>,
    /// The ids of the items somebody works on now, in list order.
    pub in_hand: Vec<String>,
    /// How many subagents work inside its sessions now that no record names.
    pub subagents: usize,
    pub title: String,
    pub items: Vec<ShiftItem>,
    /// Its punch list, inside the project; none when it has none.
    pub punch_list: Option<String>,
    pub receipts: Vec<ReceiptLink>,
    pub evidence: Vec<EvidenceLink>,
    pub snags: Option<Snags>,
    pub messages: Option<Thread>,
    pub shift_log: Option<Log>,
    pub tokens: Tokens,
    pub models: Vec<RanOn>,
    /// What each model did on it: its own work, and for a shift that of the agents noticed beside it.
    /// Its Builders, Reviewers and Judges have theirs.
    pub work: Vec<ModelWork>,
    pub working_seconds: u64,
    pub paused_seconds: u64,
    /// Each of its own sessions that says when it ran and how long it was paused.
    pub sessions: Vec<Stretch>,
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
    /// Adds the time of what is in hand, which its receipts say only once it is done: `own`, and what
    /// each of its `agents` holds.
    fn count_in_hand(&mut self, own: Option<InHand>, agents: impl IntoIterator<Item = InHand>) {
        if let Some(spend) = own.as_ref().and_then(|own| session_spend::parse(&own.line)) {
            model_work::add_session(&mut self.work, &spend);
        }
        let held = own.into_iter().chain(agents);
        for spend in held.filter_map(|own| session_spend::parse(&own.line)) {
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
            ShiftState::Stopped if self.is_ticked_off() => ShiftState::Ended,
            state => state,
        }
    }

    /// Whether it is over, so that nobody goes on with its work.
    #[must_use]
    pub fn is_over(&self) -> bool {
        self.archive.is_some() || self.standing() == ShiftState::Ended
    }

    /// Whether it is a shift at work, whose times run on while its records stand.
    fn is_at_work(&self) -> bool {
        self.role == Role::Shift && self.state == ShiftState::Armed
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

/// The text of the shift's punch list. None when it has none, or when it cannot be read, which is
/// logged.
#[must_use]
pub fn punch_text(project: &Path, shift: &Shift) -> Option<String> {
    let file = project.join(shift.punch_list.as_ref()?);
    crate::shift::punch_file::read(&file)
        .map_err(|e| {
            eprintln!(
                "ns ui: the punch list {} could not be read: {e:?}",
                file.display()
            );
        })
        .ok()
}

/// The names of the parts the shift's items may carry beyond the ones every item can: those the
/// plan item template they were written by adds. None when there is no template, or when it cannot
/// be read, which is logged and leaves those lines with the rest of what the item says.
#[must_use]
pub fn item_parts(project: &Path, shift: &Shift) -> Vec<String> {
    let read = || -> Result<Vec<String>, String> {
        let site = Site::open(project, None).map_err(|e| format!("the layout table: {e:?}"))?;
        let Some(file) = plan_choice::shift_item_template_file(&site, &shift.dir)? else {
            return Ok(Vec::new());
        };
        let text = crate::system::fs::read_to_string(&file)
            .map_err(|e| format!("{} could not be read: {e:?}", file.display()))?;
        Ok(plan_edit::template_own_parts(&text))
    };
    read().unwrap_or_else(|why| {
        eprintln!(
            "ns ui: the plan item template of the shift {}: {why}",
            shift.live_name
        );
        Vec::new()
    })
}

/// The shifts read before, each with its agents, by the project and the shift's folder.
static READ: Kept<(PathBuf, PathBuf), Vec<Shift>> = Kept::new();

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

/// Where the first layout kept the snag log, in the folder it was filed in.
const FIRST_SNAG_LOG: &str = "snag-log.md";

/// The snag log of the shift `who` in `dir`; `None` when it keeps none.
fn snags_in(
    table: &LayoutTable,
    project: &Path,
    dir: &Path,
    who: &Identity,
) -> Result<Option<Snags>, RecordError> {
    let mut file = in_folder(table, dir, "snag-log")?;
    let mut log = snags::text(&file).map_err(|e| unreadable(&file, &e))?;
    if log.is_none() && who.archive.is_some() {
        // A folder filed before the inbox existed keeps its snag log beside its list.
        file = dir.join(FIRST_SNAG_LOG);
        log = snags::text(&file).map_err(|e| unreadable(&file, &e))?;
    }
    let Some(log) = log else {
        return Ok(None);
    };
    let list = list_text(&in_folder(table, dir, "punch-list")?)?.unwrap_or_default();
    let items = nightshift_domain::punch::items(&list);
    let entries = snags::logged(&who.live_name, &file)
        .map_err(|e| unreadable(&file, &e))?
        .into_iter()
        .map(|one| SnagEntry {
            item: snags::found_on(&items, &one.item, &one.finding.text)
                .map(|item| item.id.clone())
                .filter(|id| !id.is_empty()),
            id: one.finding.finding.id,
            text: one.finding.text,
            title: one.finding.finding.title,
            evidence: one.finding.finding.evidence,
            disposition: one.finding.disposition,
            day: one.finding.finding.day,
            path: relative(project, &one.file),
        })
        .collect();
    Ok(Some(Snags {
        path: relative(project, &file),
        entries,
        filed: records::snags_filed(&log),
    }))
}

/// The sessions of a shift and its agents, read once for all of them.
struct Sessions<'a> {
    times: Vec<records::Session>,
    lines: Vec<(&'a str, session_spend::Spend)>,
}

impl<'a> Sessions<'a> {
    fn read(lines: Vec<&'a str>) -> Self {
        Self {
            times: records::sessions(&lines),
            lines: lines
                .into_iter()
                .filter_map(|line| Some((line, session_spend::parse(line)?)))
                .collect(),
        }
    }

    /// Whether a session names the agent called `name`.
    fn tell_of(&self, name: &str) -> bool {
        SessionTime::by_agent(&self.times, name) != SessionTime::default()
    }

    /// The lines of the shift or the agent called `name`.
    fn of(&self, name: &str) -> Vec<&'a str> {
        self.lines
            .iter()
            .filter(|(_, session)| session.is_of(name))
            .map(|(line, _)| *line)
            .collect()
    }
}

/// The last moment of work: the `recorded` one, else where the last session ends. A finished shift
/// also worked up to there, whatever closed it.
fn last_moment(state: ShiftState, recorded: Option<i64>, session: Option<i64>) -> Option<i64> {
    if state == ShiftState::Ended {
        recorded.max(session)
    } else {
        recorded.or(session)
    }
}

fn load(
    table: &LayoutTable,
    project: &Path,
    dir: &Path,
    who: Identity,
    worked: &Sessions,
) -> Result<Shift, RecordError> {
    let at = |key: &str| -> Result<PathBuf, RecordError> { in_folder(table, dir, key) };
    let receipts = receipts_of(table, project, dir)?;
    let evidence = evidence_of(table, project, dir, &receipts)?;

    let punch_file = at("punch-list")?;
    let punch = list_text(&punch_file)?;
    let mut items = records::items(punch.as_deref());
    // The list read as one text holds its items in the order of their files.
    for (item, file) in items
        .iter_mut()
        .zip(crate::shift::punch_file::item_files(&punch_file))
    {
        item.path = Some(relative(project, &file));
    }
    let receipt_links = receipt_links(table, dir, &who.live_name, &receipts, &mut items)?;

    let segments = text(&at("usage")?.join(SEGMENTS_FILE))?;
    let (_, mut models) = records::segments(segments.as_deref());
    let result = text(&at("worker-result")?)?;
    if models.is_empty() {
        models = records::worker_model(result.as_deref());
    }
    let read_with_path = |key: &str| -> Result<Option<(String, String)>, RecordError> {
        let file = at(key)?;
        Ok(text(&file)?.map(|t| (t, relative(project, &file))))
    };
    let snags = snags_in(table, project, dir, &who)?;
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
    let own = worked.of(&who.live_name);
    let is_told = worked.tell_of(&who.live_name);
    let worked = match who.role {
        Role::Shift => SessionTime::by_shift(&worked.times),
        Role::Agent(_) if is_told => SessionTime::by_agent(&worked.times, &who.live_name),
        // An agent whose program ran no hook of Nightshift's wrote no session.
        Role::Agent(_) => SessionTime::by_worker(result.as_deref().unwrap_or_default()),
    };
    let kept: Vec<String> = segments.into_iter().collect();
    let tokens = session_spend::whole(&kept, &own);
    let sessions = Stretch::of_lines(&own);
    let last_work = last_moment(state, last_work_in(table, dir)?, worked.last);
    let beside = match who.role {
        Role::Agent(_) if !is_told => worked.working,
        _ => 0,
    };
    let started_on = records::worker_model(result.as_deref());
    let mut work = model_work::of_run(&kept, &own, beside, &started_on);
    if who.role == Role::Shift {
        // One whose end nobody saw is counted to the last moment of a shift that is over.
        let last = (state != ShiftState::Armed).then(|| last_work.unwrap_or(0));
        let noticed = helpers::kept_in(&at(helpers::RECORDS)?, &at("shift-log")?)?;
        model_work::add_helpers(&mut work, &noticed, last.unwrap_or_else(clock::epoch_now));
    }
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
        gone: None,
        stopping: Vec::new(),
        idle_since: None,
        in_hand: Vec::new(),
        subagents: 0,
        items,
        punch_list: punch.as_ref().map(|_| relative(project, &punch_file)),
        receipts: receipt_links,
        evidence,
        snags,
        messages,
        shift_log,
        tokens,
        models: RanOn::of(models, &own),
        work,
        working_seconds: worked.working,
        paused_seconds: worked.paused,
        sessions,
        first_session: worked.first,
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
) -> Result<Vec<Shift>, RecordError> {
    if !records::is_shift_name(name) {
        return Ok(Vec::new());
    }
    let archive = filed.map(|f| f.archive.as_str());
    let (called, filed_on, ordered_on) = match filed {
        Some(f) => (f.live_name(table)?, f.archived_on(), f.day(table)?),
        None => (name.to_owned(), None, None),
    };
    let id = records::listed_shift_id(archive, name);
    // An agent writes its sessions into its shift's receipts, so both read them from there.
    let receipts = receipts_of(table, project, dir)?;
    let lines: Vec<String> = receipts
        .iter()
        .map(|(_, _, text)| nightshift_domain::receipt_sessions::session_data(text))
        .collect();
    let worked = Sessions::read(lines.iter().flat_map(|data| data.lines()).collect());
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
    let mut shift = load(table, project, dir, who, &worked)?;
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
        let agent = load(table, project, &folder, who, &worked)?;
        shift.last_work = shift.last_work.max(agent.last_work);
        // The shift's own time counts what its agents worked, and no session told it of this one.
        if !worked.tell_of(&agent.live_name) {
            shift.working_seconds += agent.working_seconds;
        }
        its_agents.push(agent);
    }
    let mut out = vec![shift];
    out.append(&mut its_agents);
    Ok(out)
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
    let mut out = those(project, &folders_of(project, |_| true)?)?;
    tell_now(project, &mut out, processes);
    Ok(out)
}

/// [`all`] as the records alone tell them, for an answer that needs nothing of what only this
/// computer says of a shift now: who works it, and what is in hand.
///
/// # Errors
/// As [`all`].
pub fn recorded(project: &Path) -> Result<Vec<Shift>, RecordError> {
    those(project, &folders_of(project, |_| true)?)
}

/// The ids of the shifts of the project at `project` that are not over, also of those that wait or are
/// stopped, since someone may go on with them.
///
/// # Errors
/// As [`all`].
pub fn open(project: &Path) -> Result<Vec<String>, RecordError> {
    let mut live = folders_of(project, |_| true)?;
    live.retain(|(_, _, filed)| filed.is_none());
    Ok(those(project, &live)?
        .into_iter()
        .filter(|shift| shift.role == Role::Shift && !shift.is_over())
        .map(|shift| shift.id)
        .collect())
}

/// The folder of each shift at work in the project at `project`, which holds those of its agents.
///
/// # Errors
/// The layout table cannot be read.
pub fn folders_at_work(project: &Path) -> Result<Vec<PathBuf>, RecordError> {
    let site = super::computer_use::opened(project, None)?;
    let root = site.state().root();
    Ok(site
        .planned_shifts()
        .into_iter()
        .filter(|name| site.for_shift(name).is_live())
        .filter_map(|name| shift_dir(site.state(), &name))
        .map(|dir| root.join(dir))
        .collect())
}

/// The folder of a shift and its name, and where it was filed.
type Folder = (PathBuf, String, Option<Filed>);

/// The folders of the shifts whose id `wanted` takes.
fn folders_of(project: &Path, wanted: impl Fn(&str) -> bool) -> Result<Vec<Folder>, RecordError> {
    let table = layout()?;
    let root = records_folder(project);
    if !record_files::is_folder(&root).map_err(|e| unreadable(&root, &e))? {
        return Ok(Vec::new());
    }
    let live = root.join(shared(table, "shifts")?);
    let mut folders: Vec<Folder> = record_files::entries(&live)
        .map_err(|e| unreadable(&live, &e))?
        .0
        .into_iter()
        .map(|name| (live.join(&name), name, None))
        .collect();
    folders.extend(
        filed_shifts(table, project)?
            .into_iter()
            .map(|f| (f.dir.clone(), f.name.clone(), Some(f))),
    );
    folders.retain(|(_, name, filed)| {
        let archive = filed.as_ref().map(|f| f.archive.as_str());
        wanted(&records::listed_shift_id(archive, name))
    });
    Ok(folders)
}

/// The shifts in `folders`, each with its agents.
fn those(project: &Path, folders: &[Folder]) -> Result<Vec<Shift>, RecordError> {
    let table = layout()?;
    let mut out = Vec::new();
    for read in at_once::each(folders, |(dir, name, filed)| {
        let of = (project.to_path_buf(), dir.clone());
        READ.or_read(
            of,
            dir,
            |read| !read.iter().any(Shift::is_at_work),
            || shift_and_agents(table, project, dir, name, filed.as_ref()),
        )
    }) {
        out.append(&mut read?);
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

/// The shift `id` and the agents that belong to it; an earlier id of a filed shift names it too.
///
/// # Errors
/// No such shift, or its records cannot be read.
pub fn one(project: &Path, id: &str) -> Result<(Shift, Vec<Shift>), RecordError> {
    let id = &current_id(layout()?, project, id)?;
    // An agent's id opens with its shift's.
    let holds = |shift: &str| {
        id.strip_prefix(shift)
            .is_some_and(|agent| agent.is_empty() || agent.starts_with('-'))
    };
    let folders = folders_of(project, holds)?;
    for (dir, ..) in &folders {
        crate::kept::look_again(dir);
    }
    let mut all = those(project, &folders)?;
    tell_now(project, &mut all, &Processes::listed_once());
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

/// Every decision of the project that waits for an answer, live and filed.
///
/// # Errors
/// The decisions cannot be read.
pub fn undecided(project: &Path) -> Result<Vec<Decision>, RecordError> {
    let mut all = super::plans::recorded_decisions(project).map_err(|e| match e {
        super::plans::PlansError::Unreadable(why) => RecordError::Unreadable(why),
        other => {
            RecordError::Unreadable(format!("the decisions of {}: {other:?}", project.display()))
        }
    })?;
    all.retain(|d| d.state.is_open());
    Ok(all)
}

/// Those of `undecided` that were parked for `shift`.
fn open_decisions(
    project: &Path,
    shift: &Shift,
    undecided: &[Decision],
) -> Vec<review::OpenDecision> {
    parked_for(project, shift, undecided)
        .map(|d| review::OpenDecision {
            id: d.id.clone(),
            title: d.title.clone(),
            item: d.item.clone(),
        })
        .collect()
}

/// When the shift's checks run and where they stand, for its page: the cadence, when they last ran,
/// how many items are done since, and whether they are due. `None` when the shift leaves the cadence
/// to words of its own, or names no check though it asks for some.
///
/// # Errors
/// The shift's records cannot be read.
pub fn checking(project: &Path, shift: &Shift) -> Result<Option<Value>, RecordError> {
    let table = layout()?;
    let punch = list_text(&in_folder(table, &shift.dir, "punch-list")?)?.unwrap_or_default();
    let gates = nightshift_domain::morning_read::gate_commands(&punch);
    let site = site_of(project, shift)?;
    let Some(checks) = crate::host::pulse::checks::checks_of(&site, &punch) else {
        return Ok(None);
    };
    // With no check named there is no cadence to tell, except that none was asked for.
    if gates.is_empty() && checks != nightshift_domain::shift_choices::Checks::Never {
        return Ok(None);
    }
    let events = nightshift_domain::events::merge(&event_streams(table, &shift.dir)?).events;
    let ticked: Vec<String> = nightshift_domain::punch::items(&punch)
        .into_iter()
        .filter(|i| i.state == ItemState::Ticked)
        .map(|i| i.label)
        .collect();
    let now = crate::system::clock::epoch_now();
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

/// The marker the live shift `name` of `project` keeps while it is at work.
///
/// # Errors
/// The layout names no place for it.
pub fn armed_marker(project: &Path, name: &str) -> Result<PathBuf, RecordError> {
    let table = layout()?;
    let dir = records_folder(project)
        .join(shared(table, "shifts")?)
        .join(name);
    in_folder(table, &dir, "armed")
}

/// The live `shift` where its own records are.
fn site_of(project: &Path, shift: &Shift) -> Result<Site, RecordError> {
    Site::open(project, None)
        .map(|site| site.for_shift(&shift.live_name))
        .map_err(|e| RecordError::Unreadable(format!("the layout table: {e:?}")))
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
    let over = shift.archive.is_some() || shift.standing() == ShiftState::Ended;
    Ok(if over {
        Place::Over(shift.dir)
    } else {
        Place::Shift(shift.live_name)
    })
}

/// The profile the shift holds, as its page reads it; null when it named none.
#[must_use]
pub fn held_profile(project: &Path, shift: &Shift) -> serde_json::Value {
    crate::app::plans::profile_json(project, &shift.dir)
}
