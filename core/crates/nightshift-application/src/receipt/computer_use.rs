//! What a shift uses of the computer, read while it works and kept in its own folder. A watchman
//! takes a sample every half minute; without one the shift's own tool calls ask for it, each in a
//! process beside the work, so no call waits. The shift's processes are its sessions, its agents
//! with a process of their own and its watchmen, with everything below them; a process is one of
//! them only by its id and its start together. `shift.recordComputerUse` turns it off.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{io, thread};

use nightshift_domain::computer_use::{
    self as figures, Figures, Process, Reading, Sample, Together,
};
use nightshift_domain::helpers::Noticed;
use nightshift_domain::layout::shift_dir;

use crate::checkout::checkouts;
use crate::checkout::session_worktrees;
use crate::checkout::worktree_aside;
use crate::crew::agents;
use crate::crew::helpers;
use crate::host::hosts;
use crate::host::ownership::session_present;
use crate::project::site::Site;
use crate::record::record_files;
use crate::record::records;
use crate::rules::prefs;
use crate::rules::rule_change::of_shift;
use crate::rules::settings_view;
use crate::shift::control;
use crate::shift::fence;
use crate::shift::lease;
use crate::shift::shift_records::session_line;
use crate::shift::watch;
use crate::system::clock;
use crate::system::disk_use;
use crate::system::lock::PidLock;
use crate::system::memory::Computer;
use crate::system::process::{self, Alive, Row};
use crate::system::write;

/// The setting, in the rules' `shift` block.
pub const SETTING: &str = "recordComputerUse";
/// The layout key of the folder the record is in.
pub const RECORD: &str = "computer-use";
/// The command that takes one sample, with [`LAST`] ends the record, or with [`PROJECT_DISK`]
/// measures the disk of the whole project.
pub const VERB: &str = "computer-use-sample";
pub const LAST: &str = "--last";
pub const PROJECT_DISK: &str = "--project-disk";

/// The files of the record: its samples, the reading the next one goes on from, the computer it
/// was made on, and the lock of whoever writes it.
pub const SAMPLES: &str = "samples.tsv";
pub(crate) const READING: &str = "reading";
pub(crate) const COMPUTER: &str = "computer";
const LOCK: &str = ".lock";
/// The fields of the computer's file.
const MEMORY: &str = "memory";
const CORES: &str = "cores";
/// Set when memory that programs share is counted once; a record without it counted it in each.
const SHARED_ONCE: &str = "sharedOnce";
/// Whether a worktree was measured with the shift's folder: [`YES`] once one was, [`NO`] while the
/// shift is known to have none, and [`UNKNOWN`] while the project has one of no known shift.
const WORKTREES: &str = "worktrees";
const YES: &str = "yes";
const NO: &str = "no";
const UNKNOWN: &str = "unknown";

/// How often a watchman takes a sample.
const EVERY: Duration = Duration::from_secs(30);
/// How old the last one is when a tool call asks for the next: a watchman is never that late.
const OVERDUE: Duration = Duration::from_secs(45);
/// How soon after one sample another is one too many, in milliseconds.
const TOO_SOON: i64 = 25_000;
/// How far apart the two readings are that the first sample is made of, and the first one after a
/// time when nothing was watching.
const FIRST_SPAN: Duration = Duration::from_secs(5);
/// How many times as long as it took to measure the disk passes before it is measured again.
const DISK_SHARE: u32 = 100;
/// How long after a custom agent's record says it started its process may have, in seconds.
const STARTED_WITHIN: i64 = 60;
/// How often the record's lock is tried, a fifth of a second apart: once while the shift works,
/// since the next sample comes soon, and for a minute when it ends.
pub(crate) const ONCE: u32 = 1;
const PATIENT: u32 = 300;

/// Whether the shift's samples are recorded: its own frozen choice, else the rules', else yes.
#[must_use]
pub fn recording(site: &Site) -> bool {
    prefs::pref_read_only(site, "shift", SETTING) != "false"
}

/// Whether the project has its shifts recorded, whatever one of them was given of its own.
///
/// # Errors
/// The project's rules cannot be read.
pub fn project_records(site: &Site) -> Result<bool, String> {
    let rules = settings_view::project_rules(site)?;
    let own = rules.get("shift").and_then(|shift| shift.get(SETTING));
    Ok(own.and_then(serde_json::Value::as_bool) != Some(false))
}

