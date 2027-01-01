//! The control room: what runs on the whole computer now, whom it belongs to, and the last hour of
//! it. What it reads is kept in memory and nothing is written for it.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use nightshift_domain::computer_use::{Process, Reading};
use nightshift_domain::control_room::{rest, Conversation, Doing, Group, Line, Owner};
use serde_json::{json, Value};

use crate::host::accounts::{self, Settings};
use crate::host::host_adapter::{Held, HostAdapter};
use crate::host::hosts;
use crate::host::running_programs::{self, Ended};
use crate::host::seen_processes::{AgentSeen, Mark, Owners, Seen};
use crate::host_registry;
use crate::project::paths;
use crate::project::site::Site;
use crate::project::workspace::records_folder;
use crate::receipt::computer_use::{at_work_processes, counted};
use crate::system::fs::{self, OnDisk as _};
use crate::system::load::{self, Room};
use crate::system::process::{self, Row};
use crate::system::{clock, memory};

use super::contract::value;
use super::projects::{self, Summary};
use super::shifts::{self, Role, Shift};

const SECOND: i64 = 1000;
const MINUTE: i64 = 60 * SECOND;
/// A look this fresh answers a second screen too.
const FRESH: i64 = 1500;
/// How long the disk's room and the shifts at work are believed.
const ROOM_FOR: i64 = MINUTE;
const WORK_FOR: i64 = 10 * SECOND;
const HOUR: i64 = 60 * MINUTE;
/// The line of one agent: a point each stretch, over the last minutes.
const AGENT_STEP: i64 = 10 * SECOND;
const AGENT_LINE: i64 = 5 * MINUTE;
/// How many programs are told by each figure.
const LARGEST: usize = 12;
/// The system says when a process started in whole seconds, and two looks may round apart.
const SAME_START: i64 = 2 * SECOND;
/// A core in the hundredths the readings count in.
const CORE: f64 = 100.0;

/// A figure for the whole computer and each group, in bytes or hundredths of a core.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Dial {
    used: Option<u64>,
    agent: Option<u64>,
    started: Option<u64>,
    nightshift: Option<u64>,
}

impl Dial {
    /// The groups out of `of`, the figure of each process that could be read. Two readings a moment
    /// apart may leave the whole below its parts: it is never told as less.
    fn new(whole: Option<u64>, of: impl Iterator<Item = (Group, u64)>) -> Self {
        let mut sums: HashMap<Group, u64> = HashMap::new();
        for (group, figure) in of {
            *sums.entry(group).or_default() += figure;
        }
        let sum = |group| sums.get(&group).copied().unwrap_or(0);
        let parts = [Group::Agent, Group::Started, Group::Nightshift].map(sum);
        Self {
            used: whole.map(|whole| whole.max(parts.iter().sum())),
            agent: Some(parts[0]),
            started: Some(parts[1]),
            nightshift: Some(parts[2]),
        }
    }

    fn other(&self) -> Option<u64> {
        let parts = [self.agent?, self.started?, self.nightshift?];
        Some(rest(self.used?, parts))
    }

    fn json(&self, figure: fn(u64) -> Value) -> Value {
        let told = |of: Option<u64>| of.map_or(Value::Null, figure);
        json!({
            "used": told(self.used),
            "agent": told(self.agent),
            "started": told(self.started),
            "nightshift": told(self.nightshift),
            "other": told(self.other()),
        })
    }
}

fn bytes(of: u64) -> Value {
    json!(of)
}

fn cores(of: u64) -> Value {
    json!(f64::from(u32::try_from(of).unwrap_or(u32::MAX)) / CORE)
}

/// What one process or several use now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Share {
    memory: Option<u64>,
    processor: Option<u64>,
}

impl Share {
    /// Several together. One that could not be read, as another user's, is left out.
    fn sum(of: impl Iterator<Item = Self>) -> Self {
        let add = |a: Option<u64>, b: Option<u64>| match (a, b) {
            (Some(a), Some(b)) => Some(a + b),
            (one, other) => one.or(other),
        };
        of.fold(Self::default(), |all, one| Self {
            memory: add(all.memory, one.memory),
            processor: add(all.processor, one.processor),
        })
    }

    fn put_in(&self, told: &mut Value) {
        told["memory"] = self.memory.map_or(Value::Null, bytes);
        told["processor"] = self.processor.map_or(Value::Null, cores);
    }
}

/// The work of a shift that a process was started for.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Placed {
    project: String,
    shift: String,
    /// The record of this agent's own work: the shift itself for its Coordinator.
    own: String,
    title: String,
    role: Role,
    item: Option<(String, String)>,
}

impl Placed {
    fn json(&self) -> Value {
        json!({
            "projectId": self.project,
            "shiftId": self.shift,
            "ownId": self.own,
            "title": self.title,
            "role": self.role.word(),
            "item": self.item.as_ref().map(|(id, title)| json!({ "id": id, "title": title })),
        })
    }
}

