//! Schedules while the app is open: each ready project's schedules and the person's own, read from
//! their records, run by one timer thread at their due times, and changed through the plugin's
//! `ns schedule`, so the records keep one writer. Nothing is registered with the operating system;
//! closing the app stops every timer and prompt run, while a plan's shift goes on under its own
//! watchman.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde_json::{Map, Value};

use nightshift_domain::agent_identity::Seat;
use nightshift_domain::layout::{LAYOUT_VERSION, STATE_FOLDER};
use nightshift_domain::scheduled::{self, Run, Schedule};

use super::contract::{list, value, values};
use super::projects::{self, State};
use super::records::{file_names, has_extension, text, RunError};
use super::verbs::{self, VerbError};

/// The folder inside a schedules folder that holds each schedule's run records.
const RUNS_FOLDER: &str = "runs";
/// How often the timer looks at what is due.
const TICK: Duration = Duration::from_secs(1);
/// The line `ns schedule add` prints once it wrote a run record.
const ADDED_RUN: &str = "added run ";
/// The longest id a schedule has.
const ID_MAX: usize = 16;
/// What a schedule's launch needs of its agent, for the words that say so.
const NEEDS_CHAT: &str = "hold a conversation with the app";
const NEEDS_WORKER: &str = "work a plan unattended";

/// What a schedule asks of its agent: the launch it makes, and the agent, model and effort it names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wanted {
    pub id: String,
    /// A plan's shift rather than a prompt's conversation.
    pub plan: bool,
    pub host: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
}

impl Wanted {
    /// What the saved schedule `s` asks.
    #[must_use]
    pub fn of(s: &Schedule) -> Self {
        Self {
            id: s.id.clone(),
            plan: s.starts_plan(),
            host: s.host.clone(),
            model: s.model.clone(),
            effort: s.effort.clone(),
        }
    }

    /// What a schedule would ask once `fields` are laid over `base`.
    fn with_fields(base: Option<&Schedule>, fields: Option<&Value>) -> Self {
        let mut wanted = base.map_or_default(Self::of);
        let named = |key: &str| {
            fields
                .and_then(|f| f.get(key))
                .and_then(Value::as_str)
                .map(str::to_owned)
        };
        for (key, slot) in [
            ("host", &mut wanted.host),
            ("model", &mut wanted.model),
            ("effort", &mut wanted.effort),
        ] {
            if let Some(v) = named(key) {
                *slot = Some(v).filter(|v| !v.is_empty());
            }
        }
        if let Some(plan) = named("plan") {
            wanted.plan = !plan.is_empty();
        } else if named("prompt").is_some_and(|p| !p.is_empty()) {
            wanted.plan = false;
        }
        wanted
    }
}

/// The seat a schedule runs on. Its agent is `host` or `host/connection`; a schedule that names
/// none runs on the configured schedule default, else on the first installed agent that offers
/// what the launch needs. A model or an effort the schedule names is kept as written, whichever
/// way the agent was found.
///
/// # Errors
/// An agent that is not one, or no agent to run on, and what to do.
pub fn seat_of(wanted: &Wanted) -> Result<Seat, String> {
    let named = |v: &Option<String>| v.clone().filter(|v| !v.is_empty());
    let mut seat = match named(&wanted.host) {
        Some(host) => Seat::parse(&host)
            .filter(|seat| seat.model.is_none() && seat.effort.is_none())
            .ok_or_else(|| {
                format!("`{host}` is not an agent: name it as `host` or `host/connection`")
            })?,
        None if wanted.plan => super::agents::schedule_default(
            |host| crate::host_registry::worker_unavailable(host).is_none(),
            NEEDS_WORKER,
        )?,
        None => super::agents::schedule_default(
            |host| crate::host_registry::chat_unavailable(host).is_none(),
            NEEDS_CHAT,
        )?,
    };
    if let Some(model) = named(&wanted.model) {
        seat.model = Some(model);
    }
    if let Some(effort) = named(&wanted.effort) {
        seat.effort = Some(effort);
    }
    Ok(seat)
}