/// Whether the site's shift is at work: started, not ended and not paused.
#[must_use]
pub fn at_work(site: &Site) -> bool {
    site.is_live() && !fence::site_paused(site)
}

/// What a shift's record holds.
#[derive(Debug, Default)]
pub struct Kept {
    /// Oldest first.
    pub samples: Vec<Sample>,
    /// The computer the shift ran on.
    pub computer: Computer,
    /// Memory that programs share was counted once, not in each of them.
    pub shared_once: bool,
    /// The shift is known to have worked in no worktree, so the disk is that of its records alone. An
    /// older record does not say.
    pub had_no_worktree: bool,
}

/// The record in `folder`; an empty one when nothing was recorded.
///
/// # Errors
/// A file of the record is there but cannot be read.
pub fn kept(folder: &Path) -> io::Result<Kept> {
    let of_computer = folder.join(COMPUTER);
    let part = |name| records::field(&of_computer, name).and_then(|value| value.parse().ok());
    Ok(Kept {
        samples: record_files::text(&folder.join(SAMPLES))?
            .map_or_default(|text| figures::samples(&text)),
        computer: Computer {
            memory: part(MEMORY),
            cores: part(CORES),
        },
        shared_once: is_set(&of_computer, SHARED_ONCE),
        had_no_worktree: records::field(&of_computer, WORKTREES).is_some_and(|value| value == NO),
    })
}

/// Whether the record says `name` of itself, in its file `of_computer`.
fn is_set(of_computer: &Path, name: &str) -> bool {
    records::field(of_computer, name).is_some_and(|value| value == YES)
}

/// What the site's shift uses now, by its newest sample alone; `None` when it records none, or took
/// the last one too long ago to tell.
fn used_now(site: &Site) -> io::Result<Option<Figures>> {
    let Some(record) = Record::of(site).filter(|_| recording(site)) else {
        return Ok(None);
    };
    let text = record_files::text(&record.folder.join(SAMPLES))?.unwrap_or_default();
    let now = clock::epoch_millis();
    Ok(figures::newest(&text)
        .filter(|sample| sample.is_fresh(now))
        .map(|sample| sample.figures))
}

/// What the project's shifts that are at work use together; `None` when none is, or nothing tells
/// what they use now.
#[must_use]
pub fn together(site: &Site) -> Option<Together> {
    let at_work: Vec<Site> = site
        .planned_shifts()
        .iter()
        .map(|name| site.for_shift(name))
        .filter(at_work)
        .collect();
    let each: Vec<Option<Figures>> = at_work
        .iter()
        .map(|shift| {
            used_now(shift).unwrap_or_else(|e| {
                let name = shift.selected_shift().unwrap_or_default();
                eprintln!("ns: what {name} uses of the computer could not be read: {e}");
                None
            })
        })
        .collect();
    let shared_in_each = at_work.iter().filter_map(Record::of).any(|record| {
        record.folder.holds_folder() && !is_set(&record.folder.join(COMPUTER), SHARED_ONCE)
    });
    figures::together(&each, shared_in_each)
}

/// A sample in words, with its time.
#[must_use]
pub fn words(sample: &Sample) -> String {
    format!("{} at {}", sample.figures, moment(sample))
}

/// When a sample was taken, on this computer's clock.
#[must_use]
pub fn moment(sample: &Sample) -> String {
    time(sample.at)
}

/// The moment `at`, in milliseconds since 1970, on this computer's clock.
#[must_use]
pub fn time(at: i64) -> String {
    let seconds = at / 1000;
    clock::local_time(seconds, clock::Precision::Second).unwrap_or_else(|| seconds.to_string())
}

/// Takes samples of the shift beside the watchman's own work for as long as this process holds
/// `pidfile`. In an agent's sandbox it takes none, since the shift's processes are out of its
/// sight there: the tool calls ask for them then.
pub fn keep_sampling(site: &Site, pidfile: &Path) {
    if hosts::sandbox().is_some() {
        return;
    }
    let (site, pidfile) = (site.clone(), pidfile.to_path_buf());
    thread::spawn(move || {
        let mut said = String::new();
        while watch::holds(&pidfile) {
            if let Err(why) = helpers::look(&site) {
                eprintln!("watchman: the agents at work beside the shift's own: {why}");
            }
            if let Err(why) = take(&site) {
                if why != said {
                    eprintln!("watchman: what the shift uses of the computer: {why}");
                    said = why;
                }
            }
            crate::system::clock::sleep(EVERY);
        }
    });
}