/// The listed projects with every folder of each, and the processes their shifts at work name.
#[derive(Default)]
struct Work {
    projects: Vec<(Summary, Vec<PathBuf>)>,
    placed: HashMap<u32, Placed>,
}

impl Work {
    fn now(table: &[Row]) -> Self {
        let listed = projects::list().unwrap_or_else(|e| {
            eprintln!("ns ui: the project list could not be read for the control room: {e}");
            (String::new(), Vec::new())
        });
        let mut work = Self::default();
        for project in listed.1 {
            let path = Path::new(&project.path);
            let found = placed_in(&project, path, table).unwrap_or_else(|e| {
                eprintln!(
                    "ns ui: the shifts of {} could not be read for the control room: {e}",
                    project.path
                );
                Vec::new()
            });
            work.placed.extend(found);
            let folders = vec![path.to_path_buf(), records_folder(path)];
            work.projects.push((project, folders));
        }
        work
    }

    /// The project that holds `folder`, the innermost when one is inside another.
    fn project(&self, folder: &str) -> Option<&Summary> {
        let folder = Path::new(folder);
        self.projects
            .iter()
            .flat_map(|(project, all)| all.iter().map(move |one| (project, one)))
            .filter(|(_, one)| folder.starts_with(one))
            .max_by_key(|(_, one)| one.components().count())
            .map(|(project, _)| project)
    }
}

/// The processes the shifts at work in `project` name, each with what it was started for.
fn placed_in(project: &Summary, path: &Path, table: &[Row]) -> Result<Vec<(u32, Placed)>, String> {
    let said = |e| format!("{e:?}");
    if shifts::folders_at_work(path).map_err(said)?.is_empty() {
        return Ok(Vec::new());
    }
    let site = Site::open(path, None)
        .map_err(|e| format!("{e:?}"))?
        .listing_processes_once();
    let all = shifts::all(path).map_err(said)?;
    let live = |shift: &&Shift| shift.archive.is_none();
    let mut found = Vec::new();
    for shift in all.iter().filter(live) {
        let run = site.for_shift(&shift.live_name);
        let owner = match &shift.parent_id {
            Some(parent) => all.iter().find(|one| one.id == *parent),
            None => run.is_live().then_some(shift),
        };
        let Some(owner) = owner else { continue };
        let held: Vec<&String> = all
            .iter()
            .filter(|one| one.parent_id.as_ref() == Some(&shift.id))
            .filter_map(|one| one.item_id.as_ref())
            .collect();
        // What its agents hold is theirs.
        let own = || shift.in_hand.iter().find(|id| !held.contains(id));
        let item = shift.item_id.as_ref().or_else(own);
        let item = item.and_then(|id| {
            let item = owner.items.iter().find(|item| item.id == *id)?;
            Some((id.clone(), item.title.clone()))
        });
        let placed = Placed {
            project: project.id.clone(),
            shift: owner.id.clone(),
            own: shift.id.clone(),
            title: owner.title.clone(),
            role: shift.role,
            item,
        };
        let pids = at_work_processes(&site, &shift.live_name, table);
        found.extend(pids.into_iter().map(|pid| (pid, placed.clone())));
    }
    Ok(found)
}

/// A running agent as it is told.
#[derive(Debug, Clone)]
struct Agent {
    seen: AgentSeen,
    started_at: Option<i64>,
    started_by: Option<u32>,
    conversations: Vec<(Conversation, Option<String>)>,
    folder: Option<String>,
    shift: Option<Placed>,
}

impl Agent {
    /// What it does over all its conversations: one at work makes it work.
    fn doing(&self) -> (Doing, Option<i64>) {
        [Doing::Working, Doing::Waiting, Doing::Idle]
            .into_iter()
            .find_map(|doing| {
                let of_it = || {
                    self.conversations
                        .iter()
                        .filter(move |(c, _)| c.doing == doing)
                };
                // Idle since the last of them stopped.
                of_it()
                    .next()
                    .map(|_| (doing, of_it().filter_map(|(c, _)| c.since).max()))
            })
            .unwrap_or((Doing::Unknown, None))
    }
}

/// One moment of the computer.
struct Look {
    at: i64,
    seen: Seen,
    owners: Owners,
    agents: Vec<Agent>,
    shares: HashMap<u32, Share>,
    memory: Dial,
    processor: Dial,
}

/// The marks found on a process: nothing it was given changes while it runs.
struct Marked {
    started_at: Option<i64>,
    given: Vec<(String, String)>,
}

/// What the looks leave for the next ones.
struct State {
    look: Option<Look>,
    reading: Reading,
    /// The processor time of the whole computer at the last reading, and when that was read.
    worked: Option<(i64, i64)>,
    room: (i64, Option<Room>),
    work: (i64, Work),
    marked: HashMap<u32, Marked>,
    /// The model of a conversation, by its record and when that was written.
    models: HashMap<PathBuf, (Option<std::time::SystemTime>, Option<String>)>,
    hour: Line<(Dial, Dial)>,
    lines: HashMap<(u32, Option<i64>), Line<Share>>,
}

