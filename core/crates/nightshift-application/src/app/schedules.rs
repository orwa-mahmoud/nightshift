//! Schedules while the app is open: each ready project's schedules and the person's own, read from
//! their records, run by one timer thread at their due times, and changed through the plugin's
//! `ns schedule`, so the records keep one writer. Nothing is registered with the operating system:
//! no schedule comes due while the app is closed. A prompt at work when the app ends goes no
//! further than the command in its agent's hands, and the next start records it as stopped; a
//! plan's shift goes on under its own watchman, and its run ends when the shift leaves its work.

mod plan_runs;
mod request;
mod wanted;

pub use request::{field_flags, id_of, place_of, Place};

use plan_runs::PlanRun;
use wanted::check_before_saving;
pub use wanted::{check, seat_of, Wanted};

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde_json::{Map, Value};

use nightshift_domain::agent_identity::Seat;
use nightshift_domain::layout::LAYOUT_VERSION;
use nightshift_domain::scheduled::{self, Schedule, Start};

use super::contract::{list, value, values};
use super::plugin::NoCopy;
use super::projects::{self, State};
use super::records::{file_names, has_extension, text, RecordError};
use super::verbs::{self, VerbError};

/// How often the timer looks at what is due.
const TICK: Duration = Duration::from_secs(1);
/// How many seconds late a start is still on time: one that waited for another. A computer that slept
/// is later.
const ON_TIME: i64 = 10 * 60;
/// The longest id a schedule has.
const ID_MAX: usize = 16;
/// What a schedule's launch needs of its agent, for the words that say so.
const NEEDS_CHAT: &str = "hold a conversation with the app";
const NEEDS_WORKER: &str = "work a plan unattended";

/// Why a schedules operation did not do what was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScheduleError {
    /// The request cannot be done as asked, in words a person reads.
    Invalid(String),
    /// No copy of the plugin can do it.
    NoCopy(NoCopy),
    /// `ns schedule` refused, in its own words.
    Refused(String),
    /// A record cannot be read.
    Unreadable(String),
}

impl From<VerbError> for ScheduleError {
    fn from(e: VerbError) -> Self {
        match e {
            VerbError::NoCopy(why) => Self::NoCopy(why),
            VerbError::Refused { stderr, .. } => Self::Refused(stderr.trim().to_owned()),
        }
    }
}

