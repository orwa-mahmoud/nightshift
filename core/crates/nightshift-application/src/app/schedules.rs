//! Schedules while the app is open: each ready project's schedules and the person's own, read from
//! their records, run by one timer thread at their due times, and changed through the plugin's
//! `ns schedule`, so the records keep one writer. Nothing is registered with the operating system:
//! no schedule comes due while the app is closed. A prompt at work when the app ends goes no
//! further than the command in its agent's hands, and the next start records it as stopped; a
//! plan's shift goes on under its own watchman, and its run ends when the shift leaves its work.

mod catching_up;
mod firing;
mod plan_runs;
mod request;
mod starts;
mod wanted;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

pub use firing::PromptSession;
use firing::Stop;
use nightshift_domain::scheduled;
use nightshift_domain::scheduled::Schedule;
use plan_runs::PlanRun;
pub use request::{field_flags, id_of, place_of, Place};
use serde_json::{Map, Value};
pub use starts::{starts, starts_of};
use wanted::check_before_saving;
pub use wanted::{check, seat_of, Wanted};

use super::plugin::NoCopy;
use super::projects::State;
use super::records::{file_names, has_extension, text, RecordError};
use super::verbs::VerbError;
use super::{projects, verbs};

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
        .or_else(crate::project::paths::home)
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
fn take_turn(turn: &Path) -> Option<crate::system::fs::File> {
    let held = crate::system::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(turn)
        .map_err(crate::system::fs::TryLockError::Error)
        .and_then(|file| file.try_lock().map(|()| file));
    match held {
        Ok(file) => Some(file),
        Err(crate::system::fs::TryLockError::WouldBlock) => None,
        Err(crate::system::fs::TryLockError::Error(e)) => {
            eprintln!(
                "ns ui: your schedules do not run: {} cannot be used: {e}",
                turn.display()
            );
            None
        }
    }
}

fn zone_of(s: &Schedule) -> Option<Box<dyn scheduled::Zone>> {
    crate::system::zones::zone(s.timezone.as_deref())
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
    let written = crate::system::fs::metadata(&s.file).and_then(|m| m.modified());
    match written {
        Ok(at) => crate::system::clock::epoch_of(at),
        Err(e) => {
            eprintln!(
                "ns ui: when the schedule {} changed cannot be read: {e}",
                s.file
            );
            None
        }
    }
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
            crate::system::clock::sleep(TICK);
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
            crate::system::clock::sleep(TICK);
            me.close_plans();
        });
    }

    /// The next due time of `s` that no pause holds, from now.
    fn next_free(s: &Schedule) -> Option<i64> {
        scheduled::next_start(s, crate::system::clock::epoch_now(), zone_of(s)?.as_ref())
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
        let t = crate::system::clock::epoch_now();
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
                if zone_of(s).is_none_or(|z| {
                    scheduled::paused_at(s, crate::system::clock::epoch_now(), z.as_ref())
                }) {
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
        let t = crate::system::clock::epoch_now();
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
}

/// Add a schedule in `place` from the request's fields.
///
/// # Errors
/// A field is not one, no plugin, or `ns schedule` refused.
pub fn add(place: &Place, fields: Option<&Value>) -> Result<(), ScheduleError> {
    check_before_saving(place.project.as_deref(), None, fields)?;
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
            check_before_saving(place.project.as_deref(), kept, body.get("fields"))?;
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