/// Has a sample taken beside the work when the last one is overdue, as it is on a shift with no
/// watchman. It runs on its own, so no hook waits for it.
pub fn start(site: &Site) {
    let site = of_shift(site);
    let Some(record) = Record::of(&site) else {
        return;
    };
    if !record.overdue() || !at_work(&site) || !recording(&site) {
        return;
    }
    // Noted first, so the next call does not start another.
    let noted = record.made().and_then(|made| {
        if made {
            record.note_asked()?;
        }
        Ok(made)
    });
    match noted {
        Ok(true) => launch(&site, &[]),
        Ok(false) => {}
        Err(e) => eprintln!("ns: {} was not written: {e}", record.folder.display()),
    }
}

/// Has the record of a shift that just ended closed beside whatever comes after.
pub fn start_last(site: &Site) {
    let recorded = Record::of(site).is_some_and(|record| record.folder.join(SAMPLES).holds_file());
    if site.parent_shift().is_none() && recorded {
        launch(site, &[LAST]);
    }
}

/// Runs the sampling command detached for the site's shift.
pub(crate) fn launch(site: &Site, options: &[&str]) {
    let Ok(exe) = crate::system::env::current_exe() else {
        return;
    };
    let mut argv = vec![
        exe.display().to_string(),
        VERB.to_owned(),
        "--project".to_owned(),
        site.workspace().display().to_string(),
        "--shift".to_owned(),
        site.selected_shift().unwrap_or_default(),
    ];
    argv.extend(options.iter().map(|option| (*option).to_owned()));
    // Outside the project, whose folder it would hold open on Windows.
    match process::detach(&crate::system::env::temp_dir(), None, &argv, &[]) {
        // The app's server lives on, and the system keeps what is left of the command for it until
        // it is waited for.
        Ok(mut command) => {
            thread::spawn(move || command.wait());
        }
        Err(e) => eprintln!("ns: {VERB} did not start: {e}"),
    }
}

/// Takes one sample of the shift, when it is at work, records them and has no newer one. A figure
/// that cannot be read is left out of it.
///
/// # Errors
/// The record could not be read or written, or the disk not be measured; the sample is recorded
/// without the disk then.
pub fn take(site: &Site) -> Result<(), String> {
    let site = of_shift(site);
    let wanted = || at_work(&site) && recording(&site);
    let Some(record) = Record::of(&site).filter(|_| wanted()) else {
        return Ok(());
    };
    if !record.made().map_err(|e| record.failed(&e))? {
        return Ok(());
    }
    // Held for as long as a large disk takes to measure.
    let Some(_held) = PidLock::acquire_for_long(&record.folder.join(LOCK), ONCE) else {
        return Ok(());
    };
    let last = record.reading().map_err(|e| record.failed(&e))?;
    let now = clock::epoch_millis();
    if (0..TOO_SOON).contains(&(now - last.at)) {
        return Ok(());
    }
    let before = if last.tells(now) {
        last
    } else {
        let first = Seen::now(&site).leaves(&last);
        crate::system::clock::sleep(FIRST_SPAN);
        first
    };
    let seen = Seen::now(&site);
    let mut sample = seen.sample(&site, &before);
    let mut next = seen.leaves(&before);
    let measured = measure_when_due(&site, &record, &mut next);
    sample.figures.disk = next.disk;
    // It may have been stopped, ended or filed while its disk was measured.
    if !wanted() {
        return Ok(());
    }
    record
        .add(&sample)
        .and_then(|()| write::replace(&record.folder.join(READING), &next.text()))
        .map_err(|e| record.failed(&e))?;
    measured
}

