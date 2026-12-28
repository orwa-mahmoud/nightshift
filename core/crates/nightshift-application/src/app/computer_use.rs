//! What one shift uses of the computer, live or filed, and what a whole project does, as the pages,
//! the command and an agent of the app get it.

use std::cmp::Reverse;
use std::path::Path;

use crate::checkout::checkouts;
use crate::checkout::project_disk::{self, Known};
use crate::project::site::Site;
use crate::receipt::computer_use::{self as record, Kept};
use crate::record::record_files;
use crate::shift::shift_history;
use crate::system::clock;
use crate::system::memory::Computer;
use nightshift_domain::computer_use::{self as figures, Figures, Sample, Together};
use nightshift_domain::layout::LayoutTable;
use serde_json::{json, Value};

use super::records::{
    current_id, filed_shifts, in_folder, layout, list_text, shift_dir, title_at, unreadable,
    RecordError,
};

/// What a reader of a shift's highest figures has to know, since the figures do not say it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Limits {
    /// Memory that programs share was counted in each of them, so the shift took less.
    pub memory_at_most: bool,
    /// The memory could not be read for a part of the work, so a higher moment may be missing.
    pub memory_in_part: bool,
    /// The shift worked in the project's own folder, so its disk is that of its records alone.
    pub records_only: bool,
}

impl Limits {
    /// Of the shift in the folder `dir`, which recorded `kept`.
    fn of(table: &LayoutTable, dir: &Path, kept: &Kept) -> Result<Self, RecordError> {
        let has_memory = kept.samples.iter().any(|s| s.figures.memory.is_some());
        let has_disk = kept.samples.iter().any(|s| s.figures.disk.is_some());
        Ok(Self {
            memory_at_most: has_memory && !kept.shared_once,
            memory_in_part: figures::memory_read_in_part(&kept.samples),
            records_only: has_disk && kept.had_no_worktree && worked_in_place(table, dir)?,
        })
    }

    fn json(self) -> Value {
        json!({
            "memoryAtMost": self.memory_at_most,
            "memoryInPart": self.memory_in_part,
            "recordsOnly": self.records_only,
        })
    }

    /// Each in a sentence.
    #[must_use]
    pub fn words(self) -> Vec<&'static str> {
        [
            (
                self.memory_at_most,
                "memory that programs share is counted in each of them, so the shift took less",
            ),
            (
                self.memory_in_part,
                "the memory could not be read all the time, so a higher moment may be missing",
            ),
            (
                self.records_only,
                "the shift worked in the project's own folder, so the disk is its records alone",
            ),
        ]
        .into_iter()
        .filter_map(|(holds, words)| holds.then_some(words))
        .collect()
    }
}

/// Whether the shift in the folder `dir` began without a worktree and has none on record since. One
/// that does not say how it began is not taken for that: its worktree may be long gone.
fn worked_in_place(table: &LayoutTable, dir: &Path) -> Result<bool, RecordError> {
    let policy = in_folder(table, dir, "shift-policy")?;
    let runtime = policy.parent().unwrap_or(dir);
    if !checkouts::records_in(runtime).is_empty() {
        return Ok(false);
    }
    let text = record_files::text(&policy).map_err(|e| unreadable(&policy, &e))?;
    let began: Option<Value> = text.and_then(|text| serde_json::from_str(&text).ok());
    Ok(began.is_some_and(|began| began["shift"]["isolation"] == "none"))
}

/// What a shift uses, or used, of the computer.
#[derive(Debug)]
pub struct ComputerUse {
    /// The setting in force; for a shift that is over, whether anything was recorded.
    pub recording: bool,
    /// The newest sample, while the shift is at work.
    pub now: Option<Sample>,
    /// The highest of each figure; `None` when nothing was recorded.
    pub highest: Option<Figures>,
    /// What the highest figures leave unsaid.
    pub limits: Limits,
    /// Oldest first.
    pub samples: Vec<Sample>,
    /// The computer the shift ran on.
    pub computer: Computer,
}

fn figures_json(of: &Figures) -> Value {
    json!({ "memory": of.memory, "processor": of.cores(), "disk": of.disk, "agents": of.agents })
}

/// What running shifts use together, as the contract shapes it.
#[must_use]
pub fn together_json(of: &Together) -> Value {
    json!({
        "memory": of.memory,
        "processor": of.cores(),
        "agents": of.agents,
        "memoryAtMost": of.memory_at_most,
    })
}

fn computer_json(of: Computer) -> Value {
    json!({ "memory": of.memory, "cores": of.cores })
}

fn sample_json(sample: &Sample) -> Value {
    let mut out = figures_json(&sample.figures);
    out["at"] = json!(sample.at);
    out["insideSession"] = json!(sample.inside_session);
    out
}