/// The control room of a running app.
pub struct ControlRoom(Mutex<State>);

impl Default for ControlRoom {
    fn default() -> Self {
        Self(Mutex::new(State {
            look: None,
            reading: Reading::default(),
            worked: None,
            room: (0, None),
            work: (0, Work::default()),
            marked: HashMap::new(),
            models: HashMap::new(),
            hour: Line::new(MINUTE, HOUR),
            lines: HashMap::new(),
        }))
    }
}

/// What works a conversation now.
#[derive(Debug)]
pub struct AtWork {
    /// What a person calls the agent.
    pub program: String,
    pub is_application: bool,
    /// The shift it works on, as the contract shapes it.
    pub shift: Option<Value>,
}

/// Something that runs and holds memory: an agent with all it started, or what one left behind.
#[derive(Debug)]
pub struct Running {
    pub pid: u32,
    pub started_at: Option<i64>,
    /// The agent's host; `None` when nothing says which agent it was.
    pub host: Option<&'static str>,
    pub memory: u64,
    /// Since when an agent does nothing.
    pub idle_since: Option<i64>,
}

/// What of the computer the alerts are about.
#[derive(Debug)]
pub struct Watched {
    pub at: i64,
    /// What is free on the disk of the home folder, in bytes.
    pub free: Option<u64>,
    pub agents: Vec<Running>,
    pub left: Vec<Running>,
}

/// What the person wants ended: one process, or the agent that began with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stop {
    pid: u32,
    /// When it started, by the look the person saw: a later program may have been given its number.
    started_at: Option<i64>,
    whole: bool,
    force: bool,
}

impl Stop {
    /// # Errors
    /// The field of `body` that is not what it has to be.
    pub fn parse(body: &Value) -> Result<Self, String> {
        let flag = |name: &str| match body.get(name) {
            None => Ok(false),
            Some(said) => said
                .as_bool()
                .ok_or_else(|| format!("{name} is true or false")),
        };
        let pid = body.get("pid").and_then(Value::as_u64);
        Ok(Self {
            pid: pid
                .and_then(|pid| u32::try_from(pid).ok())
                .ok_or("pid is the number of a process")?,
            started_at: body.get("startedAt").and_then(Value::as_i64),
            whole: flag("whole")?,
            force: flag("force")?,
        })
    }
}

/// Why nothing was ended, or what is.
#[derive(Debug, PartialEq, Eq)]
enum Stopping {
    These(Vec<u32>),
    /// It ended, or its number belongs to another program now.
    Gone,
    /// No agent started it.
    NotAgents,
    /// It works on a shift, and ends with that.
    OnShift,
}

impl ControlRoom {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Reads the computer, for the line of the last hour.
    pub fn look(&self) {
        self.state().look_when_older(FRESH);
    }

    /// What runs now.
    #[must_use]
    pub fn now(&self) -> Value {
        let mut state = self.state();
        state.look_when_older(FRESH);
        state.json()
    }

    /// What works the conversation `session` of `host`; `None` when nothing that runs is known to.
    #[must_use]
    pub fn at_work(&self, host: &str, session: &str) -> Option<AtWork> {
        let mut state = self.state();
        state.look_when_older(WORK_FOR);
        let agents = &state.look.as_ref()?.agents;
        let agent = agents.iter().find(|agent| {
            agent.seen.host == host
                && agent
                    .conversations
                    .iter()
                    .any(|(held, _)| held.id == session)
        })?;
        Some(AtWork {
            program: host_registry::title(agent.seen.host),
            is_application: agent.seen.is_application,
            shift: agent.shift.as_ref().map(Placed::json),
        })
    }

    /// What the alerts are about, by the last look of the minute.
    #[must_use]
    pub fn watched(&self) -> Watched {
        let mut state = self.state();
        state.look_when_older(MINUTE);
        let look = state.look.as_ref();
        Watched {
            at: look.map_or_else(clock::epoch_millis, |look| look.at),
            free: state.room.1.map(|room| room.free),
            agents: look.map_or_default(Look::running),
            left: look.map_or_default(Look::left),
        }
    }

    /// Ends what `asked` names and answers how that went. Only what an agent is or started can be
    /// ended, and never the agent of a shift: its watchman would bring it back.
    #[must_use]
    pub fn stop(&self, asked: Stop) -> Value {
        // By the computer as it is now, not as the person last saw it. Nobody waits for the rest.
        let stopping = {
            let mut state = self.state();
            state.look_when_older(0);
            state
                .look
                .as_ref()
                .map_or(Stopping::Gone, |look| look.stopping(asked))
        };
        let (outcome, left) = match stopping {
            Stopping::Gone => ("gone", Vec::new()),
            Stopping::NotAgents => ("notAgents", Vec::new()),
            Stopping::OnShift => ("onShift", Vec::new()),
            Stopping::These(pids) => match running_programs::end(&pids, asked.force) {
                Ended::Yes => ("ended", Vec::new()),
                Ended::Refused(left) => ("running", left),
            },
        };
        // The next screen that asks is told what is left.
        self.state().look_when_older(0);
        json!({ "outcome": value("CONTROL_STOP_OUTCOMES", outcome), "left": left })
    }
}