/// Whether the schedule's agent can do what the schedule asks of it, with the model and effort
/// it names: said before the schedule is saved and again before it runs.
///
/// # Errors
/// What the agent cannot do or apply, and what to do instead.
pub fn check(wanted: &Wanted) -> Result<Seat, String> {
    let seat = seat_of(wanted)?;
    if wanted.plan {
        if let Some(why) = crate::host_registry::worker_unavailable(&seat.host) {
            return Err(why);
        }
        nightshift_domain::worker_choice::launch_choice(
            &nightshift_infra::hosts::spelling(&seat.host),
            seat.model.as_deref().unwrap_or_default(),
            seat.effort.as_deref().unwrap_or_default(),
            &[],
        )?;
        if seat.connection.is_some() {
            super::agents::environment_for(&seat.host, seat.connection.as_deref())?;
        }
    } else {
        super::chat::Chat::check_seat(&seat)?;
    }
    Ok(seat)
}

/// [`check`] for a schedule about to be saved. A schedule that names no agent on a computer with
/// none to default to is saved as it is: there is nothing yet to check it against, and its run
/// says so.
fn check_before_saving(wanted: &Wanted) -> Result<(), ScheduleError> {
    let unnamed = wanted.host.as_deref().is_none_or(str::is_empty);
    if unnamed && seat_of(wanted).is_err() {
        return Ok(());
    }
    check(wanted).map(drop).map_err(ScheduleError::Invalid)
}

/// Why a schedules operation did not do what was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScheduleError {
    /// The request cannot be done as asked, in words a person reads.
    Invalid(String),
    /// No plugin copy is installed.
    PluginMissing,
    /// `ns schedule` refused, in its own words.
    Refused(String),
    /// A record cannot be read.
    Unreadable(String),
}

impl From<VerbError> for ScheduleError {
    fn from(e: VerbError) -> Self {
        match e {
            VerbError::PluginMissing => Self::PluginMissing,
            VerbError::Refused { stderr, .. } => Self::Refused(stderr.trim().to_owned()),
        }
    }
}

impl From<RunError> for ScheduleError {
    fn from(e: RunError) -> Self {
        Self::Unreadable(format!("{e:?}"))
    }
}

/// Where a schedule lives: the person's own folder, or a project's.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    pub person: bool,
    pub project: Option<PathBuf>,
}

impl Place {
    fn of(s: &Schedule) -> Self {
        Self {
            person: s.scope == value("SCHEDULE_SCOPES", "person"),
            project: s.project_path.as_ref().map(PathBuf::from),
        }
    }

    /// The folder its records are in.
    fn folder(&self) -> Result<PathBuf, ScheduleError> {
        let name = schedules_folder()?;
        match (&self.project, self.person) {
            (Some(project), false) => Ok(project.join(STATE_FOLDER).join(name)),
            _ => nightshift_infra::paths::user_folder()
                .map(|f| f.join(name))
                .ok_or_else(|| {
                    ScheduleError::Unreadable(
                        "no per-user folder for person schedules: set HOME".into(),
                    )
                }),
        }
    }
}

/// Where the layout keeps a schedules folder; the person's folder keeps the same name.
fn schedules_folder() -> Result<String, ScheduleError> {
    let table = nightshift_infra::layout_table()
        .map_err(|e| ScheduleError::Unreadable(format!("the layout table: {e:?}")))?;
    table
        .path_at(LAYOUT_VERSION, "schedules")
        .map(str::to_owned)
        .ok_or_else(|| ScheduleError::Unreadable("the layout keeps no schedules folder".into()))
}

/// The place a request names: the person, or a listed project by the app's id.
///
/// # Errors
/// The target names neither, or no listed project has that id.
pub fn place_of(target: &Value) -> Result<Place, ScheduleError> {
    let scope = target.get("scope").and_then(Value::as_str);
    if scope == Some(value("SCHEDULE_SCOPES", "person")) {
        return Ok(Place {
            person: true,
            project: None,
        });
    }
    let id = target
        .get("projectId")
        .and_then(Value::as_str)
        .filter(|_| scope == Some(value("SCHEDULE_SCOPES", "project")));
    let Some(id) = id else {
        return Err(ScheduleError::Invalid(
            "target must name the person, or a project by its id".into(),
        ));
    };
    match projects::by_id(id).map_err(ScheduleError::Unreadable)? {
        Some(p) => Ok(Place {
            person: false,
            project: Some(PathBuf::from(p.path)),
        }),
        None => Err(ScheduleError::Invalid(format!(
            "no project {id} in the person's project list"
        ))),
    }
}

