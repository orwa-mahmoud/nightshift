//! The disk a whole project takes: its records folder, and every worktree of its shifts, agents and
//! sessions wherever it is. Nothing measures it by itself. Whoever asks gets the last figure at once, and
//! one that is out of date is measured again by a process beside the caller, one for a project.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::collections::{BTreeMap, HashMap};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::{fmt, io};

use nightshift_domain::bytes::size;
use nightshift_domain::freed::{Freed, Removal};
use nightshift_domain::layout::{is_per_shift, layout_version, shift_tail, shifts, LAYOUT_VERSION};
use nightshift_domain::lifecycle::{Lifecycle, Writer};

use crate::checkout::project_worktrees::{self, Place};
use crate::checkout::session_worktrees;
use crate::checkout::worktree_build::Build;
use crate::checkout::worktree_contents;
use crate::filing::archive;
use crate::filing::filed_shift;
use crate::filing::retention;
use crate::project::paths;
use crate::project::site::Site;
use crate::project::state_dir::{is_plain_file, is_plain_folder};
use crate::receipt::computer_use::{self, is_older, launch, ONCE, PROJECT_DISK};
use crate::record::record_files;
use crate::record::records;
use crate::system::clock;
use crate::system::disk_use;
use crate::system::lock::{self, PidLock};
use crate::system::write;

/// The layout key of the folder the figure is kept in.
pub const PLACE: &str = "project-disk";

/// The files of that folder: the last measurement, and the lock of whoever measures.
pub(crate) const MEASURED: &str = "measured";
const LOCK: &str = ".lock";
/// The fields of a measurement: when it was made, and the bytes or why there are none.
const AT: &str = "at";
const BYTES: &str = "bytes";
const FAILED: &str = "failed";
const WORKTREES: &str = "worktrees";
const BUILD: &str = "build";
const LOGS: &str = "logs";
const RECORDS: &str = "records";
const TREES: &str = "trees";
const GIVES: &str = "gives";
/// The field that says when something was removed since, so the figure is due whatever its age.
const OUTDATED: &str = "outdated";
/// How often a measurement begins again because something was removed while it ran.
const TRIES: usize = 3;

/// The four parts a figure is made of. They add up to the total.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Parts {
    /// Worktrees, without the build output in them.
    pub worktrees: u64,
    /// Build output inside worktrees.
    pub build: u64,
    /// What agents' programs printed.
    pub logs: u64,
    /// Everything else in the records folder.
    pub records: u64,
}

impl Parts {
    /// The four together.
    #[must_use]
    pub const fn total(self) -> u64 {
        self.worktrees + self.build + self.logs + self.records
    }
}

/// One worktree's own figures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tree {
    pub path: PathBuf,
    /// Its size, build output included.
    pub bytes: u64,
    /// The build output in it.
    pub build: u64,
    /// The shift it belongs to, by the name its folder has; empty when no shift is known.
    pub shift: String,
}

/// One part of what a worktree takes that a person can remove: its build output, or the rest of it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Piece {
    pub path: PathBuf,
    pub build: bool,
}

/// What comes back once every one of `pieces` has gone, beside what fewer of them give back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gives {
    pub pieces: Vec<Piece>,
    pub freed: Freed,
}

/// What is known of the disk a project takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Known {
    /// Nobody asked for it before.
    Unmeasured,
    Measured {
        bytes: u64,
        /// When, in milliseconds since 1970.
        at: i64,
        /// The four parts, once a measurement that keeps them has been made.
        parts: Option<Parts>,
        /// Each worktree, once a measurement that keeps them has been made.
        trees: Vec<Tree>,
        /// What removing worktrees, or their build output, gives back.
        gives: Vec<Gives>,
        /// It is out of date, so a new measurement is on its way.
        due: bool,
    },
    /// Why it could not be measured.
    Failed(String),
}