/// Closes the record of a shift that ended: its last sample tells the disk as the shift leaves it,
/// and what only the next sample needs goes.
///
/// # Errors
/// The disk could not be measured, or the record not be written.
pub fn close(site: &Site) -> Result<(), String> {
    let Some(record) = Record::of(site) else {
        return Ok(());
    };
    let folders = folders(site);
    let measured = if recording(site) {
        disk_use::of(&folders.all()).map(Some)
    } else {
        Ok(None)
    };
    // It may have been filed while its disk was measured.
    if !record.folder.holds_folder() {
        return Ok(());
    }
    let Some(_held) = PidLock::acquire_for_long(&record.folder.join(LOCK), PATIENT) else {
        return Err(format!(
            "another process holds {} too long",
            record.folder.display()
        ));
    };
    let disk = measured.map_err(|e| e.to_string());
    let told = match disk {
        Ok(Some(bytes)) => record
            .tell_disk(bytes)
            .and_then(|()| record.tell_worktrees(has_worktree(site, &folders))),
        _ => Ok(()),
    };
    let done = told.and_then(|()| write::drop_path(&record.folder.join(READING)));
    // The shift can be filed at any step, and its folder is not made again for the rest.
    if done.is_err() && !record.folder.holds_folder() {
        return Ok(());
    }
    done.map_err(|e| record.failed(&e))?;
    disk.map(drop)
}

/// Whether `file` was last written `age` ago or longer, or is not there.
pub(crate) fn is_older(file: &Path, age: Duration) -> bool {
    fs::metadata(file)
        .and_then(|found| found.modified())
        .map_or(true, |at| {
            crate::system::clock::age(at).is_ok_and(|passed| passed >= age)
        })
}

/// The folder of one shift's record.
struct Record {
    folder: PathBuf,
}

impl Record {
    /// The record of the site's shift; `None` in a layout that keeps none.
    fn of(site: &Site) -> Option<Self> {
        site.path(RECORD).map(|folder| Self { folder })
    }