/// A schedule's id as a request names it.
///
/// # Errors
/// It is not one.
pub fn id_of(v: Option<&Value>) -> Result<String, ScheduleError> {
    match v.and_then(Value::as_str) {
        Some(id)
            if (2..=ID_MAX).contains(&id.len())
                && id
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()) =>
        {
            Ok(id.to_owned())
        }
        Some(id) => Err(ScheduleError::Invalid(format!("no schedule called {id}"))),
        None => Err(ScheduleError::Invalid("id is required".into())),
    }
}

/// The plugin's flag for each field, so a person and an agent set a schedule with the plugin's
/// own words.
///
/// # Errors
/// A field that is not one, or a line break where one is not taken.
pub fn field_flags(fields: Option<&Value>) -> Result<Vec<String>, ScheduleError> {
    let Some(fields) = fields else {
        return Ok(Vec::new());
    };
    let f = fields
        .as_object()
        .ok_or_else(|| ScheduleError::Invalid("fields must be an object".into()))?;
    if let Some(c) = f.get("cadence") {
        if !c
            .as_str()
            .is_some_and(|c| list("CADENCES").iter().any(|k| k == c))
        {
            return Err(ScheduleError::Invalid(format!(
                "cadence must be one of {}",
                list("CADENCES").join(", ")
            )));
        }
    }
    let mut flags = Vec::new();
    for (key, flag) in [
        ("name", "--name"),
        ("cadence", "--cadence"),
        ("every", "--every"),
        ("time", "--time"),
        ("weekdays", "--weekdays"),
        ("monthday", "--monthday"),
        ("date", "--date"),
        ("timezone", "--timezone"),
        ("prompt", "--prompt"),
        ("plan", "--plan"),
        ("clean", "--clean"),
        ("skill", "--skill"),
        ("context", "--context"),
        ("host", "--host"),
        ("model", "--model"),
        ("effort", "--effort"),
        ("overlap", "--overlap"),
        ("missed", "--missed"),
        ("limit", "--limit"),
        ("projects", "--projects"),
    ] {
        let Some(v) = f.get(key) else { continue };
        let text = match v {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            Value::Array(items) => items
                .iter()
                .map(|i| i.as_str().map(str::to_owned))
                .collect::<Option<Vec<_>>>()
                .ok_or_else(|| ScheduleError::Invalid(format!("{flag} must list text")))?
                .join(","),
            _ => return Err(ScheduleError::Invalid(format!("{flag} cannot be {v}"))),
        };
        if text.contains('\n') && flag != "--prompt" && flag != "--context" {
            return Err(ScheduleError::Invalid(format!("{flag} must be one line")));
        }
        flags.extend([flag.to_owned(), text]);
    }
    Ok(flags)
}

/// Run `ns schedule <args>` for a schedule in `place`.
fn ns(place: &Place, args: &[String]) -> Result<String, ScheduleError> {
    let mut full = vec!["schedule".to_owned()];
    full.extend(args.iter().cloned());
    if place.person {
        full.extend(["--scope".to_owned(), "person".to_owned()]);
    }
    let cwd = place
        .project
        .clone()
        .or_else(nightshift_infra::paths::home)
        .unwrap_or_default();
    Ok(verbs::run_accepted(&cwd, &full, &[], |c| c == 0)?)
}

