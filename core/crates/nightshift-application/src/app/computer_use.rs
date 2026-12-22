//! What one shift uses of the computer, live or filed, and what a whole project does, as the pages,
//! the command and an agent of the app get it.

use std::cmp::Reverse;
use std::path::Path;

use nightshift_domain::computer_use::{self as figures, Figures, Sample, Together};
use nightshift_domain::layout::LayoutTable;
use nightshift_infra::clock;
use nightshift_infra::computer::Computer;
use nightshift_infra::computer_use::{self as record, Kept};
use nightshift_infra::project_disk::{self, Known};
use nightshift_infra::shift_history;
use nightshift_infra::site::Site;
use serde_json::{json, Value};

use super::records::{
    current_id, filed_shifts, in_folder, layout, shift_dir, title_at, unreadable, RecordError,
};

/// What a shift uses, or used, of the computer.
#[derive(Debug)]
pub struct ComputerUse {
    /// The setting in force; for a shift that is over, whether anything was recorded.
    pub recording: bool,
    /// The newest sample, while the shift is at work.
    pub now: Option<Sample>,
    /// The highest of each figure; `None` when nothing was recorded.
    pub highest: Option<Figures>,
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
    json!({ "memory": of.memory, "processor": of.cores(), "agents": of.agents })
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
    let Kept { samples, computer } = record::kept(&folder).map_err(|e| unreadable(&folder, &e))?;
    let live = if archive.is_none() {
        Some(opened(project, Some(name))?)
            .filter(|site| !shift_history::finished(site))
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
            "lastAt": self.last_at,
        })
    }
}

impl ProjectUse {
    /// It as the contract shapes it.
    #[must_use]
    pub fn json(&self) -> Value {
        let disk = match self.disk {
            Known::Measured { bytes, at } => json!({ "bytes": bytes, "at": at }),
            Known::Unmeasured | Known::Failed(_) => Value::Null,
        };
        json!({
            "recording": self.recording,
            "now": self.now.as_ref().map(together_json),
            "disk": disk,
            "shifts": self.shifts.iter().map(ShiftUse::json).collect::<Vec<_>>(),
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
    let samples = match record::kept(&folder) {
        Ok(kept) if kept.samples.is_empty() && !working => return Ok(None),
        Ok(kept) => kept.samples,
        Err(e) => {
            eprintln!("ns: {} could not be read: {e}", folder.display());
            Vec::new()
        }
    };
    let newest = samples.last().copied();
    Ok(Some(ShiftUse {
        title: title_at(table, dir)?.unwrap_or(name),
        id,
        now: newest.filter(|sample| working && sample.is_fresh(clock::epoch_millis())),
        highest: figures::highest(&samples),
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
    for name in site.planned_shifts() {
        let Some((_, _, dir)) = shift_dir(&table, project, &name)? else {
            continue;
        };
        let working = record::at_work(&site.for_shift(&name));
        shifts.extend(of_folder(&table, (name.clone(), name), &dir, working)?);
    }
    for filed in filed_shifts(&table, project)? {
        let called = (filed.id(), filed.live_name(&table)?);
        shifts.extend(of_folder(&table, called, &filed.dir, false)?);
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
        computer: Computer::now(),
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
    fn a_filed_shift_tells_what_it_used_and_one_from_before_that_nothing_was_recorded() {
        let root = std::env::temp_dir().join(format!("ns-used-{}", std::process::id()));
        let site = Site::open(&root, None).expect("the site opens");
        fs::create_dir_all(site.state().root()).expect("the folder is made");
        let version = site.path("state-version").expect("the layout has it");
        fs::write(version, "4\n").expect("it is written");
        let archive = nightshift_infra::archive::root(&site).expect("an archive");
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