    /// Makes the folder; `false` when the shift's own is not there, as once it was filed.
    fn made(&self) -> io::Result<bool> {
        match fs::create_dir(&self.folder) {
            Ok(()) => {
                let has = crate::system::memory::computer();
                for (name, value) in [(MEMORY, has.memory), (CORES, has.cores)] {
                    if let Some(value) = value {
                        records::set_where_kept(
                            &self.folder.join(COMPUTER),
                            name,
                            &value.to_string(),
                        )?;
                    }
                }
                if crate::system::memory::own(crate::system::env::process_id()).is_some() {
                    records::set_where_kept(&self.folder.join(COMPUTER), SHARED_ONCE, YES)?;
                }
                Ok(true)
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(true),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// Says whether the shift has a worktree. Once it had one, that stays.
    fn tell_worktrees(&self, said: &str) -> io::Result<()> {
        let file = self.folder.join(COMPUTER);
        let before = records::field(&file, WORKTREES);
        if before.is_some_and(|before| before == YES || before == said) {
            return Ok(());
        }
        records::set_where_kept(&file, WORKTREES, said)
    }

    /// Whether no sample was taken or asked for lately.
    fn overdue(&self) -> bool {
        is_older(&self.folder.join(READING), OVERDUE)
    }

    /// Dates the reading now, whatever it holds.
    fn note_asked(&self) -> io::Result<()> {
        fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.folder.join(READING))?
            .set_modified(crate::system::clock::now())
    }

    fn reading(&self) -> io::Result<Reading> {
        let text = record_files::text(&self.folder.join(READING))?;
        Ok(text.map_or_default(|text| Reading::parse(&text)))
    }

    /// Adds `sample`, and makes the record smaller once it is full.
    fn add(&self, sample: &Sample) -> io::Result<()> {
        let file = self.folder.join(SAMPLES);
        let text = record_files::text(&file)?.unwrap_or_default();
        let mut all = figures::samples(&text);
        all.push(*sample);
        let fewer = figures::thinned(&all);
        // A line that a crash cut short would take in the one added to it.
        let is_whole = text.is_empty() || text.ends_with('\n');
        if fewer.is_none() && is_whole {
            return write::append(&file, &sample.line());
        }
        write::replace(&file, &figures::record(fewer.as_deref().unwrap_or(&all)))
    }

    /// Puts `bytes` of disk in the newest sample, unless it holds more.
    fn tell_disk(&self, bytes: u64) -> io::Result<()> {
        let mut samples = kept(&self.folder)?.samples;
        let Some(newest) = samples.last_mut() else {
            return Ok(());
        };
        newest.figures.disk = newest.figures.disk.max(Some(bytes));
        write::replace(&self.folder.join(SAMPLES), &figures::record(&samples))
    }

    fn failed(&self, e: &io::Error) -> String {
        format!("{} could not be kept: {e}", self.folder.display())
    }
}

/// Measures the disk into `next` when that is due. The next time comes later the longer it took,
/// so a large worktree is not read over and over.
fn measure_when_due(site: &Site, record: &Record, next: &mut Reading) -> Result<(), String> {
    if next.at < next.disk_due {
        return Ok(());
    }
    let began = crate::system::clock::instant();
    let folders = folders(site);
    let measured = disk_use::of(&folders.all());
    let wait = disk_use::EVERY.max(crate::system::clock::since(began) * DISK_SHARE);
    next.disk_due = next.at + i64::try_from(wait.as_millis()).unwrap_or(i64::MAX - next.at);
    next.disk = measured.as_ref().ok().copied();
    record
        .tell_worktrees(has_worktree(site, &folders))
        .map_err(|e| record.failed(&e))?;
    measured
        .map(drop)
        .map_err(|e| format!("its disk could not be measured: {e}"))
}

/// Whether the shift, whose folders are `folders`, has a worktree, as its record says it.
fn has_worktree(site: &Site, folders: &Folders) -> &'static str {
    if !folders.worktrees.is_empty() {
        return YES;
    }
    match session_worktrees::is_any_unclaimed(site) {
        Ok(false) => NO,
        Ok(true) => UNKNOWN,
        Err(why) => {
            eprintln!("ns: whether the shift has a worktree is not known: {why}");
            UNKNOWN
        }
    }
}

/// What a shift's disk is made of.
struct Folders {
    own: Option<PathBuf>,
    worktrees: Vec<PathBuf>,
}

impl Folders {
    fn all(&self) -> Vec<PathBuf> {
        self.own.iter().chain(&self.worktrees).cloned().collect()
    }
}

/// The shift's own folder and every worktree of it and its agents.
fn folders(site: &Site) -> Folders {
    let own = site
        .selected_shift()
        .and_then(|shift| shift_dir(site.state(), &shift))
        .map(|rel| site.state().root().join(rel));
    let agents = agents_of(site)
        .into_iter()
        .map(|agent| site.for_shift(&agent));
    let worktrees = std::iter::once(site.clone())
        .chain(agents)
        .flat_map(|run| checkouts::records(&run))
        .map(|(_, record)| record)
        .chain(session_worktrees::claimed(site))
        .filter_map(|record| worktree_aside::named_by(&record))
        .collect();
    Folders { own, worktrees }
}

fn agents_of(site: &Site) -> Vec<String> {
    site.selected_shift()
        .map_or_default(|shift| agents::of(site, &shift))
}

/// The shift's processes at one moment.
struct Seen {
    /// When, in milliseconds since 1970.
    at: i64,
    /// `None` when the system does not tell which they are.
    processes: Option<Vec<Process>>,
}

impl Seen {
    fn now(site: &Site) -> Self {
        Self {
            at: clock::epoch_millis(),
            processes: processes(site),
        }
    }

    /// What this moment leaves for the next, after `before`.
    fn leaves(&self, before: &Reading) -> Reading {
        Reading {
            at: self.at,
            spent: self
                .processes
                .iter()
                .flatten()
                .filter_map(|process| Some((process.pid, process.spent?)))
                .collect(),
            ..before.clone()
        }
    }