impl ComputerUse {
    /// It as the contract shapes it.
    #[must_use]
    pub fn json(&self) -> Value {
        json!({
            "recording": self.recording,
            "now": self.now.as_ref().map(sample_json),
            "highest": self.highest.as_ref().map(figures_json),
            "limits": self.limits.json(),
            "samples": self.samples.iter().map(sample_json).collect::<Vec<_>>(),
            "computer": computer_json(self.computer),
        })
    }

    /// Whether any sample counted agents inside a session, whose memory cannot be told from its.
    #[must_use]
    pub fn inside_session(&self) -> bool {
        self.samples.iter().any(|sample| sample.inside_session)
    }
}

/// The site of the project, resolving a shift's records in `shift`.
fn opened(project: &Path, shift: Option<String>) -> Result<Site, RecordError> {
    Site::open(project, shift).map_err(|e| RecordError::Unreadable(e.to_string()))
}

/// What the shift `id` uses of the computer; an agent's id names its shift.
///
/// # Errors
/// There is no such shift, or its record cannot be read.
pub fn of(project: &Path, id: &str) -> Result<ComputerUse, RecordError> {
    let table = layout()?;
    let id = current_id(&table, project, id)?;
    let (archive, name, dir) = shift_dir(&table, project, &id)?.ok_or(RecordError::NotFound)?;
    let folder = in_folder(&table, &dir, record::RECORD)?;
    let kept = record::kept(&folder).map_err(|e| unreadable(&folder, &e))?;
    let limits = Limits::of(&table, &dir, &kept)?;
    let Kept {
        samples, computer, ..
    } = kept;
    let live = if archive.is_none() {
        Some(opened(project, Some(name))?).filter(|site| !shift_history::finished(site))
    } else {
        None
    };
    Ok(ComputerUse {
        recording: live.as_ref().map_or(!samples.is_empty(), record::recording),
        now: samples
            .last()
            .copied()
            .filter(|_| live.as_ref().is_some_and(record::at_work)),
        highest: figures::highest(&samples),
        limits,
        samples,
        computer,
    })
}

/// The same for the shift a person names: a live one, a filed one by its id, or the one filed last
/// that had the name.
///
/// # Errors
/// As [`of`].
pub fn named(project: &Path, name: &str) -> Result<ComputerUse, RecordError> {
    match of(project, name) {
        Err(RecordError::NotFound) => {}
        found => return found,
    }
    let table = layout()?;
    let mut called = Vec::new();
    for filed in filed_shifts(&table, project)? {
        if filed.archive == name || filed.live_name(&table)? == name {
            called.push((filed.day(&table)?, filed.id()));
        }
    }
    let (_, id) = called.into_iter().max().ok_or(RecordError::NotFound)?;
    of(project, &id)
}

/// One shift of a project and what it uses, or used, of the computer.
#[derive(Debug)]
pub struct ShiftUse {
    pub id: String,
    pub title: String,
    /// The newest sample, while the shift is at work and the sample still tells what it uses.
    pub now: Option<Sample>,
    /// The highest of each figure; `None` when nothing is recorded of it, or its record cannot be
    /// read.
    pub highest: Option<Figures>,
    /// What the highest figures leave unsaid.
    pub limits: Limits,
    /// When the oldest sample was taken, in milliseconds since 1970.
    pub first_at: Option<i64>,
    /// When the newest sample was taken, in milliseconds since 1970.
    pub last_at: Option<i64>,
}

/// What a project uses of the computer.
#[derive(Debug)]
pub struct ProjectUse {
    /// The project's own setting.
    pub recording: bool,
    /// Its shifts at work added together; `None` when none is, or nothing tells what they use now.
    pub now: Option<Together>,
    /// Its records folder and every worktree of its shifts and agents.
    pub disk: Known,
    /// The newest first, live and filed: those that recorded something, and those at work.
    pub shifts: Vec<ShiftUse>,
    /// How many more shifts it has, with nothing recorded.
    pub unrecorded: usize,
    /// The computer this runs on.
    pub computer: Computer,
}

impl ShiftUse {
    fn json(&self) -> Value {
        json!({
            "shiftId": self.id,
            "title": self.title,
            "now": self.now.as_ref().map(sample_json),
            "highest": self.highest.as_ref().map(figures_json),
            "limits": self.limits.json(),
            "firstAt": self.first_at,
            "lastAt": self.last_at,
        })
    }
}

impl ProjectUse {
    /// When the first sample of any of its shifts was taken, in milliseconds since 1970.
    #[must_use]
    pub fn since(&self) -> Option<i64> {
        self.shifts.iter().filter_map(|shift| shift.first_at).min()
    }