/// When the process of `row` started, in milliseconds since 1970.
fn started_at(row: &Row, at: i64) -> Option<i64> {
    row.age.map(|age| at - age * SECOND)
}

fn is_same_start(one: Option<i64>, other: Option<i64>) -> bool {
    match (one, other) {
        (Some(one), Some(other)) => (one - other).abs() <= SAME_START,
        (None, None) => true,
        _ => false,
    }
}

/// The variables by which a process tells the agent that started it, each with its host and whether
/// it names the conversation.
fn marks() -> Vec<(String, &'static str, bool)> {
    let mut all = Vec::new();
    for host in hosts::names() {
        let named = hosts::adapter(host).and_then(HostAdapter::conversation_variable);
        let shell = hosts::field(host, "AGENT_SHELL_ENV").unwrap_or_default();
        for name in shell.split_whitespace() {
            if named.as_deref() != Some(name) {
                all.push((name.to_owned(), host, false));
            }
        }
        all.extend(named.map(|name| (name, host, true)));
    }
    all
}

impl State {
    fn look_when_older(&mut self, age: i64) {
        let at = clock::epoch_millis();
        let is_fresh = self
            .look
            .as_ref()
            .is_some_and(|look| (0..age).contains(&(at - look.at)));
        if is_fresh {
            return;
        }
        if at - self.room.0 >= ROOM_FOR || at < self.room.0 {
            self.room = (at, paths::home().and_then(|home| load::room(&home)));
        }
        // What the processes worked is told of the moment they were listed.
        self.look = Seen::now(&[]).map(|seen| self.looked(clock::epoch_millis(), seen));
    }

    fn looked(&mut self, at: i64, seen: Seen) -> Look {
        if at - self.work.0 >= WORK_FOR || at < self.work.0 {
            self.work = (at, Work::now(&seen.rows));
        }
        self.read_marks(at, &seen);
        let (mut owners, held) = self.owners(&seen);
        let agents = self.agents(at, &seen, &mut owners, held);
        let (shares, memory, processor) = self.figures(at, &seen, &owners);
        self.hour.add(at, (memory, processor));
        self.follow(at, &agents, &owners, &shares);
        Look {
            at,
            seen,
            owners,
            agents,
            shares,
            memory,
            processor,
        }
    }

    /// What each process was given that names an agent, read once for each.
    fn read_marks(&mut self, at: i64, seen: &Seen) {
        let known = &mut self.marked;
        let begun: HashMap<u32, Option<i64>> = seen
            .rows
            .iter()
            .map(|row| (row.pid, started_at(row, at)))
            .collect();
        known.retain(|pid, one| {
            begun
                .get(pid)
                .is_some_and(|start| is_same_start(*start, one.started_at))
        });
        let new: Vec<u32> = begun
            .keys()
            .filter(|pid| !known.contains_key(*pid))
            .copied()
            .collect();
        let marks = marks();
        let accounts: Vec<String> = hosts::names()
            .into_iter()
            .filter_map(accounts::variable)
            .collect();
        let names: Vec<&str> = marks
            .iter()
            .map(|(name, ..)| name.as_str())
            .chain(accounts.iter().map(String::as_str))
            .collect();
        for pid in &new {
            let started_at = begun[pid];
            let given = Vec::new();
            known.insert(*pid, Marked { started_at, given });
        }
        for (pid, name, value) in process::variables(&new, &names) {
            if let Some(one) = known.get_mut(&pid) {
                one.given.push((name, value));
            }
        }
    }

    /// Whom each process belongs to, and the conversations each agent holds, which tell it.
    fn owners(&self, seen: &Seen) -> (Owners, HashMap<u32, Vec<Conversation>>) {
        let first = seen.own();
        let mut held = HashMap::new();
        for agent in &first.agents {
            let own: Vec<u32> = first
                .own
                .iter()
                .filter(|(_, o)| o.agent == Some(agent.pid))
                .map(|(pid, _)| *pid)
                .collect();
            let words: Vec<&str> = seen.words(agent.pid).1.collect();
            let asked = Held {
                pid: agent.pid,
                own: &own,
                words: &words,
            };
            let told = hosts::adapter(agent.host)
                .zip(self.settings(agent))
                .map_or_default(|(a, at)| a.held_by(&at, &asked));
            held.insert(agent.pid, told);
        }
        let of_conversation: HashMap<&str, u32> = held
            .iter()
            .flat_map(|(pid, all)| all.iter().map(|c| (c.id.as_str(), *pid)))
            .collect();
        let marks = marks();
        let owners = seen.owners(first, |top| self.mark(top, &marks, &of_conversation));
        (owners, held)
    }