    /// The sample of this moment, with the disk as `before` has it.
    fn sample(&self, site: &Site, before: &Reading) -> Sample {
        let agents = agents_now(site);
        let processes = self.processes.as_deref();
        Sample {
            at: self.at,
            figures: Figures {
                memory: processes.and_then(figures::memory),
                processor: processes.and_then(|all| before.processor(self.at, all)),
                disk: before.disk,
                agents: u32::try_from(agents.total()).ok(),
            },
            inside_session: agents.inside > 0,
        }
    }
}

/// The shift's processes and everything below them. `None` when the system does not list its
/// processes, or a session of the shift is not known by its process: the others would read as all
/// there is.
fn processes(site: &Site) -> Option<Vec<Process>> {
    if is_nameless(site) {
        return None;
    }
    let site = &site.listing_processes_once();
    let table = process::table()?;
    let mut roots = known(site, &table)?;
    for agent in agents_of(site) {
        let run = site.for_shift(&agent);
        let ended = run.path("ended").is_some_and(|ended| ended.holds_file());
        // A subagent works inside its session's process.
        if ended || agents::subagent(site, &agent).is_some() {
            continue;
        }
        roots.extend(known(&run, &table)?);
        roots.extend(custom_worker(site, &agent, &table));
    }
    let own = process::tree(&table, &roots);
    Some(own.into_iter().map(counted).collect())
}

/// What one process uses.
pub(crate) fn counted(row: &Row) -> Process {
    Process {
        pid: row.pid,
        // One that another user runs tells only what the process list has.
        memory: crate::system::memory::own(row.pid).or(row.memory),
        spent: row.cpu,
        age: row.age,
    }
}

/// Whether the shift is worked in a conversation whose process its records do not name, as on a
/// host whose conversations share one.
fn is_nameless(site: &Site) -> bool {
    let is_conversation = lease::load(site).map_or_else(
        || session_present(site),
        |lease| lease.pid.is_empty() && lease.nonce.is_empty(),
    );
    is_conversation && session_line(site, 3).trim().is_empty()
}

/// The processes the records of the shift or the agent `name` of `site` name that still run; none
/// when it cannot be told.
pub(crate) fn at_work_processes(site: &Site, name: &str, table: &[Row]) -> Vec<u32> {
    let mut found = known(&site.for_shift(name), table).unwrap_or_default();
    found.extend(custom_worker(site, name, table));
    found
}

/// The processes the records of `run` name that still run: the one its lease holds, its
/// conversation's and its watchman's. `None` when it cannot be told whether one is still the
/// process on record.
fn known(run: &Site, table: &[Row]) -> Option<Vec<u32>> {
    let leased = lease::load(run).map(|lease| (lease.pid, lease.start));
    let conversation = Some((session_line(run, 3), session_line(run, 4)));
    let watchman = run
        .path("watchman")
        .and_then(|file| control::pidfile(&file))
        .map(|[pid, start, ..]| (pid, start));
    let mut found = Vec::new();
    for (pid, start) in [leased, conversation, watchman].into_iter().flatten() {
        let Some(id) = listed(&pid, table).map(|row| row.pid) else {
            continue;
        };
        if start.is_empty() {
            return None;
        }
        match run.processes().recorded(pid.trim(), &start) {
            Alive::Yes => found.push(id),
            Alive::Unknown => return None,
            Alive::No | Alive::Invalid => {}
        }
    }
    Some(found)
}

/// The process of `agent`'s custom program: its record holds when it started in place of the
/// system's own word for it.
fn custom_worker(site: &Site, agent: &str, table: &[Row]) -> Option<u32> {
    let field = |name| agents::worker_result(site, agent, name);
    let row = listed(&field("pid")?, table)?;
    let recorded = clock::recorded_at(&field("started")?)?;
    let began = clock::epoch_now() - row.age?;
    // Both are whole seconds, and may round apart.
    (recorded - 1..=recorded + STARTED_WITHIN)
        .contains(&began)
        .then_some(row.pid)
}

fn listed<'a>(pid: &str, table: &'a [Row]) -> Option<&'a Row> {
    let pid: u32 = pid.trim().parse().ok()?;
    table.iter().find(|row| row.pid == pid)
}

/// The agents of a shift that work now. Its figures, its page and `ns status` all count them here.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AgentsNow {
    coordinator: bool,
    /// Those with a worker of their own.
    own: usize,
    /// Those the shift was told of that work inside a session.
    told: usize,
    /// Everyone who works inside a session of the shift, told of or not.
    inside: usize,
    /// The subagents among them that were noticed, and so have a name.
    named: usize,
    /// The agents of other programs that were noticed.
    helpers: usize,
}

impl AgentsNow {
    /// All of them, the Coordinator among them.
    #[must_use]
    pub fn total(self) -> usize {
        usize::from(self.coordinator) + self.own + self.inside + self.helpers
    }

