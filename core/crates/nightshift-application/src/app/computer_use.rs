//! What one shift uses of the computer, live or filed, as its page, its command and an agent of
//! the app get it.

use std::path::Path;

use nightshift_domain::computer_use::{self as figures, Figures, Sample};
use nightshift_domain::shift_records::ShiftState;
use nightshift_infra::computer::Computer;
use nightshift_infra::computer_use::{self as record, Kept};
use nightshift_infra::shift_history;
use nightshift_infra::site::Site;
use serde_json::{json, Value};

use super::records::{
    current_id, filed_shifts, in_folder, layout, shift_dir, unreadable, RecordError,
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
            "computer": { "memory": self.computer.memory, "cores": self.computer.cores },
        })
    }

    /// Whether any sample counted agents inside a session, whose memory cannot be told from its.
    #[must_use]
    pub fn inside_session(&self) -> bool {
        self.samples.iter().any(|sample| sample.inside_session)
    }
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
        let site =
            Site::open(project, Some(name)).map_err(|e| RecordError::Unreadable(e.to_string()))?;
        Some(site).filter(|site| shift_history::state(site) != ShiftState::Ended)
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