    /// The settings the agent runs with: those of the account it was started on, if any.
    fn settings(&self, agent: &AgentSeen) -> Option<Settings> {
        let given = &self.marked.get(&agent.pid)?.given;
        let account = accounts::variable(agent.host).and_then(|name| {
            let (_, folder) = given.iter().find(|(given, _)| *given == name)?;
            // One with a blank in its name was cut there.
            Some(PathBuf::from(folder)).filter(|folder| folder.holds_folder())
        });
        Settings::of(account.as_deref())
    }

    fn mark(
        &self,
        pid: u32,
        marks: &[(String, &'static str, bool)],
        held: &HashMap<&str, u32>,
    ) -> Option<Mark> {
        let given = &self.marked.get(&pid)?.given;
        let of = |names: bool| {
            marks
                .iter()
                .filter(move |(.., is_name)| *is_name == names)
                .find_map(|(name, host, _)| {
                    let (_, value) = given.iter().find(|(given, _)| given == name)?;
                    (!value.is_empty()).then_some((*host, value.as_str()))
                })
        };
        if let Some((_, conversation)) = of(true) {
            return Some(
                held.get(conversation)
                    .map_or(Mark::Ended, |pid| Mark::Of(*pid)),
            );
        }
        of(false).map(|(host, _)| Mark::Host(host))
    }

    fn model(&mut self, host: &str, record: &Path) -> Option<String> {
        let written = fs::metadata(record).ok().and_then(|m| m.modified().ok());
        if let Some((at, model)) = self.models.get(record) {
            if *at == written {
                return model.clone();
            }
        }
        let model = hosts::adapter(host)
            .map(|a| a.last_model(record))
            .filter(|model| !model.is_empty())
            // A long stretch without a reply, as one of tool calls, names none.
            .or_else(|| self.models.get(record).and_then(|(_, model)| model.clone()));
        self.models
            .insert(record.to_path_buf(), (written, model.clone()));
        model
    }

    fn agents(
        &mut self,
        at: i64,
        seen: &Seen,
        owners: &mut Owners,
        mut held: HashMap<u32, Vec<Conversation>>,
    ) -> Vec<Agent> {
        let mut agents = Vec::new();
        let mut records = HashSet::new();
        for one in &owners.agents {
            let conversations: Vec<(Conversation, Option<String>)> = held
                .remove(&one.pid)
                .unwrap_or_default()
                .into_iter()
                .map(|c| {
                    let record = c.record.clone();
                    let model = record.and_then(|record| {
                        records.insert(record.clone());
                        self.model(one.host, &record)
                    });
                    (c, model)
                })
                .collect();
            // Above it until the next agent: what that one was started for is not this one's.
            let above = seen.above_until(one.pid, |pid| {
                owners.agents.iter().any(|agent| agent.pid == pid)
            });
            let started_by = above
                .last()
                .filter(|up| **up != one.pid)
                .filter(|up| owners.agents.iter().any(|agent| agent.pid == **up))
                .copied();
            let own = above.iter().filter(|up| Some(**up) != started_by);
            let folder = conversations
                .iter()
                .find_map(|(c, _)| c.folder.clone())
                .or_else(|| {
                    // An application works in no folder of its own.
                    (!one.is_application)
                        .then(|| process::cwd(&one.pid.to_string()))
                        .flatten()
                });
            agents.push(Agent {
                seen: one.clone(),
                started_at: seen.row(one.pid).and_then(|row| started_at(row, at)),
                started_by,
                conversations,
                folder,
                shift: own
                    .into_iter()
                    .find_map(|pid| self.work.1.placed.get(pid))
                    .cloned(),
            });
        }
        self.models.retain(|record, _| records.contains(record));
        agents
    }

    /// What each process uses, and the whole computer by its groups.
    fn figures(
        &mut self,
        at: i64,
        seen: &Seen,
        owners: &Owners,
    ) -> (HashMap<u32, Share>, Dial, Dial) {
        let all: Vec<Process> = seen.rows.iter().map(counted).collect();
        let shares: HashMap<u32, Share> = all
            .iter()
            .map(|one| {
                let share = Share {
                    memory: one.memory,
                    processor: self
                        .reading
                        .processor(at, std::slice::from_ref(one))
                        .map(u64::from),
                };
                (one.pid, share)
            })
            .collect();
        let worked = load::processor_time().map(|time| (clock::epoch_millis(), time));
        let whole = self
            .worked
            .zip(worked)
            .filter(|_| self.reading.tells(at))
            .filter(|((from, _), (to, _))| to > from)
            .and_then(|((from, before), (to, now))| {
                u64::try_from((now - before) * SECOND / (to - from)).ok()
            });
        let by_group = |figure: fn(&Share) -> Option<u64>| {
            shares.iter().filter_map(move |(pid, share)| {
                let group = owners.all.get(pid).map_or(Group::Other, |o| o.group);
                Some((group, figure(share)?))
            })
        };
        let memory = Dial::new(load::memory_in_use(), by_group(|share| share.memory));
        let processor = if whole.is_some() {
            Dial::new(whole, by_group(|share| share.processor))
        } else {
            Dial::default()
        };
        self.reading = Reading {
            at,
            spent: all
                .iter()
                .filter_map(|one| Some((one.pid, one.spent?)))
                .collect(),
            ..Reading::default()
        };
        self.worked = worked;
        (shares, memory, processor)
    }

    /// Adds this moment to the line of each agent that runs.
    fn follow(&mut self, at: i64, agents: &[Agent], owners: &Owners, shares: &HashMap<u32, Share>) {
        let mut lines = std::mem::take(&mut self.lines);
        for agent in agents {
            let pid = agent.seen.pid;
            let before = lines
                .keys()
                .find(|(one, start)| *one == pid && is_same_start(*start, agent.started_at))
                .copied();
            let mut line = before
                .and_then(|key| lines.remove(&key))
                .unwrap_or_else(|| Line::new(AGENT_STEP, AGENT_LINE));
            line.add(at, total(pid, owners, shares));
            self.lines.insert((pid, agent.started_at), line);
        }
    }
}

/// What the agent `pid` and all it started use together.
fn total(pid: u32, owners: &Owners, shares: &HashMap<u32, Share>) -> Share {
    let of_it = owners.all.iter().filter(|(_, o)| o.agent == Some(pid));
    Share::sum(of_it.filter_map(|(pid, _)| shares.get(pid).copied()))
}

fn doing(one: Doing) -> &'static str {
    let key = match one {
        Doing::Working => "working",
        Doing::Waiting => "waiting",
        Doing::Idle => "idle",
        Doing::Unknown => "unknown",
    };
    value("AGENT_DOING", key)
}

fn group(one: Group) -> &'static str {
    let key = match one {
        Group::Agent => "agent",
        Group::Started => "started",
        Group::Nightshift => "nightshift",
        Group::Other => "other",
    };
    value("CONTROL_GROUPS", key)
}