/// Every schedule the app can read, and each record it cannot, with why.
fn listing() -> (Vec<Schedule>, Vec<(String, String)>) {
    let mut sources: Vec<Place> = projects::list().map_or_else(
        |e| {
            eprintln!("ns ui: reading the project list for schedules failed: {e}");
            Vec::new()
        },
        |(_, all)| {
            all.into_iter()
                .filter(|p| p.state == State::Ready)
                .map(|p| Place {
                    person: false,
                    project: Some(PathBuf::from(p.path)),
                })
                .collect()
        },
    );
    sources.push(Place {
        person: true,
        project: None,
    });
    let (mut schedules, mut problems) = (Vec::new(), Vec::new());
    for place in sources {
        let folder = match place.folder() {
            Ok(f) => f,
            Err(e) => {
                problems.push((String::new(), format!("{e:?}")));
                continue;
            }
        };
        let names = file_names(&folder, |n| has_extension(n, "md")).unwrap_or_else(|e| {
            problems.push((
                folder.display().to_string(),
                format!("reading schedules in {} failed: {e:?}", folder.display()),
            ));
            Vec::new()
        });
        for name in names {
            let file = folder.join(&name);
            let shown = file.display().to_string();
            match text(&file) {
                Ok(Some(t)) => match scheduled::parse(
                    &t,
                    &shown,
                    place.project.as_deref().and_then(Path::to_str),
                ) {
                    Ok(s) => schedules.push(s),
                    Err(e) => problems.push((shown.clone(), e.reason(&shown))),
                },
                Ok(None) => {}
                Err(e) => problems.push((shown, format!("{e:?}"))),
            }
        }
    }
    (schedules, problems)
}

/// One schedule's run records, newest first.
///
/// # Errors
/// The runs folder is there but cannot be read.
pub fn runs(place: &Place, id: &str) -> Result<Vec<Run>, ScheduleError> {
    let dir = place.folder()?.join(RUNS_FOLDER).join(id);
    let outcomes = values("RUN_OUTCOMES");
    let mut out = Vec::new();
    for name in file_names(&dir, |n| has_extension(n, "md"))? {
        if let Some(t) = text(&dir.join(name))? {
            out.extend(scheduled::parse_run(&t, &outcomes));
        }
    }
    out.sort_by(|a, b| b.started.cmp(&a.started));
    Ok(out)
}

/// How a run ended.
fn outcome(key: &str) -> String {
    value("RUN_OUTCOMES", key).to_owned()
}

/// Record a run and answer its id.
/// Record that every due time of `s` from `first` through `last` was missed while the app was closed.
fn add_missed(s: &Schedule, first: i64, last: i64) -> Result<(), ScheduleError> {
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

fn add_run(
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
            l.strip_prefix(ADDED_RUN)
                .and_then(|r| r.split_whitespace().next())
                .map(str::to_owned)
        })
        .ok_or_else(|| {
            ScheduleError::Refused(format!(
                "ns schedule add did not name the new run for {}",
                s.id
            ))
        })
}

fn finish_run(s: &Schedule, run: &str, ended: i64, outcome_key: &str) -> Result<(), ScheduleError> {
    let args = [
        "change",
        "--run",
        run,
        "--schedule",
        &s.id,
        "--ended",
        &nightshift_domain::calendar::utc_text(ended),
        "--outcome",
        &outcome(outcome_key),
    ]
    .map(str::to_owned);
    ns(&Place::of(s), &args).map(drop)
}

/// A prompt run the scheduler started.
pub struct PromptRun {
    pub session_id: String,
    /// Says once how the run ended, by outcome key: `done`, `failed` or `stopped`.
    pub finished: std::sync::mpsc::Receiver<&'static str>,
    pub stop: Arc<dyn Fn() + Send + Sync>,
}

/// What starts a schedule's work.
pub trait Launcher: Send + Sync {
    /// Start the schedule's prompt as a chat session on its agent.
    ///
    /// # Errors
    /// The session cannot start.
    fn start_prompt(&self, s: &Schedule) -> Result<PromptRun, String>;
}

struct Running {
    run_id: String,
    name: String,
    stop: Arc<dyn Fn() + Send + Sync>,
}

