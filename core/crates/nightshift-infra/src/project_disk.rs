//! The disk a whole project takes: its records folder, and every worktree of its shifts and agents
//! wherever it is. Nothing measures it by itself. Whoever asks gets the last figure at once, and
//! one that is out of date is measured again by a process beside the caller, one for a project.

use std::path::{Path, PathBuf};
use std::{fmt, fs, io};

use nightshift_domain::bytes::size;
use nightshift_domain::layout::shifts;

use crate::computer_use::{self, is_older, launch, ONCE, PROJECT_DISK};
use crate::lock::{self, PidLock};
use crate::site::Site;
use crate::{
    archive, checkouts, clock, disk_use, filed_shift, record_files, records, worktree_aside, write,
};

/// The layout key of the folder the figure is kept in.
pub const PLACE: &str = "project-disk";

/// The files of that folder: the last measurement, and the lock of whoever measures.
const MEASURED: &str = "measured";
const LOCK: &str = ".lock";
/// The fields of a measurement: when it was made, and the bytes or why there are none.
const AT: &str = "at";
const BYTES: &str = "bytes";
const FAILED: &str = "failed";

/// What is known of the disk a project takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Known {
    /// Nobody asked for it before.
    Unmeasured,
    Measured {
        bytes: u64,
        /// When, in milliseconds since 1970.
        at: i64,
    },
    /// Why it could not be measured.
    Failed(String),
}

/// As a person reads it: `3.4 GB, measured 2026-12-22 10:00:00 (UTC+04:00)`.
impl fmt::Display for Known {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unmeasured => f.write_str("being measured, ask again in a moment"),
            Self::Measured { bytes, at } => {
                write!(f, "{}, measured {}", size(*bytes), computer_use::time(*at))
            }
            Self::Failed(why) => write!(f, "could not be read: {why}"),
        }
    }
}

/// The disk the project takes as it was last measured. When that is missing or out of date it is
/// measured beside the caller, who never waits for it.
#[must_use]
pub fn ask(site: &Site) -> Known {
    let Some(folder) = place(site) else {
        return Known::Unmeasured;
    };
    if is_due(&folder) && !lock::held(&folder.join(LOCK)) {
        launch(site, &[PROJECT_DISK]);
    }
    known(&folder)
}

/// Measures the disk the project takes and keeps it, unless it is not due or another process
/// measures it now.
///
/// # Errors
/// A folder could not be read, which is kept in place of the figure, or nothing could be kept.
pub fn measure(site: &Site) -> Result<(), String> {
    let Some(folder) = place(site) else {
        return Ok(());
    };
    let unkept = |e: io::Error| format!("{} could not be kept: {e}", folder.display());
    fs::create_dir_all(&folder).map_err(unkept)?;
    let Some(_held) = PidLock::acquire_for_long(&folder.join(LOCK), ONCE) else {
        return Ok(());
    };
    // The one before this may have finished meanwhile.
    if !is_due(&folder) {
        return Ok(());
    }
    let measured = folders(site)
        .and_then(|all| disk_use::of(&all))
        .map_err(|e| e.to_string());
    let (name, value) = match &measured {
        Ok(bytes) => (BYTES, bytes.to_string()),
        Err(why) => (FAILED, why.replace('\n', " ")),
    };
    let text = format!("{AT}={}\n{name}={value}\n", clock::epoch_millis());
    write::replace(&folder.join(MEASURED), &text).map_err(unkept)?;
    measured
        .map(drop)
        .map_err(|why| format!("the project's disk could not be measured: {why}"))
}

/// The folder the figure is kept in; `None` when the project has no records or an older layout.
fn place(site: &Site) -> Option<PathBuf> {
    site.path(PLACE).filter(|_| site.state().root().is_dir())
}

fn is_due(folder: &Path) -> bool {
    is_older(&folder.join(MEASURED), disk_use::EVERY)
}

fn known(folder: &Path) -> Known {
    let told = |name| records::field(&folder.join(MEASURED), name);
    let bytes = told(BYTES).and_then(|bytes| bytes.parse().ok());
    let at = told(AT).and_then(|at| at.parse().ok());
    match bytes.zip(at) {
        Some((bytes, at)) => Known::Measured { bytes, at },
        None => told(FAILED).map_or(Known::Unmeasured, Known::Failed),
    }
}