impl Look {
    fn stopping(&self, asked: Stop) -> Stopping {
        let is_it = |row: &&Row| match (started_at(row, self.at), asked.started_at) {
            (Some(now), Some(then)) => (now - then).abs() <= SAME_START,
            // Without its start nothing tells it from a later program.
            _ => false,
        };
        if !self.seen.row(asked.pid).as_ref().is_some_and(is_it) {
            return Stopping::Gone;
        }
        let owner = self.owners.all.get(&asked.pid);
        let is_agents = |of: &Owner| matches!(of.group, Group::Agent | Group::Started);
        let Some(owner) = owner.filter(|of| is_agents(of)) else {
            return Stopping::NotAgents;
        };
        let begins_agent = self.agents.iter().any(|one| one.seen.pid == asked.pid);
        // An agent takes all of its own with it, as does a process of it; what another agent below
        // it has is that one's.
        let with = self.seen.tree(asked.pid);
        let is_taken = |pid: &u32, of: &Owner| {
            let is_part = asked.whole && begins_agent || with.contains(pid);
            is_part && is_agents(of) && of.agent == owner.agent
        };
        let all = self.owners.all.iter().filter(|(pid, of)| is_taken(pid, of));
        let all: Vec<u32> = all.map(|(pid, _)| *pid).collect();
        let on_shift = self.agents.iter().filter(|one| one.shift.is_some());
        if on_shift.into_iter().any(|one| all.contains(&one.seen.pid)) {
            return Stopping::OnShift;
        }
        Stopping::These(all)
    }

    fn running(&self) -> Vec<Running> {
        let one = |agent: &Agent| {
            let (does, since) = agent.doing();
            Running {
                pid: agent.seen.pid,
                started_at: agent.started_at,
                host: Some(agent.seen.host),
                memory: total(agent.seen.pid, &self.owners, &self.shares)
                    .memory
                    .unwrap_or_default(),
                idle_since: since.filter(|_| does == Doing::Idle),
            }
        };
        self.agents.iter().map(one).collect()
    }

    /// What ended agents left running, each with what is below it.
    fn left(&self) -> Vec<Running> {
        let all = self.processes(|owner| owner.agent.is_none() && owner.is_left);
        let pids: HashSet<u32> = all.iter().map(|(row, _)| row.pid).collect();
        let tops = all.iter().filter(|(row, _)| !pids.contains(&row.parent));
        let one = |(row, _): &(&Row, Owner)| {
            let with = self
                .seen
                .tree(row.pid)
                .into_iter()
                .filter(|pid| pids.contains(pid));
            Running {
                pid: row.pid,
                started_at: started_at(row, self.at),
                host: None,
                memory: with.filter_map(|pid| self.share(pid).memory).sum(),
                idle_since: None,
            }
        };
        tops.map(one).collect()
    }