#[derive(Default)]
struct Inner {
    schedules: Vec<Schedule>,
    problems: Vec<(String, String)>,
    due: BTreeMap<String, i64>,
    fingerprints: BTreeMap<String, String>,
    running: BTreeMap<String, Running>,
    queued: BTreeSet<String>,
    stopped: bool,
}

/// The app's timer for every schedule.
pub struct Scheduler {
    inner: Mutex<Inner>,
    launcher: Box<dyn Launcher>,
}

fn key(s: &Schedule) -> String {
    format!(
        "{}:{}:{}",
        s.scope,
        s.project_path.as_deref().unwrap_or(""),
        s.id
    )
}

fn zone_of(s: &Schedule) -> Option<Box<dyn scheduled::Zone>> {
    nightshift_infra::zones::zone(s.timezone.as_deref())
        .map_err(|e| {
            eprintln!(
                "ns ui: the schedule {} names a zone the app cannot read: {e}",
                s.file
            );
        })
        .ok()
}

fn now() -> i64 {
    nightshift_infra::clock::epoch_now()
}

/// One schedule as the screens list it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub schedule: Schedule,
    pub next_due: Option<String>,
    pub running: bool,
}

impl Scheduler {
    /// A scheduler that starts prompts with `launcher`; nothing runs until [`Scheduler::start`].
    #[must_use]
    pub fn new(launcher: Box<dyn Launcher>) -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(Inner::default()),
            launcher,
        })
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Read the schedules, settle what the closed app missed, and run the timer.
    pub fn start(self: &Arc<Self>) {
        let (schedules, problems) = listing();
        for (file, reason) in &problems {
            eprintln!("ns ui: a schedule record cannot be read and will not run: {file}: {reason}");
        }
        for s in &schedules {
            Self::close_left_open(s);
            self.catch_up(s);
        }
        {
            let mut inner = self.lock();
            inner.problems = problems;
            inner.schedules = schedules;
        }
        self.rearm_all();
        let me = Arc::clone(self);
        std::thread::spawn(move || loop {
            std::thread::sleep(TICK);
            if me.lock().stopped {
                return;
            }
            me.tick();
        });
    }

    fn close_left_open(s: &Schedule) {
        let open = runs(&Place::of(s), &s.id).map(|all| {
            all.into_iter()
                .filter(|r| r.ended.is_none())
                .map(|r| r.id)
                .collect::<Vec<_>>()
        });
        for run in open.unwrap_or_else(|e| {
            eprintln!("ns ui: reading the runs of {} failed: {e:?}", s.file);
            Vec::new()
        }) {
            match finish_run(s, &run, now(), "stopped") {
                Ok(()) => eprintln!("ns ui: the run {run} of {} was left open when the app last stopped; it is recorded as stopped", s.id),
                Err(e) => eprintln!("ns ui: closing the run {run} of {} failed: {e:?}", s.id),
            }
        }
    }

    fn catch_up(self: &Arc<Self>, s: &Schedule) {
        let Some(zone) = zone_of(s) else { return };
        let last = runs(&Place::of(s), &s.id).ok().and_then(|r| {
            r.first()
                .and_then(|r| nightshift_domain::calendar::utc_epoch(&r.started))
        });
        // Every due time the closed app missed, none dropped, as one stretch from the first to the
        // last: a long closure is one record, not one file per minute.
        let missed = scheduled::due_between(s, last.unwrap_or(s.created_at), now(), zone.as_ref())
            .filter(|t| !scheduled::paused_at(s, *t, zone.as_ref()))
            .fold(None, |span: Option<(i64, i64)>, at| {
                Some(span.map_or((at, at), |(first, _)| (first, at)))
            });
        let Some((first, last)) = missed else {
            return;
        };
        if s.run_missed {
            self.fire(s);
            return;
        }
        if let Err(e) = add_missed(s, first, last) {
            eprintln!(
                "ns ui: recording the missed runs of {} from {first} to {last} failed: {e:?}",
                s.id
            );
        }
    }

    /// The next due time of `s` that no pause holds, from now.
    fn next_free(s: &Schedule) -> Option<i64> {
        if !s.active {
            return None;
        }
        let zone = zone_of(s)?;
        let mut due = scheduled::next_due(s, now(), zone.as_ref());
        while let Some(at) = due.filter(|at| scheduled::paused_at(s, *at, zone.as_ref())) {
            due = scheduled::next_due(s, at, zone.as_ref());
        }
        due
    }

    fn rearm_all(&self) {
        let mut inner = self.lock();
        let schedules = inner.schedules.clone();
        inner.due.clear();
        inner.fingerprints.clear();
        for s in &schedules {
            inner.fingerprints.insert(key(s), format!("{s:?}"));
            if let Some(at) = Self::next_free(s) {
                inner.due.insert(key(s), at);
            }
        }
    }

    fn tick(self: &Arc<Self>) {
        let t = now();
        let due: Vec<Schedule> = {
            let inner = self.lock();
            inner
                .schedules
                .iter()
                .filter(|s| inner.due.get(&key(s)).is_some_and(|at| *at <= t))
                .cloned()
                .collect()
        };
        for s in due {
            self.fire(&s);
            let next = Self::next_free(&s);
            let mut inner = self.lock();
            match next {
                Some(at) => inner.due.insert(key(&s), at),
                None => inner.due.remove(&key(&s)),
            };
        }
    }

    /// Read the records again: a changed schedule gets a new due time, a removed one loses it.
    pub fn reload(&self) {
        if self.lock().stopped {
            return;
        }
        let (schedules, problems) = listing();
        let mut inner = self.lock();
        let keys: BTreeSet<String> = schedules.iter().map(key).collect();
        inner.due.retain(|k, _| keys.contains(k));
        inner.fingerprints.retain(|k, _| keys.contains(k));
        for s in &schedules {
            let print = format!("{s:?}");
            if inner.fingerprints.get(&key(s)) != Some(&print) {
                inner.fingerprints.insert(key(s), print);
                match Self::next_free(s) {
                    Some(at) => inner.due.insert(key(s), at),
                    None => inner.due.remove(&key(s)),
                };
            }
        }
        inner.schedules = schedules;
        inner.problems = problems;
    }

    /// Every schedule with its next due time while the app is open, and whether it is running.
    #[must_use]
    pub fn summaries(&self) -> Vec<Summary> {
        let inner = self.lock();
        let t = now();
        inner
            .schedules
            .iter()
            .map(|s| {
                let next = zone_of(s).and_then(|z| {
                    (!scheduled::paused_at(s, t, z.as_ref()))
                        .then(|| scheduled::next_due(s, t, z.as_ref()))
                        .flatten()
                });
                Summary {
                    schedule: s.clone(),
                    next_due: next.map(nightshift_domain::calendar::utc_text),
                    running: inner.running.contains_key(&key(s)),
                }
            })
            .collect()
    }

    /// The records the app cannot read, each with why; they never run.
    #[must_use]
    pub fn problems(&self) -> Vec<(String, String)> {
        self.lock().problems.clone()
    }

    /// Run a schedule now, as its own time would, overlap rule included.
    ///
    /// # Errors
    /// No such schedule in that place.
    pub fn run_now(self: &Arc<Self>, place: &Place, id: &str) -> Result<(), ScheduleError> {
        let found = self
            .lock()
            .schedules
            .iter()
            .find(|s| s.id == id && Place::of(s) == *place)
            .cloned();
        let s = found.ok_or_else(|| {
            ScheduleError::Invalid(format!(
                "no schedule {id} in {}",
                if place.person {
                    "the person's schedules".to_owned()
                } else {
                    place
                        .project
                        .as_ref()
                        .map_or_default(|p| p.display().to_string())
                }
            ))
        })?;
        self.fire(&s);
        Ok(())
    }

    /// The names of the prompt runs closing the app will stop.
    #[must_use]
    pub fn running_names(&self) -> Vec<String> {
        self.lock()
            .running
            .values()
            .map(|r| r.name.clone())
            .collect()
    }

    /// Stop the timer and every prompt run, each recorded as stopped.
    pub fn stop(&self) {
        let stopping: Vec<(String, Running)> = {
            let mut inner = self.lock();
            inner.stopped = true;
            std::mem::take(&mut inner.running).into_iter().collect()
        };
        let schedules = self.lock().schedules.clone();
        for (k, run) in stopping {
            (run.stop)();
            if let Some(s) = schedules.iter().find(|s| key(s) == k) {
                if let Err(e) = finish_run(s, &run.run_id, now(), "stopped") {
                    eprintln!("ns ui: recording the stop of {} failed: {e:?}", s.id);
                }
            }
        }
    }

    fn fire(self: &Arc<Self>, s: &Schedule) {
        let k = key(s);
        let started = now();
        if self.held_back(s, &k, started) {
            return;
        }
        if s.kind == "plan" {
            Self::fire_plan(s, started);
            return;
        }
        if s.kind == nightshift_domain::scheduled::KIND_CLEAN {
            Self::fire_clean(s, started);
            return;
        }
        let Some((run_id, prompt)) = self.start_prompt(s, started) else {
            return;
        };
        let PromptRun { finished, stop, .. } = prompt;
        self.lock().running.insert(
            k.clone(),
            Running {
                run_id: run_id.clone(),
                name: s.name.clone(),
                stop,
            },
        );
        let me = Arc::clone(self);
        let s = s.clone();
        std::thread::spawn(move || me.see_through(&s, &k, &run_id, &finished));
    }

    /// Whether a schedule that comes due while its last run still runs waits: queued when it
    /// queues, otherwise recorded as skipped.
    fn held_back(&self, s: &Schedule, k: &str, started: i64) -> bool {
        let mut inner = self.lock();
        if !inner.running.contains_key(k) {
            return false;
        }
        if s.queue {
            inner.queued.insert(k.to_owned());
            return true;
        }
        drop(inner);
        if let Err(e) = add_run(s, started, Some("skipped"), None, None) {
            eprintln!("ns ui: recording a skipped run of {} failed: {e:?}", s.id);
        }
        true
    }

    /// Starts the schedule's prompt and records its run. A prompt that does not start is
    /// recorded as failed; one whose run cannot be recorded is stopped.
    fn start_prompt(&self, s: &Schedule, started: i64) -> Option<(String, PromptRun)> {
        let prompt = match self.launcher.start_prompt(s) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("ns ui: the scheduled prompt {} did not start: {e}", s.id);
                if let Err(e) = add_run(s, started, Some("failed"), None, None) {
                    eprintln!(
                        "ns ui: recording the failed start of {} failed: {e:?}",
                        s.id
                    );
                }
                return None;
            }
        };
        match add_run(s, started, None, Some(&prompt.session_id), None) {
            Ok(id) => Some((id, prompt)),
            Err(e) => {
                eprintln!(
                    "ns ui: recording the run of {} failed, so the prompt is stopped: {e:?}",
                    s.id
                );
                (prompt.stop)();
                None
            }
        }
    }

    /// Waits for a prompt run to end, within the schedule's limit when it has one, records the
    /// end, and fires the schedule again when it came due meanwhile.
    fn see_through(
        self: &Arc<Self>,
        s: &Schedule,
        k: &str,
        run_id: &str,
        finished: &std::sync::mpsc::Receiver<&'static str>,
    ) {
        let limit = s
            .limit_minutes
            .and_then(|m| u64::try_from(m).ok())
            .map(|m| Duration::from_secs(m * 60));
        let ended = match limit {
            Some(l) => finished.recv_timeout(l).unwrap_or_else(|_| {
                // The stop runs after the lock is let go: it waits for the agent to exit.
                let stop = self.lock().running.get(k).map(|r| Arc::clone(&r.stop));
                if let Some(stop) = stop {
                    stop();
                }
                "stopped"
            }),
            None => finished.recv().unwrap_or("stopped"),
        };
        // A run that `stop` already recorded has left the running list.
        if self.lock().running.remove(k).is_none() {
            return;
        }
        if let Err(e) = finish_run(s, run_id, now(), ended) {
            eprintln!("ns ui: recording the end of {} failed: {e:?}", s.id);
        }
        let again = self.lock().queued.remove(k);
        if again {
            self.fire(s);
        }
    }

    /// Run Cleaner on the schedule's project, previewing or applying as the schedule says: no
    /// agent starts, and the run is recorded done or failed.
    fn fire_clean(s: &Schedule, started: i64) {
        let Some(project) = &s.project_path else {
            eprintln!("ns ui: the cleanup schedule {} names no project", s.id);
            if let Err(e) = add_run(s, started, Some("failed"), None, None) {
                eprintln!("ns ui: recording the run of {} failed: {e:?}", s.id);
            }
            return;
        };
        let mut args = vec!["clean".to_owned(), "--project".to_owned(), project.clone()];
        if s.clean.as_deref() == Some("apply") {
            args.push("--apply".to_owned());
        }
        let outcome = match super::verbs::run_accepted(Path::new(project), &args, &[], |c| c == 0) {
            Ok(_) => "done",
            Err(e) => {
                eprintln!("ns ui: the scheduled cleanup {} failed: {e:?}", s.id);
                "failed"
            }
        };
        let recorded = add_run(s, started, Some(outcome), None, None);
        if let Err(e) = recorded {
            eprintln!("ns ui: recording the run of {} failed: {e:?}", s.id);
        }
    }

    fn fire_plan(s: &Schedule, started: i64) {
        let started_run = match (&s.project_path, &s.plan) {
            (Some(project), Some(plan)) => check(&Wanted::of(s)).and_then(|seat| {
                let env = super::agents::environment_for(&seat.host, seat.connection.as_deref())?;
                let request = super::run_actions::Start {
                    plan: plan.clone(),
                    host: seat.host,
                    connection: seat.connection,
                    background: true,
                    model: seat.model,
                    effort: seat.effort,
                    settings: None,
                    branch: None,
                };
                super::run_actions::start(Path::new(project), &request, &env)
                    .map_err(|e| format!("{e:?}"))
            }),
            _ => Err(format!(
                "the schedule {} starts a plan but names no project or plan",
                s.id
            )),
        };
        let recorded = match started_run {
            Ok(shift) => add_run(s, started, None, None, Some(&shift)),
            Err(e) => {
                eprintln!("ns ui: the scheduled plan {} did not start: {e}", s.id);
                add_run(s, started, Some("failed"), None, None)
            }
        };
        if let Err(e) = recorded {
            eprintln!("ns ui: recording the run of {} failed: {e:?}", s.id);
        }
    }
}