/// The records folder and every worktree that a live or a filed shift, or one of its agents, names.
fn folders(site: &Site) -> io::Result<Vec<PathBuf>> {
    let worktrees = worktree_records(site)?;
    let worktrees = worktrees
        .iter()
        .filter_map(|record| worktree_aside::named_by(record));
    Ok(std::iter::once(site.state().root().to_path_buf())
        .chain(worktrees)
        .collect())
}

/// Every record of a worktree that a live or a filed shift, or one of its agents, works or worked
/// in.
///
/// # Errors
/// A folder of the archive cannot be read.
pub fn worktree_records(site: &Site) -> io::Result<Vec<PathBuf>> {
    let live: Vec<(String, PathBuf)> = if site.keeps_shifts() {
        shifts(site.state())
            .iter()
            .flat_map(|name| checkouts::records(&site.for_shift(name)))
            .collect()
    } else {
        checkouts::records(site)
    };
    let mut all: Vec<PathBuf> = live.into_iter().map(|(_, record)| record).collect();
    for dir in filed(site)? {
        // Every record of a worktree is in one folder, the one that holds the only one's.
        let only = filed_shift::in_folder(site.table(), &dir, "shift-worktree");
        let runtime = only.as_deref().and_then(Path::parent);
        all.extend(runtime.map_or_default(checkouts::records_in));
    }
    Ok(all)
}

/// The folder of every shift filed in the project's archive, and of each of its agents.
fn filed(site: &Site) -> io::Result<Vec<PathBuf>> {
    let Some(root) = archive::root(site) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for shift in filed_shift::folders(&root)? {
        let agents = filed_shift::agents_folder(&shift);
        let (names, _) = record_files::entries(&agents)
            .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", agents.display())))?;
        out.extend(names.iter().map(|name| agents.join(name)));
        out.push(shift);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disk_use::tests::{file, is_about};

    /// Has the shift whose record this is work in `worktree`.
    fn works_in(record: &Path, worktree: &Path) {
        fs::create_dir_all(record.parent().expect("a folder")).expect("it is made");
        fs::write(record, format!("path={}\n", worktree.display())).expect("it is written");
    }

    #[test]
    fn a_worktree_outside_the_records_counts_once_and_the_figure_stays_until_it_is_due() {
        let root = std::env::temp_dir().join(format!("ns-project-disk-{}", std::process::id()));
        write::drop_path(&root).expect("the folder is clear");
        let (project, outside) = (root.join("harbor"), root.join("outside"));
        let site = Site::open(&project, None).expect("the site opens");
        let records = site.state().root();
        let inside = records.join("worktrees/night");
        for folder in [&inside, &outside] {
            fs::create_dir_all(folder).expect("it is made");
        }
        fs::write(site.path("state-version").expect("a place"), "4\n").expect("it is written");
        assert_eq!(ask_nobody(&site), Known::Unmeasured);

        // Two live shifts and a filed one, with one worktree inside the records and one outside.
        let own = |shift: &str| {
            site.for_shift(shift)
                .path("shift-worktree")
                .expect("a place")
        };
        works_in(&own("night"), &inside);
        works_in(&own("dusk"), &outside);
        let filed = archive::root(&site).expect("an archive").join("dawn");
        let record = filed_shift::in_folder(site.table(), &filed, "shift-worktree");
        works_in(&record.expect("a place"), &outside);
        file(&inside.join("one"));
        file(&outside.join("two"));

        measure(&site).expect("it is measured");
        let first = ask_nobody(&site);
        let Known::Measured { bytes, .. } = first else {
            panic!("a figure: {first:?}");
        };
        assert!(is_about(bytes, 2), "{bytes}");

        file(&outside.join("three"));
        measure(&site).expect("it is not due");
        assert_eq!(ask_nobody(&site), first);
        write::drop_path(&root).expect("the folder is removed");
    }

    /// What [`ask`] answers, with nothing started beside it.
    fn ask_nobody(site: &Site) -> Known {
        known(&place(site).expect("a place"))
    }
}