    /// The subagents at work that no record of the shift names.
    #[must_use]
    pub fn untold(self) -> usize {
        (self.inside - self.told).saturating_sub(self.named)
    }

    /// Whether anybody works on it that is neither the Coordinator nor one of its own agents.
    #[must_use]
    pub fn any_helper(self) -> bool {
        self.inside > self.told || self.helpers > 0
    }
}

/// Who works on the shift now. A host that keeps no record of a session's own subagents has only
/// those the shift was told of.
#[must_use]
pub fn agents_now(site: &Site) -> AgentsNow {
    let site = &site.listing_processes_once();
    AgentsNow {
        coordinator: fence::holder(site).is_some(),
        ..beside_coordinator(site)
    }
}

/// The agents of the shift at work beside its Coordinator, which is not asked for.
#[must_use]
pub fn beside_coordinator(site: &Site) -> AgentsNow {
    let site = &site.listing_processes_once();
    let (told, own): (Vec<String>, Vec<String>) = agents_of(site)
        .into_iter()
        .filter(|agent| agents::at_work(site, agent))
        .partition(|agent| agents::subagent(site, agent).is_some());
    let inside = told.len().max(fence::subagents_inside(site))
        + own
            .iter()
            .map(|agent| fence::subagents_inside(&site.for_shift(agent)))
            .sum::<usize>();
    let noticed = helpers::at_work(site).unwrap_or_else(|why| {
        eprintln!("ns: the shift's helpers were not counted: {why}");
        Vec::new()
    });
    let named = noticed
        .iter()
        .filter(|helper| helper.noticed == Noticed::Subagent)
        .count();
    AgentsNow {
        coordinator: false,
        named,
        helpers: noticed.len() - named,
        own: own.len(),
        told: told.len(),
        inside,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A project whose shift `night` is at work, with these rules.
    fn shift(name: &str, rules: &str) -> (PathBuf, Site) {
        let root = std::env::temp_dir().join(format!("ns-use-{name}-{}", std::process::id()));
        write::drop_path(&root).expect("the folder is clear");
        let site = Site::open(&root, Some("night".to_owned())).expect("the site opens");
        // The first one says where the others are.
        for (key, text) in [("state-version", "5\n"), ("rules", rules), ("armed", "")] {
            let file = site.path(key).expect("the layout has it");
            fs::create_dir_all(file.parent().expect("a folder")).expect("it is made");
            fs::write(file, text).expect("it is written");
        }
        (root, site)
    }

    /// Records the shift's conversation in the process `pid`, which began at `start`.
    fn in_conversation(site: &Site, pid: u32, start: &str) {
        let record = site.path("session").expect("a session record");
        fs::write(record, format!("s1\n\n{pid}\n{start}\nclaude\n")).expect("it is written");
    }

    /// Has the next sample go on from one half a minute ago, with the disk not due.
    fn sampled_before(record: &Record, disk: Option<u64>) {
        let at = clock::epoch_millis() - 30_000;
        let reading = Reading {
            at,
            disk,
            disk_due: at + 3_600_000,
            ..Reading::default()
        };
        assert!(record.made().expect("the folder is made"));
        fs::write(record.folder.join(READING), reading.text()).expect("it is written");
    }

    fn recorded(record: &Record) -> Vec<Sample> {
        kept(&record.folder).expect("the record reads").samples
    }

    #[cfg(unix)]
    #[test]
    fn a_shifts_session_and_what_it_started_count_and_another_program_does_not() {
        use std::process::Command;

        let (root, site) = shift("processes", "{}");
        let session = Command::new("sh")
            .args(["-c", "sleep 60 & wait"])
            .spawn()
            .expect("a session starts");
        let other = Command::new("sleep")
            .arg("60")
            .spawn()
            .expect("another program starts");
        in_conversation(
            &site,
            session.id(),
            &process::start_time(&session.id().to_string()),
        );
        let mut found = Vec::new();
        for _ in 0..100 {
            found = processes(&site).expect("the processes read");
            if found.len() > 1 {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        let pids: Vec<u32> = found.iter().map(|process| process.pid).collect();
        for mut child in [session, other] {
            child.kill().expect("it is ended");
            child.wait().expect("it is gone");
        }
        for pid in pids.iter().skip(1) {
            let _ = process::signal(*pid, process::Signal::Kill);
        }
        assert_eq!(pids.len(), 2, "{pids:?}");
        assert!(figures::memory(&found).is_some_and(|bytes| bytes > 0));
        write::drop_path(&root).expect("the folder is removed");
    }

    #[test]
    fn a_process_that_took_a_recorded_id_later_is_not_the_shifts() {
        let (root, site) = shift("reused", "{}");
        in_conversation(&site, std::process::id(), "Thu Jan  1 00:00:00 1970");
        assert_eq!(processes(&site), Some(Vec::new()));
        write::drop_path(&root).expect("the folder is removed");
    }

    #[test]
    fn a_conversation_with_no_process_on_record_has_no_figure_and_its_shift_a_sample() {
        let (root, site) = shift("nameless", "{}");
        fs::write(site.path("session").expect("a record"), "s1\n\n\n\ncodex\n").expect("written");
        let record = Record::of(&site).expect("a record");
        sampled_before(&record, Some(7));
        take(&site).expect("a sample is taken");
        // A second one asked for at once adds nothing.
        take(&site).expect("it is too soon");
        let samples = recorded(&record);
        let [sample] = samples.as_slice() else {
            panic!("one sample: {samples:?}");
        };
        assert_eq!(sample.figures.memory, None);
        assert_eq!(sample.figures.processor, None);
        assert_eq!(sample.figures.disk, Some(7));
        write::drop_path(&root).expect("the folder is removed");
    }

    #[test]
    fn a_new_record_says_how_its_memory_counts_and_whether_the_shift_had_a_worktree() {
        let (root, site) = shift("told", "{}");
        let record = Record::of(&site).expect("a record");
        assert!(record.made().expect("the folder is made"));
        let told = kept(&record.folder).expect("the record reads");
        assert!(told.shared_once && !told.had_no_worktree);
        let mut next = Reading::default();
        measure_when_due(&site, &record, &mut next).expect("the disk is measured");
        assert!(kept(&record.folder).expect("it reads").had_no_worktree);
        let worktree = root.join("worktree");
        fs::create_dir_all(&worktree).expect("it is made");
        let named = site.path("shift-worktree").expect("the layout has it");
        fs::write(named, format!("path={}\n", worktree.display())).expect("it is written");
        measure_when_due(&site, &record, &mut Reading::default()).expect("it is measured again");
        assert!(!kept(&record.folder).expect("it reads").had_no_worktree);
        write::drop_path(&root).expect("the folder is removed");
    }

    #[test]
    fn a_shift_filed_while_its_record_closes_does_not_get_its_folder_back() {
        let (at, site) = shift("filed-while-closing", "{}");
        let record = Record::of(&site).expect("the layout keeps one");
        assert!(record.made().expect("it is made"));
        let live = record.folder.parent().expect("a folder").to_path_buf();
        fs::rename(&live, at.join("filed")).expect("it is filed");
        assert!(record.tell_worktrees(YES).is_err());
        assert!(!live.is_there());
    }

    #[test]
    fn nothing_is_recorded_while_the_setting_is_off() {
        let (root, site) = shift("off", r#"{"shift": {"recordComputerUse": false}}"#);
        assert!(!recording(&site));
        take(&site).expect("there is nothing to do");
        start(&site);
        let record = Record::of(&site).expect("a record");
        assert!(!record.folder.exists());
        write::drop_path(&root).expect("the folder is removed");
    }

    #[test]
    fn the_end_of_a_shift_never_lowers_the_disk_it_was_seen_with() {
        let (root, site) = shift("end", "{}");
        let record = Record::of(&site).expect("a record");
        sampled_before(&record, None);
        for (seen, larger) in [(1, true), (1_u64 << 50, false)] {
            let sample = Sample {
                at: clock::epoch_millis(),
                figures: Figures {
                    disk: Some(seen),
                    ..Figures::default()
                },
                inside_session: false,
            };
            record.add(&sample).expect("it is added");
            close(&site).expect("the record is closed");
            let told = recorded(&record).last().and_then(|last| last.figures.disk);
            assert_eq!(told.is_some_and(|disk| disk > seen), larger, "{told:?}");
        }
        assert!(!record.folder.join(READING).exists());
        write::drop_path(&root).expect("the folder is removed");
    }
}