    /// It as the contract shapes it.
    #[must_use]
    pub fn json(&self) -> Value {
        let disk = match self.disk {
            Known::Measured { bytes, at, .. } => json!({ "bytes": bytes, "at": at }),
            Known::Unmeasured | Known::Failed(_) => Value::Null,
        };
        json!({
            "recording": self.recording,
            "now": self.now.as_ref().map(together_json),
            "disk": disk,
            "shifts": self.shifts.iter().map(ShiftUse::json).collect::<Vec<_>>(),
            "unrecorded": self.unrecorded,
            "since": self.since(),
            "computer": computer_json(self.computer),
        })
    }
}

/// The shift `id` in the folder `dir`, called `name` while live, `working` or not; `None` for one
/// that recorded nothing and is not at work. The others of its project still answer when its record
/// cannot be read.
fn of_folder(
    table: &LayoutTable,
    (id, name): (String, String),
    dir: &Path,
    working: bool,
) -> Result<Option<ShiftUse>, RecordError> {
    let folder = in_folder(table, dir, record::RECORD)?;
    let kept = match record::kept(&folder) {
        Ok(kept) if kept.samples.is_empty() && !working => return Ok(None),
        Ok(kept) => kept,
        Err(e) => {
            eprintln!("ns: {} could not be read: {e}", folder.display());
            Kept::default()
        }
    };
    let limits = Limits::of(table, dir, &kept)?;
    let samples = kept.samples;
    let newest = samples.last().copied();
    Ok(Some(ShiftUse {
        title: title_at(table, dir)?.unwrap_or(name),
        id,
        now: newest.filter(|sample| working && sample.is_fresh(clock::epoch_millis())),
        highest: figures::highest(&samples),
        limits,
        first_at: samples.first().map(|sample| sample.at),
        last_at: newest.map(|sample| sample.at),
    }))
}

/// What the project's shifts at work use together, by the newest sample of each.
///
/// # Errors
/// The layout cannot be read.
pub fn together(project: &Path) -> Result<Option<Together>, RecordError> {
    Ok(record::together(&opened(project, None)?))
}