impl From<RecordError> for ScheduleError {
    fn from(e: RecordError) -> Self {
        Self::Unreadable(format!("{e:?}"))
    }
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
fn outcome(key: &str) -> String {
    value("START_OUTCOMES", key).to_owned()
}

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

/// Record a start and answer its id: `session` is the conversation a prompt's start began, `shift`
/// the shift a plan's did.
fn add_start(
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
struct Ending {
    at: i64,
    /// By key: `done`, `failed` or `stopped`.
    outcome: &'static str,
    /// What its agents used, when their records say.
    tokens: Option<u64>,
}

fn finish_start(s: &Schedule, start: &str, ending: &Ending) -> Result<(), ScheduleError> {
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

/// The conversation a prompt's start began.
pub struct PromptSession {
    pub session_id: String,
    /// Says once how the prompt ended, by outcome key: `done`, `failed` or `stopped`.
    pub finished: std::sync::mpsc::Receiver<&'static str>,
    pub stop: Stop,
    pub used: Used,
}

/// What stops a scheduled prompt.
type Stop = Arc<dyn Fn() + Send + Sync>;

/// The tokens a scheduled prompt has used, when its agent has said.
type Used = Box<dyn Fn() -> Option<u64> + Send>;

/// What starts a schedule's work.
pub trait Launcher: Send + Sync {
    /// Start the schedule's prompt as a chat session on its agent.
    ///
    /// # Errors
    /// The session cannot start.
    fn start_prompt(&self, s: &Schedule) -> Result<PromptSession, String>;
}

#[derive(Default)]
struct Inner {
    schedules: Vec<Schedule>,
    problems: Vec<(String, String)>,
    due: BTreeMap<String, i64>,
    fingerprints: BTreeMap<String, String>,
    /// The prompts at work, each by its schedule's key.
    running: BTreeMap<String, Stop>,
    queued: BTreeSet<String>,
    /// The plans' shifts at work.
    plans: Vec<PlanRun>,
    /// The plans and the cleanups that came due and are still being started, each by its schedule's
    /// key.
    starting: BTreeSet<String>,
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

/// The file `turn` held for this app; `None` while another app holds it.
fn take_turn(turn: &Path) -> Option<std::fs::File> {
    let held = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(turn)
        .map_err(std::fs::TryLockError::Error)
        .and_then(|file| file.try_lock().map(|()| file));
    match held {
        Ok(file) => Some(file),
        Err(std::fs::TryLockError::WouldBlock) => None,
        Err(std::fs::TryLockError::Error(e)) => {
            eprintln!(
                "ns ui: your schedules do not run: {} cannot be used: {e}",
                turn.display()
            );
            None
        }
    }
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

/// When the record of `s` was last written, in epoch seconds: made, changed, paused or resumed.
fn changed_at(s: &Schedule) -> Option<i64> {
    let written = std::fs::metadata(&s.file).and_then(|m| m.modified());
    match written {
        Ok(at) => nightshift_infra::clock::epoch_of(at),
        Err(e) => {
            eprintln!(
                "ns ui: when the schedule {} changed cannot be read: {e}",
                s.file
            );
            None
        }
    }
}

fn now() -> i64 {
    nightshift_infra::clock::epoch_now()
}

/// One schedule as the screens list it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub schedule: Schedule,
    /// Whether a pause holds now.
    pub paused: bool,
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

    /// Run the person's schedules, as the one app that does: the first to hold `turn`, a file of
    /// theirs, which the system lets go however that app ends. Any other lists them, follows the runs
    /// it starts itself, and takes over once it is free.
    pub fn start(self: &Arc<Self>, turn: &Path) {
        let mut mine = take_turn(turn);
        if mine.is_some() {
            self.settle();
        } else {
            eprintln!("ns ui: another app runs your schedules; this one takes over when it stops");
            self.reload();
        }
        let (me, turn) = (Arc::clone(self), turn.to_path_buf());
        std::thread::spawn(move || loop {
            std::thread::sleep(TICK);
            if mine.is_none() {
                mine = take_turn(&turn);
                if mine.is_none() {
                    me.close_plans();
                    continue;
                }
                me.settle();
            }
            me.tick();
        });
    }

    /// List the schedules and leave their times to the person's own app: this one follows only the
    /// runs it starts itself.
    pub fn list_only(self: &Arc<Self>) {
        self.reload();
        let me = Arc::clone(self);
        std::thread::spawn(move || loop {
            std::thread::sleep(TICK);
            me.close_plans();
        });
    }

    /// Read the schedules and settle what nobody ran while no app did.
    fn settle(self: &Arc<Self>) {
        let (schedules, problems) = listing();
        for (file, reason) in &problems {
            eprintln!("ns ui: a schedule record cannot be read and will not run: {file}: {reason}");
        }
        for s in &schedules {
            self.take_up_left_open(s);
            self.catch_up(s);
        }
        {
            let mut inner = self.lock();
            inner.problems = problems;
            inner.schedules = schedules;
        }
        self.rearm_all();
    }

    /// The runs an earlier app left without an end: a prompt's ended with that app, and a plan's is
    /// followed until its shift leaves its work.
    fn take_up_left_open(&self, s: &Schedule) {
        let runs = starts(&Place::of(s), &s.id).unwrap_or_else(|e| {
            eprintln!("ns ui: reading the runs of {} failed: {e:?}", s.file);
            Vec::new()
        });
        for run in runs.iter().filter(|r| r.is_open()) {
            if run.shift.is_some() {
                self.follow(s, PlanRun::left_open(s, run));
                continue;
            }
            let start = &run.id;
            let ending = Ending {
                at: now(),
                outcome: "stopped",
                tokens: None,
            };
            match finish_start(s, start, &ending) {
                Ok(()) => eprintln!("ns ui: the run {start} of {} was left open when the app last stopped; it is recorded as stopped", s.id),
                Err(e) => eprintln!("ns ui: closing the run {start} of {} failed: {e:?}", s.id),
            }
        }
    }

    /// Follows the run of a plan until its shift leaves its work.
    fn follow(&self, s: &Schedule, run: Result<Option<PlanRun>, RecordError>) {
        match run {
            Ok(Some(run)) => {
                let mut inner = self.lock();
                if !inner.plans.iter().any(|known| known.is(&run)) {
                    inner.plans.push(run);
                }
            }
            Ok(None) => {}
            Err(e) => eprintln!(
                "ns ui: the shift the schedule {} started cannot be followed: {e:?}",
                s.id
            ),
        }
    }

    /// Records the end of each plan's run whose shift has left its work.
    fn close_plans(&self) {
        let runs = std::mem::take(&mut self.lock().plans);
        let (at_work, over): (Vec<_>, Vec<_>) = runs.into_iter().partition(PlanRun::at_work);
        self.lock().plans.extend(at_work);
        for run in over {
            run.close();
        }
    }

    /// Settles the due times that passed while the app was closed or the computer slept: one start
    /// for them all, or a record that they were missed, as the schedule says.
    fn catch_up(self: &Arc<Self>, s: &Schedule) {
        let Some(zone) = zone_of(s) else { return };
        let runs = match starts(&Place::of(s), &s.id) {
            Ok(runs) => runs,
            Err(e) => {
                eprintln!("ns ui: what {} missed is not known: {e:?}", s.file);
                return;
            }
        };
        // Every due time that was missed, none dropped, as one stretch from the first to the
        // last: a long closure is one record, not one file per minute.
        let missed = scheduled::missed(s, &runs, changed_at(s), now(), zone.as_ref());
        let Some((first, last)) = missed else {
            return;
        };
        if s.run_missed {
            self.fire_due(s);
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
        scheduled::next_start(s, now(), zone_of(s)?.as_ref())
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
        self.close_plans();
        let t = now();
        let due: Vec<(Schedule, i64)> = {
            let inner = self.lock();
            let due_at = |s: &Schedule| inner.due.get(&key(s)).copied().filter(|at| *at <= t);
            inner
                .schedules
                .iter()
                .filter_map(|s| Some((s.clone(), due_at(s)?)))
                .collect()
        };
        for (s, at) in due {
            if s.run_missed || t - at <= ON_TIME {
                self.fire_due(&s);
            } else {
                self.catch_up(&s);
            }
            let next = Self::next_free(&s);
            let mut inner = self.lock();
            match next {
                Some(at) => inner.due.insert(key(&s), at),
                None => inner.due.remove(&key(&s)),
            };
        }
    }

    /// Read the records again.
    pub fn reload(&self) {
        let (schedules, problems) = listing();
        self.take(schedules, problems);
    }

    /// Takes the records as they stand now: a changed schedule gets a new due time, and one that is
    /// paused now loses the run it had waiting; a removed one loses both.
    fn take(&self, schedules: Vec<Schedule>, problems: Vec<(String, String)>) {
        let mut inner = self.lock();
        let keys: BTreeSet<String> = schedules.iter().map(key).collect();
        inner.due.retain(|k, _| keys.contains(k));
        inner.queued.retain(|k| keys.contains(k));
        inner.fingerprints.retain(|k, _| keys.contains(k));
        inner.plans.retain(|run| keys.contains(&run.schedule_key()));
        for s in &schedules {
            let print = format!("{s:?}");
            if inner.fingerprints.get(&key(s)) != Some(&print) {
                inner.fingerprints.insert(key(s), print);
                if zone_of(s).is_none_or(|z| scheduled::paused_at(s, now(), z.as_ref())) {
                    inner.queued.remove(&key(s));
                }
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
        let plans: BTreeSet<String> = inner.plans.iter().map(PlanRun::schedule_key).collect();
        inner
            .schedules
            .iter()
            .map(|s| {
                let zone = zone_of(s);
                let zone = zone.as_deref();
                let paused = zone.map_or(!s.active, |z| scheduled::paused_at(s, t, z));
                let next = zone
                    .filter(|_| !paused)
                    .and_then(|z| scheduled::next_start(s, t, z));
                Summary {
                    schedule: s.clone(),
                    paused,
                    next_due: next.map(nightshift_domain::calendar::utc_text),
                    running: inner.running.contains_key(&key(s))
                        || plans.contains(&key(s))
                        || inner.starting.contains(&key(s)),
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

    /// Runs a schedule that came due. A plan's start can take long, as its checks run first, and so
    /// can a cleanup: each goes on beside the timer, so no other schedule waits for it.
    fn fire_due(self: &Arc<Self>, s: &Schedule) {
        if !s.starts_plan() && s.kind != scheduled::KIND_CLEAN {
            self.fire(s);
            return;
        }
        let k = key(s);
        if !self.lock().starting.insert(k.clone()) {
            eprintln!(
                "ns ui: the schedule {} came due again while it was starting",
                s.id
            );
            return;
        }
        let (me, s) = (Arc::clone(self), s.clone());
        std::thread::spawn(move || {
            me.fire(&s);
            me.lock().starting.remove(&k);
        });
    }

    fn fire(self: &Arc<Self>, s: &Schedule) {
        let k = key(s);
        let started = now();
        if self.held_back(s, &k, started) {
            return;
        }
        if s.starts_plan() {
            self.fire_plan(s, started);
            return;
        }
        if s.kind == scheduled::KIND_CLEAN {
            Self::fire_clean(s, started);
            return;
        }
        let Some((start_id, prompt)) = self.start_prompt(s, started) else {
            return;
        };
        self.lock()
            .running
            .insert(k.clone(), Arc::clone(&prompt.stop));
        let me = Arc::clone(self);
        let s = s.clone();
        std::thread::spawn(move || me.see_through(&s, &k, &start_id, &prompt));
    }

    /// Whether a schedule that comes due while its last prompt still works waits: queued when it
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
        if let Err(e) = add_start(s, started, Some("skipped"), None, None) {
            eprintln!("ns ui: recording a skipped run of {} failed: {e:?}", s.id);
        }
        true
    }

    /// Starts the schedule's prompt and records the start. A prompt that does not start is
    /// recorded as failed; one whose start cannot be recorded is stopped.
    fn start_prompt(&self, s: &Schedule, started: i64) -> Option<(String, PromptSession)> {
        let prompt = match self.launcher.start_prompt(s) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("ns ui: the scheduled prompt {} did not start: {e}", s.id);
                if let Err(e) = add_start(s, started, Some("failed"), None, None) {
                    eprintln!("ns ui: recording the failed run of {} failed: {e:?}", s.id);
                }
                return None;
            }
        };
        match add_start(s, started, None, Some(&prompt.session_id), None) {
            Ok(id) => Some((id, prompt)),
            Err(e) => {
                eprintln!(
                    "ns ui: recording the run of the prompt {} failed, so it is stopped: {e:?}",
                    s.id
                );
                (prompt.stop)();
                None
            }
        }
    }

    /// Waits for a scheduled prompt to end, within the schedule's limit when it has one, records the
    /// end, and fires the schedule again when it came due meanwhile.
    fn see_through(
        self: &Arc<Self>,
        s: &Schedule,
        k: &str,
        start_id: &str,
        prompt: &PromptSession,
    ) {
        let finished = &prompt.finished;
        let limit = s
            .limit_minutes
            .and_then(|m| u64::try_from(m).ok())
            .map(|m| Duration::from_secs(m * 60));
        let outcome = match limit {
            Some(l) => finished.recv_timeout(l).unwrap_or_else(|_| {
                // The stop runs after the lock is let go: it waits for the agent to exit.
                let stop = self.lock().running.get(k).cloned();
                if let Some(stop) = stop {
                    stop();
                }
                "stopped"
            }),
            None => finished.recv().unwrap_or("stopped"),
        };
        self.lock().running.remove(k);
        let ending = Ending {
            at: now(),
            outcome,
            tokens: (prompt.used)(),
        };
        if let Err(e) = finish_start(s, start_id, &ending) {
            eprintln!("ns ui: recording the end of {} failed: {e:?}", s.id);
        }
        if let Some(s) = self.next_queued(k) {
            self.fire(&s);
        }
    }

    /// The schedule under the key `k` as its record stands now, when a run of it waited for the last
    /// one to end. One that was removed meanwhile runs no more.
    fn next_queued(&self, k: &str) -> Option<Schedule> {
        let mut inner = self.lock();
        if !inner.queued.remove(k) {
            return None;
        }
        inner.schedules.iter().find(|s| key(s) == k).cloned()
    }

    /// Run Cleaner on the schedule's project, previewing or applying as the schedule says: no
    /// agent starts, and the start is recorded done or failed.
    fn fire_clean(s: &Schedule, started: i64) {
        let Some(project) = &s.project_path else {
            eprintln!("ns ui: the cleanup schedule {} names no project", s.id);
            if let Err(e) = add_start(s, started, Some("failed"), None, None) {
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
        let recorded = add_start(s, started, Some(outcome), None, None);
        if let Err(e) = recorded {
            eprintln!("ns ui: recording the run of {} failed: {e:?}", s.id);
        }
    }

    fn fire_plan(&self, s: &Schedule, started: i64) {
        let shift = match (&s.project_path, &s.plan) {
            (Some(project), Some(plan)) => check(&Wanted::of(s)).and_then(|seat| {
                let env =
                    super::agents::worker_environment(&seat.host, seat.connection.as_deref())?;
                let request = super::shift_actions::Start {
                    target: super::shift_actions::Target::Plan(plan.clone()),
                    host: seat.host,
                    connection: seat.connection,
                    background: true,
                    model: seat.model,
                    effort: seat.effort,
                    settings: None,
                    branch: None,
                    branch_instruction: None,
                    trust_folder: false,
                };
                super::shift_actions::start(Path::new(project), &request, &env)
                    .map(|started| started.shift)
                    .map_err(|e| format!("{e:?}"))
            }),
            _ => Err(format!(
                "the schedule {} starts a plan but names no project or plan",
                s.id
            )),
        };
        let recorded = match shift {
            Ok(shift) => add_start(s, started, None, None, Some(&shift))
                .map(|run| self.follow(s, PlanRun::of(s, &run, &shift))),
            Err(e) => {
                eprintln!("ns ui: the scheduled plan {} did not start: {e}", s.id);
                add_start(s, started, Some("failed"), None, None).map(drop)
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
    check_before_saving(&Wanted::with_fields(place.project.as_deref(), None, fields))?;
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
            check_before_saving(&Wanted::with_fields(
                place.project.as_deref(),
                kept,
                body.get("fields"),
            ))?;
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

#[cfg(test)]
mod tests {
    use super::*;

    struct NoLauncher;

    impl Launcher for NoLauncher {
        fn start_prompt(&self, s: &Schedule) -> Result<PromptSession, String> {
            Err(format!("{} starts nothing in this test", s.id))
        }
    }

    fn prompt(text: &str, extra: &str) -> Schedule {
        let record = format!(
            "---\nid: ab12\nscope: person\nname: Nightly\nstatus: active\ncadence: hours\nevery: 1\nkind: prompt\noverlap: queue\nmissed: skip\n{extra}created: 2026-12-01 08:00 (UTC+04:00)\n---\n# Nightly\n\n## Prompt\n\n{text}\n"
        );
        scheduled::parse(&record, "nightly-ab12.md", None).expect("the record reads")
    }

    /// A run came due while the last one still worked, and the record then became `now`.
    fn queued_then(now: Vec<Schedule>) -> Option<Schedule> {
        let scheduler = Scheduler::new(Box::new(NoLauncher));
        let first = prompt("the first text", "");
        let k = key(&first);
        scheduler.take(vec![first], Vec::new());
        scheduler.lock().queued.insert(k.clone());
        scheduler.take(now, Vec::new());
        scheduler.next_queued(&k)
    }

    #[test]
    fn a_waiting_run_follows_the_schedule_as_it_stands_when_its_turn_comes() {
        let asks = |now| queued_then(now).and_then(|s| s.prompt);
        assert_eq!(
            asks(vec![prompt("the first text", "")]).as_deref(),
            Some("the first text")
        );
        assert_eq!(
            asks(vec![prompt("the second text", "")]).as_deref(),
            Some("the second text")
        );
        assert_eq!(asks(Vec::new()), None, "it was removed");
        let paused = Schedule {
            active: false,
            ..prompt("the first text", "")
        };
        assert_eq!(asks(vec![paused]), None, "it was paused");
    }
}