/// As a person reads it: `3.4 GB, measured 2026-12-22 10:00:00 (UTC+04:00)`.
impl fmt::Display for Known {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unmeasured => f.write_str("being measured, ask again in a moment"),
            Self::Measured { bytes, at, .. } => {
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

/// The same, but measured only when nobody did before, or something was removed since: its age alone is no
/// reason, for a page that says when it was measured.
#[must_use]
pub fn last(site: &Site) -> Known {
    let Some(folder) = place(site) else {
        return Known::Unmeasured;
    };
    let file = folder.join(MEASURED);
    let has_figure = records::field(&file, AT).is_some();
    if (!has_figure || has_outlived(&file)) && !lock::held(&folder.join(LOCK)) {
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
    if let Err(why) = session_worktrees::keep_unclaimed(site) {
        eprintln!("nightshift: the worktrees that sessions made were not looked for: {why}");
    }
    let measured = settled_figure(site, &folder);
    let text = match &measured {
        Ok(figure) => kept(figure),
        Err(why) => {
            eprintln!(
                "nightshift: the disk of {} could not be read: {why}",
                site.state().root().display()
            );
            format!(
                "{AT}={}\n{FAILED}={}\n",
                clock::epoch_millis(),
                why.replace('\n', " ")
            )
        }
    };
    write::replace(&folder.join(MEASURED), &text).map_err(unkept)?;
    measured
        .map(drop)
        .map_err(|why| format!("the project's disk could not be measured: {why}"))
}

/// The figure of a project nothing was removed from while it was measured. One that began before a
/// removal holds what is gone, so it is made again.
fn settled_figure(site: &Site, folder: &Path) -> Result<Figure, String> {
    let removed_since = |began: i64| {
        records::field(&folder.join(MEASURED), OUTDATED)
            .and_then(|at| at.parse::<i64>().ok())
            .is_some_and(|at| at >= began)
    };
    let mut began = clock::epoch_millis();
    let mut made = figure(site)?;
    for _ in 1..TRIES {
        if !removed_since(began) {
            break;
        }
        began = clock::epoch_millis();
        made = figure(site)?;
    }
    Ok(made)
}

/// The folder the figure is kept in; `None` when the project has no records or an older layout.
fn place(site: &Site) -> Option<PathBuf> {
    site.path(PLACE)
        .filter(|_| site.state().root().holds_folder())
}

fn is_due(folder: &Path) -> bool {
    let file = folder.join(MEASURED);
    is_older(&file, disk_use::EVERY) || has_outlived(&file)
}

/// Whether the figure in `file` tells of something that is gone, or misses what is told today.
fn has_outlived(file: &Path) -> bool {
    records::field(file, BYTES).is_some()
        && (records::field(file, GIVES).is_none()
            || records::field(file, OUTDATED).is_some()
            || trees_of(&|name: &str| records::field(file, name))
                .iter()
                .any(|tree| tree.bytes > 0 && !tree.path.is_there()))
}

/// Says that something of the project's folder was removed, so the next look measures it again.
///
/// # Errors
/// The figure's file cannot be written.
pub fn outdate(site: &Site) -> io::Result<()> {
    let Some(file) = place(site).map(|folder| folder.join(MEASURED)) else {
        return Ok(());
    };
    if is_plain_file(&file) {
        records::set(&file, OUTDATED, &clock::epoch_millis().to_string())?;
    }
    Ok(())
}

/// Keep what the build output of the worktree at `path` takes now that it was cleared, so nobody is
/// told the size it had. The whole project is measured again after it.
///
/// # Errors
/// The worktree cannot be looked through, or the figure's file cannot be written.
pub fn build_cleared(site: &Site, tree: &Place) -> Result<(), String> {
    let Some(folder) = place(site) else {
        return Ok(());
    };
    let file = folder.join(MEASURED);
    let told = |name: &str| records::field(&file, name);
    if let Some(parts) = parts_of(&told) {
        let builds = builds_of(std::slice::from_ref(tree));
        let (mut bytes, mut build) = (0, 0);
        disk_use::walk(std::slice::from_ref(&tree.path), |path, room| {
            bytes += room;
            if part_of(path, tree, &builds) == Part::Build {
                build += room;
            }
        })
        .map_err(|e| e.to_string())?;
        let figure = Figure {
            parts,
            trees: trees_of(&told),
            gives: gives_of(&told),
        }
        .with_build(&tree.shown, bytes, build);
        let at = told(AT).unwrap_or_default();
        let text = kept_at(&figure, &at);
        write::replace(&file, &text)
            .map_err(|e| format!("{} could not be kept: {e}", file.display()))?;
    }
    outdate(site).map_err(|e| format!("the project's size could not be marked out of date: {e}"))
}

fn known(folder: &Path) -> Known {
    let told = |name: &str| records::field(&folder.join(MEASURED), name);
    let bytes = told(BYTES).and_then(|bytes| bytes.parse().ok());
    let at = told(AT).and_then(|at| at.parse().ok());
    match bytes.zip(at) {
        Some((bytes, at)) => Known::Measured {
            bytes,
            at,
            parts: parts_of(&told),
            gives: gives_of(&told),
            trees: trees_of(&told),
            due: is_due(folder),
        },
        None => told(FAILED).map_or(Known::Unmeasured, Known::Failed),
    }
}

fn parts_of(told: &impl Fn(&str) -> Option<String>) -> Option<Parts> {
    Some(Parts {
        worktrees: told(WORKTREES)?.parse().ok()?,
        build: told(BUILD)?.parse().ok()?,
        logs: told(LOGS)?.parse().ok()?,
        records: told(RECORDS)?.parse().ok()?,
    })
}

fn trees_of(told: &impl Fn(&str) -> Option<String>) -> Vec<Tree> {
    let Some(count) = told(TREES).and_then(|n| n.parse::<usize>().ok()) else {
        return Vec::new();
    };
    (0..count)
        .filter_map(|i| {
            Some(Tree {
                path: PathBuf::from(told(&format!("tree{i}.path"))?),
                bytes: told(&format!("tree{i}.bytes"))?.parse().ok()?,
                build: told(&format!("tree{i}.build"))?.parse().ok()?,
                shift: told(&format!("tree{i}.shift")).unwrap_or_default(),
            })
        })
        .collect()
}

fn gives_of(told: &impl Fn(&str) -> Option<String>) -> Vec<Gives> {
    let Some(count) = told(GIVES).and_then(|n| n.parse::<usize>().ok()) else {
        return trees_of(told).iter().flat_map(untold).collect();
    };
    (0..count)
        .filter_map(|i| {
            let pieces = told(&format!("gives{i}.pieces"))?.parse::<usize>().ok()?;
            Some(Gives {
                pieces: (0..pieces)
                    .map(|j| {
                        Some(Piece {
                            path: PathBuf::from(told(&format!("gives{i}.piece{j}.path"))?),
                            build: told(&format!("gives{i}.piece{j}.build"))? == "1",
                        })
                    })
                    .collect::<Option<_>>()?,
                freed: Freed {
                    least: told(&format!("gives{i}.least"))?.parse().ok()?,
                    most: told(&format!("gives{i}.most"))?.parse().ok()?,
                },
            })
        })
        .collect()
}

/// What `tree` gives back when nobody has looked who else holds its files.
fn untold(tree: &Tree) -> [Gives; 2] {
    [(true, tree.build), (false, tree.bytes - tree.build)].map(|(build, bytes)| Gives {
        pieces: vec![Piece {
            path: tree.path.clone(),
            build,
        }],
        freed: Freed::up_to(bytes),
    })
}

/// The worktree at `path` as it is now, looked at beside the last measurement.
///
/// # Errors
/// It cannot be read.
pub fn tree_now(path: &Path) -> io::Result<(u64, Gives)> {
    let bytes = disk_use::of(&[path.to_path_buf()])?;
    let whole = Gives {
        pieces: vec![Piece {
            path: path.to_path_buf(),
            build: false,
        }],
        freed: disk_use::freed_by(path),
    };
    Ok((bytes, whole))
}

fn kept(figure: &Figure) -> String {
    kept_at(figure, &clock::epoch_millis().to_string())
}

/// `figure` as it is kept, measured at `at`.
fn kept_at(figure: &Figure, at: &str) -> String {
    let parts = figure.parts;
    let mut lines = vec![
        format!("{AT}={at}"),
        format!("{BYTES}={}", parts.total()),
        format!("{WORKTREES}={}", parts.worktrees),
        format!("{BUILD}={}", parts.build),
        format!("{LOGS}={}", parts.logs),
        format!("{RECORDS}={}", parts.records),
        format!("{TREES}={}", figure.trees.len()),
    ];
    for (i, tree) in figure.trees.iter().enumerate() {
        let path = tree.path.display().to_string().replace('\n', " ");
        lines.extend([
            format!("tree{i}.path={path}"),
            format!("tree{i}.bytes={}", tree.bytes),
            format!("tree{i}.build={}", tree.build),
            format!("tree{i}.shift={}", tree.shift.replace('\n', " ")),
        ]);
    }
    lines.push(format!("{GIVES}={}", figure.gives.len()));
    for (i, gives) in figure.gives.iter().enumerate() {
        lines.extend([
            format!("gives{i}.least={}", gives.freed.least),
            format!("gives{i}.most={}", gives.freed.most),
            format!("gives{i}.pieces={}", gives.pieces.len()),
        ]);
        for (j, piece) in gives.pieces.iter().enumerate() {
            let path = piece.path.display().to_string().replace('\n', " ");
            lines.extend([
                format!("gives{i}.piece{j}.path={path}"),
                format!("gives{i}.piece{j}.build={}", u8::from(piece.build)),
            ]);
        }
    }
    lines.join("\n") + "\n"
}

struct Figure {
    parts: Parts,
    trees: Vec<Tree>,
    gives: Vec<Gives>,
}

impl Figure {
    /// The same figure once the worktree at `path` takes `bytes`, `build` of them build output.
    fn with_build(mut self, path: &Path, bytes: u64, build: u64) -> Self {
        let Some(tree) = self.trees.iter_mut().find(|tree| tree.path == path) else {
            return self;
        };
        let moved = |part: u64, was: u64, is: u64| (part + is).saturating_sub(was);
        self.parts.build = moved(self.parts.build, tree.build, build);
        self.parts.worktrees = moved(self.parts.worktrees, tree.bytes - tree.build, bytes - build);
        (tree.bytes, tree.build) = (bytes, build);
        let gone = Piece {
            path: path.to_path_buf(),
            build: true,
        };
        // What it held with others comes back with the last of those.
        for gives in &mut self.gives {
            gives.pieces.retain(|piece| *piece != gone);
        }
        self.gives.retain(|gives| !gives.pieces.is_empty());
        if build > 0 {
            self.gives.push(Gives {
                pieces: vec![gone],
                freed: Freed::up_to(build),
            });
        }
        self
    }
}

/// One walk of the records folder and every worktree, each counted path put in one part.
fn figure(site: &Site) -> Result<Figure, String> {
    let trees = project_worktrees::all(site).map_err(|e| e.to_string())?;
    let logs = log_places(site).map_err(|e| e.to_string())?;
    let folders = folders_of(site, &trees);
    let mut parts = Parts::default();
    // The bytes of each worktree, and those of its build output.
    let mut sizes = vec![(0, 0); trees.len()];
    let builds = builds_of(&trees);
    // A piece is `None` for what stays whatever a person removes on the Health page.
    let mut removal: Removal<Option<Piece>> = Removal::default();
    let trees_at = Within::of(trees.iter().map(|tree| tree.path.as_path()));
    let logs = Within::of(logs.iter().map(PathBuf::as_path));
    disk_use::walk_held(&folders, |path, room, held| {
        let at = trees_at.holder(path);
        let tree = at.map(|at| &trees[at]);
        let part = match tree {
            Some(tree) => part_of(path, tree, &builds),
            None if logs.holder(path).is_some() => Part::Logs,
            None => Part::Records,
        };
        match part {
            Part::Worktrees => parts.worktrees += room,
            Part::Build => parts.build += room,
            Part::Logs => parts.logs += room,
            Part::Records => parts.records += room,
        }
        let is_build = part == Part::Build;
        if let Some((bytes, build)) = at.map(|at| &mut sizes[at]) {
            *bytes += room;
            *build += if is_build { room } else { 0 };
        }
        let piece = tree.map(|tree| Piece {
            path: tree.shown.clone(),
            build: is_build,
        });
        removal.take(piece, *held);
    })
    .map_err(|e| e.to_string())?;
    let gives = removal
        .by_parts()
        .into_iter()
        .filter_map(|(pieces, freed)| {
            let pieces = pieces.into_iter().collect::<Option<_>>()?;
            Some(Gives { pieces, freed })
        })
        .collect();
    let trees = trees
        .into_iter()
        .zip(sizes)
        .map(|(tree, (bytes, build))| Tree {
            path: tree.shown,
            bytes,
            build,
            shift: tree.shift,
        })
        .collect();
    Ok(Figure {
        parts,
        trees,
        gives,
    })
}

/// The build output of each worktree. One that cannot be looked through counts whole as a worktree.
fn builds_of(trees: &[Place]) -> BTreeMap<PathBuf, Build> {
    trees
        .iter()
        .filter(|tree| tree.path.holds_folder())
        .filter_map(|tree| {
            let checkout = records::field(&tree.record, "checkout").unwrap_or_default();
            let known = worktree_contents::known(&tree.record);
            match Build::of(&tree.path, Path::new(&checkout), &known) {
                Ok(build) => Some((tree.path.clone(), build)),
                Err(why) => {
                    eprintln!(
                        "nightshift: the build output of {} is not known: {why}",
                        tree.shown.display()
                    );
                    None
                }
            }
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Worktrees,
    Build,
    Logs,
    Records,
}

/// Folders and files, asked which of them holds a path. A project has a worktree for each shift and
/// agent and hundreds of thousands of files, so each file asks once for each folder above it and never
/// of every worktree.
struct Within<'a>(HashMap<&'a OsStr, usize>);

impl<'a> Within<'a> {
    fn of(places: impl Iterator<Item = &'a Path>) -> Self {
        Self(
            places
                .enumerate()
                .map(|(at, place)| (place.as_os_str(), at))
                .collect(),
        )
    }

    /// The number of the innermost one that is `path` or holds it.
    fn holder(&self, path: &Path) -> Option<usize> {
        path.ancestors()
            .find_map(|folder| self.0.get(folder.as_os_str()).copied())
    }
}

/// Whether `path`, in the worktree `tree`, is build output.
fn part_of(path: &Path, tree: &Place, builds: &BTreeMap<PathBuf, Build>) -> Part {
    let is_made = builds
        .get(&tree.path)
        .zip(path.strip_prefix(&tree.path).ok())
        .is_some_and(|(build, within)| build.holds(&paths::shown(within)));
    if is_made {
        Part::Build
    } else {
        Part::Worktrees
    }
}

/// The records folder and every worktree of the project.
fn folders_of(site: &Site, trees: &[Place]) -> Vec<PathBuf> {
    std::iter::once(site.state().root().to_path_buf())
        .chain(trees.iter().map(|tree| tree.shown.clone()))
        .collect()
}

/// The logs retention counts as what programs wrote: each shift's and agent's, and the shared ones.
fn log_places(site: &Site) -> io::Result<Vec<PathBuf>> {
    let mut out = runtime_logs(site);
    let version = layout_version(site.state());
    if site.keeps_shifts() {
        for name in shifts(site.state()) {
            let of = site.for_shift(&name);
            add_logs(&of, &mut out);
        }
    } else {
        add_logs(site, &mut out);
    }
    if let Some(root) = archive::root(site) {
        for shift in filed_shift::folders(&root)? {
            add_filed_logs(site, version, &shift, &mut out);
            let agents = filed_shift::agents_folder(&shift);
            let (names, _) = record_files::entries(&agents)
                .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", agents.display())))?;
            for name in names {
                add_filed_logs(site, version, &agents.join(name), &mut out);
            }
        }
    }
    Ok(out)
}

fn add_logs(of: &Site, out: &mut Vec<PathBuf>) {
    for (key, _) in retention::RAW_LOGS {
        if let Some(path) = of.path(key).filter(|p| p.is_named()) {
            out.push(paths::resolved_as_far(&path));
        }
    }
}

fn add_filed_logs(site: &Site, version: u32, home: &Path, out: &mut Vec<PathBuf>) {
    for (key, _) in retention::RAW_LOGS {
        let Some(row) = site.table().path_at(version, key) else {
            continue;
        };
        let tail = shift_tail(row).unwrap_or(row);
        let path = home.join(tail);
        if path.is_named() {
            out.push(paths::resolved_as_far(&path));
        }
    }
}

/// The runtime logs the newest layout keeps outside any run.
fn runtime_logs(site: &Site) -> Vec<PathBuf> {
    let ns = site.state().root();
    let Ok(classes) = crate::project::tables::lifecycle_table() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for class in classes.values() {
        let shared = site
            .table()
            .path_at(LAYOUT_VERSION, &class.key)
            .is_some_and(|p| !is_per_shift(p));
        if class.lifecycle != Lifecycle::Historical || class.writer != Writer::Host || !shared {
            continue;
        }
        let Some(rel) = site.layout().relative(&class.key, "") else {
            continue;
        };
        let path = ns.join(&rel);
        if is_plain_file(&path) || is_plain_folder(&path) {
            out.push(paths::resolved_as_far(&path));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: usize = 200_000;

    /// A file whose room is given out: a disk may put that off until the file is flushed.
    fn file(path: &Path) {
        fs::write(path, vec![7_u8; SIZE]).expect("the file is written");
        let written = fs::OpenOptions::new().append(true).open(path);
        written
            .and_then(|file| file.sync_all())
            .expect("the file is flushed");
    }

    /// `bytes` is that of `files` of the test's files and of no more: a disk hands out its room in
    /// blocks, and folders and small files take some too.
    fn is_about(bytes: u64, files: u64) -> bool {
        let whole = files * SIZE as u64;
        (whole..whole + SIZE as u64).contains(&bytes)
    }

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
        fs::write(site.path("state-version").expect("a place"), "5\n").expect("it is written");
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
        let Known::Measured { bytes, parts, .. } = first.clone() else {
            panic!("a figure: {first:?}");
        };
        assert!(is_about(bytes, 2), "{bytes}");
        let parts = parts.expect("the parts");
        assert_eq!(parts.total(), bytes);
        assert!(parts.worktrees > 0, "{parts:?}");

        file(&outside.join("three"));
        measure(&site).expect("it is not due");
        assert_eq!(ask_nobody(&site), first);
        write::drop_path(&root).expect("the folder is removed");
    }

    #[test]
    fn the_parts_add_up_and_evidence_in_build_output_is_not_build() {
        let root =
            std::env::temp_dir().join(format!("ns-project-disk-parts-{}", std::process::id()));
        write::drop_path(&root).expect("the folder is clear");
        let project = root.join("harbor");
        let site = Site::open(&project, None).expect("the site opens");
        fs::create_dir_all(site.state().root()).expect("the records");
        fs::write(site.path("state-version").expect("a place"), "5\n").expect("it is written");
        let worktree = site.state().root().join("worktrees/night");
        fs::create_dir_all(worktree.join("target/evidence")).expect("the worktree");
        fs::write(worktree.join("Cargo.toml"), "[package]\nname = \"n\"\n").expect("a build file");
        fs::write(worktree.join(".gitignore"), "target/\n").expect("written");
        crate::checkout::git::exchange(&worktree, &["init", "-q"], b"", |code| code == 0)
            .expect("git answers");
        file(&worktree.join("own"));
        file(&worktree.join("target/made"));
        file(&worktree.join("target/evidence/shot"));
        let log = site
            .for_shift("night")
            .path("worker-output")
            .expect("a place");
        fs::create_dir_all(log.parent().expect("a folder")).expect("the runtime");
        file(&log);
        works_in(
            &site
                .for_shift("night")
                .path("shift-worktree")
                .expect("a place"),
            &worktree,
        );

        measure(&site).expect("it is measured");
        let Known::Measured {
            bytes,
            parts: Some(parts),
            trees,
            ..
        } = ask_nobody(&site)
        else {
            panic!("a figure with parts");
        };
        assert_eq!(parts.total(), bytes);
        assert!(parts.build > 0, "{parts:?}");
        assert!(parts.logs > 0, "{parts:?}");
        assert!(parts.worktrees > 0, "{parts:?}");
        let tree = trees
            .iter()
            .find(|t| t.path == worktree)
            .expect("the worktree");
        assert_eq!(tree.bytes, tree.build + (tree.bytes - tree.build));
        assert!(tree.build > 0 && tree.bytes > tree.build, "{tree:?}");
        write::drop_path(&root).expect("the folder is removed");
    }

    #[test]
    fn a_worktree_a_session_made_counts_as_one_and_is_the_shifts_that_works_in_it() {
        let root = std::env::temp_dir().join(format!("ns-session-tree-{}", std::process::id()));
        write::drop_path(&root).expect("the folder is clear");
        let project = root.join("harbor");
        let site = Site::open(&project, None).expect("the site opens");
        fs::create_dir_all(site.state().root()).expect("the records");
        fs::write(site.path("state-version").expect("a place"), "5\n").expect("it is written");
        let worktree = site.state().root().join("worktrees/own");
        let at = worktree.display().to_string();
        let git = |args: &[&str]| {
            crate::checkout::git::exchange(&project, args, b"", |code| code == 0)
                .expect("git answers");
        };
        git(&["init", "-q"]);
        let one = "user.email=n@example.com";
        git(&[
            "-c",
            "user.name=n",
            "-c",
            one,
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "one",
        ]);
        git(&["worktree", "add", "-q", "-b", "own", &at]);
        fs::write(worktree.join("package.json"), "{}").expect("written");
        fs::write(worktree.join(".gitignore"), "node_modules/\n").expect("written");
        fs::create_dir_all(worktree.join("node_modules/one")).expect("the packages");
        file(&worktree.join("own"));
        file(&worktree.join("node_modules/one/index.js"));
        // Another name of a file, outside the project: that room does not come back.
        file(&root.join("store"));
        fs::hard_link(
            root.join("store"),
            worktree.join("node_modules/one/kept.js"),
        )
        .expect("a second name");
        let measured = || {
            outdate(&site).expect("it is due");
            measure(&site).expect("it is measured");
            let Known::Measured {
                parts: Some(parts),
                trees,
                gives,
                ..
            } = ask_nobody(&site)
            else {
                panic!("a figure with parts");
            };
            let [tree] = <[Tree; 1]>::try_from(trees).expect("one worktree");
            (parts, tree, gives)
        };

        let (parts, tree, gives) = measured();
        assert!(
            is_about(parts.worktrees, 1) && is_about(parts.build, 2),
            "{parts:?}"
        );
        for build in [true, false] {
            let piece = Piece {
                path: worktree.clone(),
                build,
            };
            let one = gives.iter().find(|one| one.pieces == [piece.clone()]);
            assert!(
                one.is_some_and(|one| is_about(one.freed.most, 1)),
                "{gives:?}"
            );
        }
        assert_eq!(
            (tree.path.as_path(), tree.shift.as_str()),
            (worktree.as_path(), "")
        );

        // Another shift only looked at it.
        let call = |command: &str| crate::host::hook_io::HookInput {
            tool: "Bash".to_owned(),
            command: command.to_owned(),
            cwd: project.display().to_string(),
            ..Default::default()
        };
        for (shift, command) in [
            ("dusk", format!("ls {at}")),
            ("dawn", format!("touch {at}-other")),
            ("night", format!("cd {at} && npm install")),
        ] {
            let list = site.for_shift(shift).path("punch-list").expect("a place");
            fs::create_dir_all(list.parent().expect("a folder")).expect("it is made");
            fs::write(list, "# Punch List\n").expect("it is written");
            session_worktrees::note(&site.for_shift(shift), "claude", &call(&command))
                .expect("it is noted");
        }
        let (_, tree, _) = measured();
        assert_eq!(tree.shift, "night");
        assert_eq!(session_worktrees::unclaimed(&site), Vec::<PathBuf>::new());

        let cleared = crate::left_worktrees::clear_build(&project, &worktree)
            .expect("it is found")
            .expect("nothing is in it");
        assert!(is_about(cleared.freed.most, 1), "{cleared:?}");
        assert!(cleared.removed > 0, "{cleared:?}");
        says_it_is_cleared(&site, &project, &worktree);
        assert!(worktree.join("own").exists() && !worktree.join("node_modules").exists());
        write::drop_path(&root).expect("the folder is removed");
    }

    /// The figure leaves out the build output that went, before it is measured again, and a second clear
    /// says that it found nothing.
    fn says_it_is_cleared(site: &Site, project: &Path, worktree: &Path) {
        let Known::Measured {
            trees, gives, due, ..
        } = ask_nobody(site)
        else {
            panic!("nothing is measured");
        };
        assert!(due && trees.iter().all(|tree| tree.build == 0), "{trees:?}");
        let mut pieces = gives.iter().flat_map(|one| &one.pieces);
        assert!(pieces.all(|piece| !piece.build), "{gives:?}");
        let again = crate::left_worktrees::clear_build(project, worktree)
            .expect("it is found")
            .expect("nothing is in it");
        assert_eq!((again.removed, again.freed), (0, Freed::default()));
    }

    /// What [`ask`] answers, with nothing started beside it.
    fn ask_nobody(site: &Site) -> Known {
        known(&place(site).expect("a place"))
    }
}