/// What the whole project uses of the computer, and each of its shifts. The disk is the one last
/// measured: a new measurement runs beside this.
///
/// # Errors
/// The project's shifts cannot be listed.
pub fn of_project(project: &Path) -> Result<ProjectUse, RecordError> {
    let table = layout()?;
    let site = opened(project, None)?;
    let mut shifts = Vec::new();
    let mut unrecorded = 0;
    let mut take = |used: Option<ShiftUse>, dir: &Path| -> Result<(), RecordError> {
        // A folder with no list is what is left of a shift, as no page lists it.
        if used.is_none() && list_text(&in_folder(&table, dir, "punch-list")?)?.is_some() {
            unrecorded += 1;
        }
        shifts.extend(used);
        Ok(())
    };
    for name in site.planned_shifts() {
        let Some((_, _, dir)) = shift_dir(&table, project, &name)? else {
            continue;
        };
        let working = record::at_work(&site.for_shift(&name));
        take(
            of_folder(&table, (name.clone(), name), &dir, working)?,
            &dir,
        )?;
    }
    for filed in filed_shifts(&table, project)? {
        let called = (filed.id(), filed.live_name(&table)?);
        take(of_folder(&table, called, &filed.dir, false)?, &filed.dir)?;
    }
    // One with no sample yet has just begun.
    shifts.sort_by_key(|shift| Reverse(shift.last_at.unwrap_or(i64::MAX)));
    Ok(ProjectUse {
        recording: record::project_records(&site).unwrap_or_else(|why| {
            eprintln!("ns: the project's setting to record this could not be read: {why}");
            true
        }),
        now: record::together(&site),
        disk: project_disk::ask(&site),
        shifts,
        unrecorded,
        computer: crate::system::memory::computer(),
    })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn sample(at: i64, memory: u64) -> Sample {
        Sample {
            at,
            figures: Figures {
                memory: Some(memory),
                processor: Some(150),
                disk: None,
                agents: Some(2),
            },
            inside_session: false,
        }
    }

    /// Has the shift in `dir` begin with this isolation, and its record say `told` of itself.
    fn began(dir: &Path, isolation: &str, told: &str) {
        let table = layout().expect("the layout");
        let at = |key| in_folder(&table, dir, key).expect("the layout has it");
        let policy = json!({ "shift": { "isolation": isolation } }).to_string();
        for (file, text) in [
            (at("shift-policy"), policy.as_str()),
            (at(record::RECORD).join("computer"), told),
        ] {
            fs::create_dir_all(file.parent().expect("a folder")).expect("it is made");
            fs::write(file, text).expect("it is written");
        }
    }

    /// Puts a shift that recorded `samples` in its folder `dir`.
    fn put(dir: &Path, samples: &[Sample]) {
        let table = layout().expect("the layout");
        let at = |key| in_folder(&table, dir, key).expect("the layout has it");
        let list = (
            at("punch-list"),
            "# Punch List — Night\n\n## Items\n".to_owned(),
        );
        let recorded = (!samples.is_empty()).then(|| {
            (
                at(record::RECORD).join(record::SAMPLES),
                figures::record(samples),
            )
        });
        for (file, text) in std::iter::once(list).chain(recorded) {
            fs::create_dir_all(file.parent().expect("a folder")).expect("it is made");
            fs::write(file, text).expect("it is written");
        }
    }

    #[test]
    fn a_project_tells_what_its_figures_leave_out_and_how_many_shifts_have_none() {
        let root = std::env::temp_dir().join(format!("ns-limits-{}", std::process::id()));
        let site = Site::open(&root, None).expect("the site opens");
        fs::create_dir_all(site.state().root()).expect("the folder is made");
        let version = site.path("state-version").expect("the layout has it");
        fs::write(version, "4\n").expect("it is written");
        let archive = crate::filing::archive::root(&site).expect("an archive");
        let with_disk = |at, memory| {
            let mut one = sample(at, 5);
            one.figures.memory = memory;
            one.figures.disk = Some(7);
            one
        };
        let whole = [with_disk(61_000, Some(5))];
        let in_part = [with_disk(31_000, Some(5)), with_disk(91_000, None)];
        for (name, samples, isolation, told) in [
            ("exact", &whole[..], "worktree", "sharedOnce=yes\n"),
            ("old", &whole[..], "worktree", ""),
            ("part", &in_part[..], "worktree", "sharedOnce=yes\n"),
            (
                "place",
                &whole[..],
                "none",
                "sharedOnce=yes\nworktrees=no\n",
            ),
            ("untold", &whole[..], "none", "sharedOnce=yes\n"),
            (
                "helped",
                &whole[..],
                "none",
                "sharedOnce=yes\nworktrees=yes\n",
            ),
        ] {
            put(&archive.join(name), samples);
            began(&archive.join(name), isolation, told);
        }
        put(&archive.join("before"), &[]);
        put(&archive.join("long-before"), &[]);
        fs::create_dir_all(archive.join("leftover").join("inbox")).expect("it is made");

        let used = of_project(&root).expect("the project reads");
        assert_eq!((used.unrecorded, used.since()), (2, Some(31_000)));
        let limits = |name: &str| {
            let of = used.shifts.iter().find(|shift| shift.id.contains(name));
            of.expect("it is listed").limits
        };
        let none = Limits::default();
        assert_eq!(limits("exact"), none);
        assert_eq!(limits("helped"), none);
        assert_eq!(limits("untold"), none);
        assert!(limits("old").memory_at_most && !limits("old").records_only);
        assert!(limits("part").memory_in_part && !limits("part").memory_at_most);
        assert!(limits("place").records_only);
        let one = named(&root, "place").expect("the shift reads").json();
        assert_eq!(one["limits"]["recordsOnly"], true);
        fs::remove_dir_all(&root).expect("the folder is removed");
    }

    #[test]
    fn a_filed_shift_tells_what_it_used_and_one_from_before_that_nothing_was_recorded() {
        let root = std::env::temp_dir().join(format!("ns-used-{}", std::process::id()));
        let site = Site::open(&root, None).expect("the site opens");
        fs::create_dir_all(site.state().root()).expect("the folder is made");
        let version = site.path("state-version").expect("the layout has it");
        fs::write(version, "4\n").expect("it is written");
        let archive = crate::filing::archive::root(&site).expect("an archive");
        put(
            &archive.join("night"),
            &[sample(1_000, 5), sample(31_000, 9), sample(61_000, 2)],
        );
        put(&archive.join("older"), &[]);

        let used = named(&root, "night").expect("the shift reads").json();
        assert_eq!(used["recording"], true);
        assert_eq!(used["now"], Value::Null);
        assert_eq!(
            used["highest"],
            json!({ "memory": 9, "processor": 1.5, "disk": null, "agents": 2 })
        );
        assert_eq!(used["samples"].as_array().map(Vec::len), Some(3));

        let before = named(&root, "older").expect("the shift reads").json();
        assert_eq!(before["recording"], false);
        assert_eq!(before["highest"], Value::Null);
        assert_eq!(before["samples"], json!([]));
        assert!(matches!(named(&root, "never"), Err(RecordError::NotFound)));
        fs::remove_dir_all(&root).expect("the folder is removed");
    }
}