    fn process(&self, row: &Row, owner: Owner) -> Value {
        let parent = self.seen.row(row.parent).map(|up| up.pid);
        let mut told = json!({
            "pid": row.pid,
            "parent": parent,
            "name": self.seen.called(row.pid),
            "group": group(owner.group),
            "startedAt": started_at(row, self.at),
        });
        self.share(row.pid).put_in(&mut told);
        told
    }

    fn share(&self, pid: u32) -> Share {
        self.shares.get(&pid).copied().unwrap_or_default()
    }

    /// The processes whose owner `is_wanted`, the largest first.
    fn processes(&self, is_wanted: impl Fn(&Owner) -> bool) -> Vec<(&Row, Owner)> {
        let mut all: Vec<(&Row, Owner)> = self
            .seen
            .rows
            .iter()
            .filter_map(|row| Some((row, *self.owners.all.get(&row.pid)?)))
            .filter(|(_, owner)| is_wanted(owner))
            .collect();
        all.sort_by_cached_key(|(row, _)| std::cmp::Reverse(self.share(row.pid).memory));
        all
    }

    /// Everything no agent and not Nightshift started, by the application or the program, the
    /// largest by either figure.
    fn others(&self) -> Vec<Value> {
        let mut all: HashMap<(String, bool), Vec<Share>> = HashMap::new();
        for (row, owner) in self.processes(|owner| owner.group == Group::Other) {
            let name = self.seen.application(row.pid).map_or_else(
                || {
                    let called = self.seen.called(row.pid);
                    if called.is_empty() {
                        row.name.clone()
                    } else {
                        called
                    }
                },
                str::to_owned,
            );
            let share = self.share(row.pid);
            all.entry((name, owner.is_known)).or_default().push(share);
        }
        let mut all: Vec<_> = all
            .into_iter()
            .map(|(key, shares)| (key, shares.len(), Share::sum(shares.into_iter())))
            .collect();
        all.sort_by(|a, b| a.0.cmp(&b.0));
        let mut wanted = HashSet::new();
        for figure in [|s: &Share| s.memory, |s: &Share| s.processor] {
            all.sort_by_key(|(.., share)| std::cmp::Reverse(figure(share)));
            wanted.extend(all.iter().take(LARGEST).map(|(key, ..)| key.clone()));
        }
        all.sort_by_key(|(.., share)| std::cmp::Reverse(share.memory));
        all.into_iter()
            .filter(|(key, ..)| wanted.contains(key))
            .map(|((name, is_known), processes, share)| {
                let mut told = json!({ "name": name, "processes": processes, "isKnown": is_known });
                share.put_in(&mut told);
                told
            })
            .collect()
    }
}

impl State {
    fn agent_json(&self, look: &Look, agent: &Agent) -> Value {
        let pid = agent.seen.pid;
        let project = |folder: &Option<String>| self.work.1.project(folder.as_ref()?);
        let (does, since) = agent.doing();
        let conversations: Vec<Value> = agent
            .conversations
            .iter()
            .map(|(c, model)| {
                json!({
                    "id": c.id,
                    "title": c.title,
                    "folder": c.folder,
                    "projectId": project(&c.folder).map(|p| &p.id),
                    "model": model,
                    "doing": doing(c.doing),
                    "since": c.since,
                })
            })
            .collect();
        let processes: Vec<Value> = look
            .processes(|owner| owner.agent == Some(pid))
            .into_iter()
            .map(|(row, owner)| look.process(row, owner))
            .collect();
        let line: Vec<Value> = self
            .lines
            .get(&(pid, agent.started_at))
            .into_iter()
            .flat_map(Line::points)
            .map(|(at, share)| {
                let mut told = json!({ "at": at });
                share.put_in(&mut told);
                told
            })
            .collect();
        let mut told = json!({
            "pid": pid,
            "startedAt": agent.started_at,
            "host": agent.seen.host,
            "hostTitle": host_registry::title(agent.seen.host),
            "isApplication": agent.seen.is_application,
            "startedBy": agent.started_by,
            "doing": doing(does),
            "since": since,
            "folder": agent.folder,
            "project": project(&agent.folder).map(|p| json!({ "id": p.id, "name": p.name })),
            "shift": agent.shift.as_ref().map(Placed::json),
            "conversations": conversations,
            "processes": processes,
            "line": line,
        });
        total(pid, &look.owners, &look.shares).put_in(&mut told);
        told
    }