/// Add a schedule in `place` from the request's fields.
///
/// # Errors
/// A field is not one, no plugin, or `ns schedule` refused.
pub fn add(place: &Place, fields: Option<&Value>) -> Result<(), ScheduleError> {
    check_before_saving(&Wanted::with_fields(None, fields))?;
    let mut args = vec!["add".to_owned()];
    args.extend(field_flags(fields)?);
    ns(place, &args).map(drop)
}

/// Change, pause, resume or remove the schedule `id`.
///
/// # Errors
/// A field is not one, no plugin, or `ns schedule` refused.
pub fn act(
    place: &Place,
    verb: &str,
    id: &str,
    body: &Map<String, Value>,
) -> Result<(), ScheduleError> {
    let mut args = vec![verb.to_owned(), id.to_owned()];
    match verb {
        "change" => {
            let (all, _) = listing();
            let kept = all.iter().find(|s| {
                let at = Place::of(s);
                s.id == id && at.person == place.person && at.project == place.project
            });
            check_before_saving(&Wanted::with_fields(kept, body.get("fields")))?;
            args.extend(field_flags(body.get("fields"))?);
        }
        "pause" => match body.get("until") {
            None => {}
            Some(Value::String(day))
                if day.len() == 10 && nightshift_domain::schedule::date_ok(day) =>
            {
                args.extend(["--until".to_owned(), day.clone()]);
            }
            Some(_) => {
                return Err(ScheduleError::Invalid(
                    "until must be a day, YYYY-MM-DD".into(),
                ))
            }
        },
        _ => {}
    }
    ns(place, &args).map(drop)
}