    fn json(&self) -> Value {
        let computer = memory::computer();
        let line: Vec<Value> = self
            .hour
            .points()
            .map(|(at, (memory, processor))| {
                json!({ "at": at, "memory": memory.json(bytes), "processor": processor.json(cores) })
            })
            .collect();
        let look = self.look.as_ref();
        let of = |wanted: fn(&Owner) -> bool| -> Vec<(&Row, Owner)> {
            look.map_or_default(|look| look.processes(wanted))
        };
        let told = |all: Vec<(&Row, Owner)>, with: fn(&Owner, &mut Value)| -> Vec<Value> {
            let look = look.iter().cycle();
            all.into_iter()
                .zip(look)
                .map(|((row, owner), look)| {
                    let mut told = look.process(row, owner);
                    with(&owner, &mut told);
                    told
                })
                .collect()
        };
        json!({
            "at": look.map_or_else(clock::epoch_millis, |look| look.at),
            "computer": { "memory": computer.memory, "cores": computer.cores },
            "memory": look.map_or_default(|l| l.memory).json(bytes),
            "processor": look.map_or_default(|l| l.processor).json(cores),
            "disk": self.room.1.map(|room| json!({ "total": room.total, "free": room.free })),
            "agents": look.map_or_default(|look| {
                look.agents.iter().map(|agent| self.agent_json(look, agent)).collect::<Vec<_>>()
            }),
            "left": told(
                of(|owner| owner.group == Group::Started && owner.agent.is_none()),
                |owner, told| told["isLeft"] = json!(owner.is_left),
            ),
            "nightshift": told(of(|owner| owner.group == Group::Nightshift), |_, _| {}),
            "others": look.map_or_default(Look::others),
            "line": line,
            "unlisted": look.is_none(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::seen_processes;

    #[test]
    fn the_four_groups_add_up_to_the_whole() {
        let of = [
            (Group::Agent, 10),
            (Group::Started, 20),
            (Group::Nightshift, 5),
            // Memory it shares is in the figure of each that shares it, so it is not added up.
            (Group::Other, 900),
        ];
        let dial = Dial::new(Some(100), of.into_iter());
        assert_eq!(dial.other(), Some(65));
        let told = dial.json(bytes);
        let sum: u64 = ["agent", "started", "nightshift", "other"]
            .iter()
            .filter_map(|group| told[*group].as_u64())
            .sum();
        assert_eq!(Some(sum), told["used"].as_u64());
        let crossed = Dial::new(Some(30), of.into_iter());
        assert_eq!((crossed.used, crossed.other()), (Some(35), Some(0)));
        assert_eq!(Dial::new(None, of.into_iter()).other(), None);
    }

    /// An agent without a shift and one on a shift, each with a server it started, and a database
    /// no agent started, all a minute old.
    fn look() -> Look {
        let seen = seen_processes::seen(&[
            (1, 0, 1, "/sbin/launchd"),
            (20, 1, 20, "claude"),
            (21, 20, 20, "node /w/vite.js"),
            (22, 21, 20, "esbuild --service"),
            (30, 1, 30, "claude"),
            (31, 30, 30, "python3 serve.py"),
            (40, 1, 40, "postgres"),
        ]);
        let owners = seen.owners(seen.own(), |_| None);
        let placed = Placed {
            project: String::new(),
            shift: String::new(),
            own: String::new(),
            title: String::new(),
            role: Role::Shift,
            item: None,
        };
        let agents = [(20, None), (30, Some(placed))].map(|(pid, shift)| Agent {
            seen: AgentSeen {
                pid,
                host: "claude",
                is_application: false,
            },
            started_at: Some(0),
            started_by: None,
            conversations: Vec::new(),
            folder: None,
            shift,
        });
        Look {
            at: 60 * SECOND,
            seen,
            owners,
            agents: agents.into(),
            shares: HashMap::new(),
            memory: Dial::default(),
            processor: Dial::default(),
        }
    }

    fn stopping(pid: u32, started_at: i64, whole: bool) -> Stopping {
        let asked = Stop {
            pid,
            started_at: Some(started_at),
            whole,
            force: false,
        };
        match look().stopping(asked) {
            Stopping::These(mut pids) => {
                pids.sort_unstable();
                Stopping::These(pids)
            }
            other => other,
        }
    }

    #[test]
    fn only_what_an_agent_is_or_started_can_be_stopped() {
        assert_eq!(stopping(40, 0, false), Stopping::NotAgents);
        assert_eq!(stopping(1, 0, true), Stopping::NotAgents);
        assert_eq!(stopping(21, 0, false), Stopping::These(vec![21, 22]));
        assert_eq!(stopping(20, 0, true), Stopping::These(vec![20, 21, 22]));
    }

    #[test]
    fn a_number_that_belongs_to_another_program_now_stops_nothing() {
        assert_eq!(stopping(21, -60 * SECOND, false), Stopping::Gone);
        assert_eq!(stopping(99, 0, false), Stopping::Gone);
    }

    #[test]
    fn the_agent_of_a_shift_ends_with_its_shift_and_what_it_started_by_itself() {
        assert_eq!(stopping(30, 0, true), Stopping::OnShift);
        assert_eq!(stopping(30, 0, false), Stopping::OnShift);
        assert_eq!(stopping(31, 0, false), Stopping::These(vec![31]));
    }
}
