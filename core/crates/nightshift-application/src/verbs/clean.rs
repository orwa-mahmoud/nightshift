//! `ns clean`: find, and with `--apply` remove, the leftovers of temporary files whose release,
//! as the lifecycle table declares it, now holds: a finished or filed shift's scratch, a lock whose
//! holder is gone, the watchman's or provisioning's scratch once they are done. It reads only the
//! lifecycle table and what is on disk: no model, no app, no daemon. Records, logs, evidence,
//! usage, personal files, source files and worktrees are never taken; an abandoned worktree is
//! named for the owner to review. A preview changes nothing; an apply checks every candidate
//! again under the site lock just before it goes, and records the pass in each shift log.

use crate::system::disk_use;
use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::at_once;
use crate::checkout::checkouts;
use crate::checkout::provision;
use crate::host::hosts::may_run;
use crate::project::site::Site;
use crate::project::workspace::workspace_root;
use crate::rules::rules_loader::{ingest, json_text};
use crate::shift::unfinished::{self, Unfinished};
use crate::shift::watchman_start::{watching, Watching};
use crate::system::lock::{PidLock, SHORT_WAIT};
use nightshift_domain::cleanup::{judge, Facts, Guard, Standing, Verdict};
use nightshift_domain::freed::Freed;
use nightshift_domain::lifecycle::{FileClass, Lifecycle as Kind, Release};
use nightshift_domain::shift_records::ShiftState;

use crate::app::shifts::{self, Shift};

const USAGE: &str = include_str!("../../usage/clean.txt");
const DAY_SECONDS: u64 = 86_400;
/// The key of what a stopped command left half written, which no lifecycle row names: it may stand
/// beside any record.
const UNFINISHED: &str = "unfinished-write";
/// How a pass opens its line in a shift's log.
const LOGGED: &str = "cleaner: ";
/// The rules file's block of Cleaner settings.
const SETTINGS: &str = "cleanup";

/// When Cleaner sweeps on its own; never unless the owner says so.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum After {
    #[default]
    Never,
    /// When a shift ends.
    Completion,
    /// When Archive files a shift.
    Archive,
}

/// What the owner's settings ask of Cleaner.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settings {
    pub after: After,
    /// An automatic sweep removes what it finds; otherwise it only records what it would take.
    pub apply: bool,
    /// Automatic sweeps are held until the owner resumes them.
    pub paused: bool,
    /// Keys never taken.
    pub exclude: Vec<String>,
    /// Releases taken; empty is every one.
    pub categories: Vec<String>,
    /// Days a disposable file is kept for, however settled.
    pub keep_days: u64,
}

impl Settings {
    /// Whether the owner keeps files of `key`, which `release` would let go.
    fn excludes(&self, key: &str, release: Release) -> bool {
        self.exclude.iter().any(|k| k == key)
            || !self.categories.is_empty() && !self.categories.iter().any(|c| c == release.word())
    }

    /// The `cleanup` block of `site`'s rules; the defaults where it says nothing.
    #[must_use]
    pub fn of(site: &Site) -> Self {
        let rows = site
            .path("rules")
            .filter(|p| p.holds_file())
            .and_then(|p| ingest(&p).ok())
            .unwrap_or_default();
        let list = |key: &str| -> Vec<String> {
            rows.iter()
                .filter(|r| r.p1 == SETTINGS && r.p2 == key && !r.p3.is_empty())
                .map(|r| json_text(&r.value))
                .collect()
        };
        let scalar = |key: &str| {
            rows.iter()
                .find(|r| r.p1 == SETTINGS && r.p2 == key && r.p3.is_empty())
                .map(|r| json_text(&r.value))
        };
        Self {
            after: match scalar("after").as_deref() {
                Some("completion") => After::Completion,
                Some("archive") => After::Archive,
                _ => After::Never,
            },
            apply: scalar("mode").as_deref() == Some("apply"),
            paused: scalar("paused").as_deref() == Some("true"),
            exclude: list("exclude"),
            categories: list("categories"),
            keep_days: rows
                .iter()
                .find(|r| r.p1 == SETTINGS && r.p2 == "keepDays" && r.p3.is_empty())
                .and_then(|r| r.value.parse().ok())
                .unwrap_or(0),
        }
    }
}

/// One leftover, as it was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub path: PathBuf,
    pub key: String,
    /// The room it takes.
    pub bytes: u64,
    /// The room that removing it gives back.
    pub freed: Freed,
    /// When it last changed, so the apply can tell it is the same file.
    modified: Option<SystemTime>,
    pub verdict: Verdict,
    pub depends: Vec<String>,
    /// The shifts whose shift logs record what happens to it.
    runs: Vec<String>,
    /// The half-written record it is, which is settled rather than removed.
    unfinished: Option<Unfinished>,
}

/// A worktree whose shift is done, for the owner to review: Cleaner never removes one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Worktree {
    pub path: String,
    pub branch: String,
    pub changes: usize,
}

/// Everything one pass found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pass {
    pub found: Vec<Found>,
    pub worktrees: Vec<Worktree>,
    /// How many present files of how many keys are records Cleaner never takes.
    pub protected: (usize, usize),
}

fn standing(run: &Shift) -> Standing {
    if run.archive.is_some() {
        return Standing::Filed;
    }
    let left = nightshift_domain::shift_records::work_left(&run.items);
    match run.standing() {
        ShiftState::Armed => Standing::Working,
        ShiftState::Stopped => Standing::Resumable,
        ShiftState::NotArmed if left == Some(true) => Standing::Resumable,
        ShiftState::Ended | ShiftState::NotArmed => Standing::Finished,
    }
}

/// Whether the process a lock folder names still runs, or may; `None` when it names none.
fn holder(path: &Path) -> Option<bool> {
    let pid = fs::read_to_string(path.join("pid")).ok()?;
    let pid = pid.trim();
    pid.parse::<u32>().is_ok().then(|| may_run(pid))
}

/// Whether the watchman of the site's shift still runs, or may.
fn watchman_runs(site: &Site) -> bool {
    !matches!(
        watching(site),
        Watching::Stale(_) | Watching::Unusable | Watching::None
    )
}

/// A key's file for one shift, whose live folder is `folder`: in the shift's own folder, which for a
/// filed shift is in the archive.
fn run_path(live: &Site, folder: &Path, run: &Shift, key: &str) -> Option<PathBuf> {
    let path = live.path(key)?;
    match path.strip_prefix(folder) {
        Ok(inside) => Some(run.dir.join(inside)),
        Err(_) => None,
    }
}

/// What one shift has that a pass looks at.
struct Kept<'a> {
    /// Its watchman still runs.
    watchman: bool,
    /// Where each record the lifecycle names is, or would be.
    files: Vec<(&'a FileClass, PathBuf)>,
    /// The worktrees it left, once it is finished or filed.
    worktrees: Vec<Worktree>,
}

/// What `run` has, read from the disk.
fn kept<'a>(
    workspace: &Path,
    table: &'a BTreeMap<String, FileClass>,
    run: &Shift,
) -> Result<Kept<'a>, String> {
    let site = Site::open(workspace, Some(run.live_name.clone())).map_err(|e| e.to_string())?;
    let shifts = site.path("shifts").unwrap_or_default();
    let folder = shifts.join(&run.live_name);
    let path = |key: &str| run_path(&site, &folder, run, key);
    let worktrees = if matches!(standing(run), Standing::Finished | Standing::Filed) {
        let runtime =
            path("shift-worktree").and_then(|record| record.parent().map(Path::to_path_buf));
        let records = runtime.map_or_default(|dir| checkouts::records_in(&dir));
        records
            .iter()
            .filter_map(|record| worktree(record))
            .collect()
    } else {
        Vec::new()
    };
    Ok(Kept {
        watchman: watchman_runs(&site),
        files: table
            .values()
            .filter_map(|class| Some((class, path(&class.key)?)))
            .collect(),
        worktrees,
    })
}

/// One pass's scan: what it knows of the site, and what it found so far.
struct Scan {
    settings: Settings,
    /// The watchman of the shift looked at still runs.
    watchman: bool,
    provision: bool,
    now: SystemTime,
    seen: BTreeSet<PathBuf>,
    protected_keys: BTreeSet<String>,
    pass: Pass,
}

impl Scan {
    /// Looks at every record of `run` the lifecycle names, and at the worktrees it left.
    fn look_run(&mut self, run: &Shift, kept: Kept) {
        self.watchman = kept.watchman;
        for (class, path) in kept.files {
            self.look(class, path, standing(run), vec![run.live_name.clone()]);
        }
        self.pass.worktrees.extend(kept.worktrees);
    }

    /// Looks at every record the shifts share, outside the shifts folder, as settled as `settled`.
    fn look_shared(
        &mut self,
        table: &BTreeMap<String, FileClass>,
        shared_site: &Site,
        settled: Standing,
        covered: &[String],
    ) {
        let runs_folder = shared_site.path("shifts");
        for class in table.values() {
            let Some(path) = shared_site.path(&class.key) else {
                continue;
            };
            if !runs_folder.as_ref().is_some_and(|r| path.starts_with(r)) {
                self.look(class, path, settled, covered.to_vec());
            }
        }
    }

    /// Judge the file `class` names at `path`, when it is there and not judged yet.
    fn look(&mut self, class: &FileClass, path: PathBuf, standing: Standing, runs: Vec<String>) {
        let Ok(meta) = fs::symlink_metadata(&path) else {
            return;
        };
        if !self.seen.insert(path.clone()) {
            return;
        }
        if class.lifecycle != Kind::Temporary {
            self.protected_keys.insert(class.key.clone());
            self.pass.protected.0 += 1;
            return;
        }
        let (modified, age_days) = self.age(&meta);
        let guard = if meta.file_type().is_symlink() {
            Guard::Linked
        } else if self.settings.excludes(&class.key, class.release) {
            Guard::Excluded
        } else {
            Guard::None
        };
        let verdict = judge(&Facts {
            release: class.release,
            standing,
            holder_alive: (class.release == Release::HolderExited)
                .then(|| holder(&path))
                .flatten(),
            watchman_runs: self.watchman,
            provision_open: self.provision,
            guard,
            age_days,
            keep_days: self.settings.keep_days,
        });
        self.pass.found.push(Found {
            bytes: disk_use::taken_by(&path),
            freed: disk_use::freed_by(&path),
            path,
            key: class.key.clone(),
            modified,
            verdict,
            depends: class.depends.clone(),
            runs,
            unfinished: None,
        });
    }
}

impl Scan {
    /// When `meta`'s file last changed, and how many days ago.
    fn age(&self, meta: &fs::Metadata) -> (Option<SystemTime>, u64) {
        let modified = meta.modified().ok();
        let days = modified
            .and_then(|m| self.now.duration_since(m).ok())
            .map_or(0, |d| d.as_secs() / DAY_SECONDS);
        (modified, days)
    }

    /// Looks at what stopped commands left half written: in any folder but those in `others`, the
    /// folders of the shifts this pass does not cover.
    fn look_unfinished(
        &mut self,
        site: &Site,
        others: &[PathBuf],
        covered: &[String],
    ) -> Result<(), String> {
        let found = unfinished::find(site).map_err(|e| e.to_string())?;
        for one in found {
            let Ok(meta) = fs::symlink_metadata(&one.path) else {
                continue;
            };
            if others.iter().any(|dir| one.path.starts_with(dir)) {
                continue;
            }
            let (modified, age_days) = self.age(&meta);
            let release = Release::HolderExited;
            let verdict = judge(&Facts {
                release,
                // Nothing comes back for it, whatever the shift does.
                standing: Standing::Finished,
                holder_alive: Some(one.writer_runs),
                watchman_runs: self.watchman,
                provision_open: self.provision,
                guard: if self.settings.excludes(UNFINISHED, release) {
                    Guard::Excluded
                } else {
                    Guard::None
                },
                age_days,
                keep_days: self.settings.keep_days,
            });
            self.pass.found.push(Found {
                bytes: disk_use::taken_by(&one.path),
                freed: disk_use::freed_by(&one.path),
                path: one.path.clone(),
                key: UNFINISHED.to_owned(),
                modified,
                verdict,
                depends: Vec::new(),
                runs: covered.to_vec(),
                unfinished: Some(one),
            });
        }
        Ok(())
    }
}

/// Find every leftover of `workspace`, or of the shift named; change nothing.
///
/// # Errors
/// The lifecycle or layout table cannot be read, or the shifts cannot be.
pub fn find(workspace: &Path, named: Option<&str>) -> Result<Pass, String> {
    let table = crate::project::tables::lifecycle_table().map_err(|e| e.to_string())?;
    let shared_site = Site::open(workspace, None).map_err(|e| e.to_string())?;
    let all = shifts::all(workspace).map_err(|e| format!("the shifts cannot be read: {e:?}"))?;
    let chosen: Vec<&Shift> = match named {
        Some(name) => shifts::named(&all, name)?,
        None => all.iter().collect(),
    };
    let mut scan = Scan {
        settings: Settings::of(&shared_site),
        watchman: false,
        provision: provision::is_open(&shared_site),
        now: crate::system::clock::now(),
        seen: BTreeSet::new(),
        protected_keys: BTreeSet::new(),
        pass: Pass::default(),
    };
    let each_kept = at_once::each(&chosen, |run| kept(workspace, &table, run));
    for (run, kept) in chosen.iter().zip(each_kept) {
        scan.look_run(run, kept?);
    }
    // What every shift shares is as settled as the least settled shift.
    let every: Vec<Standing> = all.iter().map(standing).collect();
    scan.watchman = watchman_runs(&shared_site);
    let covered: Vec<String> = chosen.iter().map(|r| r.live_name.clone()).collect();
    scan.look_shared(&table, &shared_site, Standing::of_all(&every), &covered);
    let others: Vec<PathBuf> = all
        .iter()
        .filter(|r| !covered.contains(&r.live_name))
        .map(|r| r.dir.clone())
        .collect();
    scan.look_unfinished(&shared_site, &others, &covered)?;
    scan.pass.protected.1 = scan.protected_keys.len();
    Ok(scan.pass)
}

/// The worktree `record` names, that a done shift left, with its branch and the changes still in it.
fn worktree(record: &Path) -> Option<Worktree> {
    let path = crate::record::records::field(record, "path")?;
    if !Path::new(&path).holds_folder() {
        return None;
    }
    let git = |args: &[&str]| crate::checkout::git::said(Path::new(&path), args);
    Some(Worktree {
        branch: git(&["rev-parse", "--abbrev-ref", "HEAD"])
            .unwrap_or_default()
            .trim()
            .to_owned(),
        changes: git(&["status", "--porcelain", "--untracked-files=normal"])
            .map_or(0, |o| o.lines().count()),
        path,
    })
}

/// What an apply did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Applied {
    pub removed: Vec<(PathBuf, Freed)>,
    pub failed: Vec<(PathBuf, String)>,
    pub skipped: usize,
}

impl Applied {
    /// The room it gave back.
    fn freed(&self) -> Freed {
        self.removed.iter().map(|(_, freed)| *freed).sum()
    }
}

/// Remove what `preview` found takeable, each found again under the site lock first and taken
/// only when it is still the same file and still takeable. Records the pass in the shift log of
/// each shift it covered.
///
/// # Errors
/// The lock cannot be held, or the leftovers cannot be found again.
pub fn apply(workspace: &Path, named: Option<&str>, preview: &Pass) -> Result<Applied, String> {
    let site = Site::open(workspace, None).map_err(|e| e.to_string())?;
    let lock = site
        .path("lock")
        .ok_or("this workspace keeps no site lock")?;
    let _held = PidLock::acquire(&lock, SHORT_WAIT).ok_or("another writer holds the site lock")?;
    let again = find(workspace, named)?;
    let mut done = Applied::default();
    let mut logs: BTreeSet<String> = BTreeSet::new();
    for before in preview
        .found
        .iter()
        .filter(|f| matches!(f.verdict, Verdict::Take(_)))
    {
        // The lock this pass holds is its own, never a leftover.
        if before.path == lock {
            continue;
        }
        let now = again.found.iter().find(|f| f.path == before.path);
        let still = now.is_some_and(|n| {
            matches!(n.verdict, Verdict::Take(_))
                && n.modified == before.modified
                && n.bytes == before.bytes
        });
        if !still {
            done.skipped += 1;
            continue;
        }
        logs.extend(before.runs.iter().cloned());
        let freed = disk_use::freed_by(&before.path);
        let gone = before.unfinished.as_ref().map_or_else(
            || crate::system::write::drop_path(&before.path),
            Unfinished::settle,
        );
        match gone {
            Ok(()) => done.removed.push((before.path.clone(), freed)),
            Err(e) => done.failed.push((before.path.clone(), e.to_string())),
        }
    }
    let line = Logged::Removed {
        files: done.removed.len() as u64,
        freed: done.freed(),
        changed: done.skipped as u64,
        failed: done.failed.len() as u64,
    }
    .to_string();
    for run in logs {
        let run_site = Site::open(workspace, Some(run.clone())).map_err(|e| e.to_string())?;
        if let Err(e) = crate::shift::shift_log::append(&run_site, &line) {
            eprintln!("clean: the shift log of {run} was not written: {e}");
        }
    }
    Ok(done)
}

/// The sweep the owner set to follow `moment` for `run`: none unless the settings name that moment
/// and are not paused; it records what it would take, or takes it when the settings say apply.
/// A sweep that fails is logged and changes nothing more: it never stops what it follows.
pub fn after(workspace: &Path, run: &str, moment: After) {
    let Ok(site) = Site::open(workspace, None) else {
        return;
    };
    let settings = Settings::of(&site);
    if settings.after != moment || moment == After::Never || settings.paused {
        return;
    }
    let pass = match find(workspace, Some(run)) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("clean: the sweep after {run} did not look: {e}");
            return;
        }
    };
    if settings.apply {
        if let Err(e) = apply(workspace, Some(run), &pass) {
            eprintln!("clean: the sweep after {run} did not apply: {e}");
        }
        return;
    }
    let takeable: Vec<&Found> = pass
        .found
        .iter()
        .filter(|f| matches!(f.verdict, Verdict::Take(_)))
        .collect();
    let line = Logged::Looked {
        files: takeable.len() as u64,
        freed: takeable.iter().map(|f| f.freed).sum(),
    }
    .to_string();
    if let Ok(run_site) = Site::open(workspace, Some(run.to_owned())) {
        if let Err(e) = crate::shift::shift_log::append(&run_site, &line) {
            eprintln!("clean: the shift log of {run} was not written: {e}");
        }
    }
}

/// What one pass did, as its line in a shift's log keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Logged {
    /// It took leftovers, left the ones that changed since they were found, and could not take some.
    Removed {
        files: u64,
        freed: Freed,
        changed: u64,
        failed: u64,
    },
    /// It only looked: this much could go.
    Looked { files: u64, freed: Freed },
}

/// What stands before a figure that is a most.
const AT_MOST: &str = "up to ";

/// The room a removal gives back in whole bytes, as a line of the log keeps it.
fn in_bytes(freed: Freed) -> String {
    let at_most = if freed.is_exact() { "" } else { AT_MOST };
    format!("{at_most}{} bytes", freed.most)
}

impl fmt::Display for Logged {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(LOGGED)?;
        match self {
            Self::Removed {
                files,
                freed,
                changed,
                failed,
            } => write!(
                f,
                "removed {files} leftover(s), reclaimed {}, skipped {changed}, failed {failed}",
                in_bytes(*freed)
            ),
            Self::Looked { files, freed } => write!(
                f,
                "would remove {files} leftover(s), {}; nothing was changed",
                in_bytes(*freed)
            ),
        }
    }
}

impl Logged {
    /// Whether `text`, a log line without its time, tells of a pass.
    #[must_use]
    pub fn is_pass(text: &str) -> bool {
        text.starts_with(LOGGED)
    }

    /// The pass `text` tells of; `None` when its numbers are not all there.
    #[must_use]
    pub fn read(text: &str) -> Option<Self> {
        let said = text.strip_prefix(LOGGED)?;
        let numbers: Vec<u64> = said
            .split(|c: char| !c.is_ascii_digit())
            .filter_map(|word| word.parse().ok())
            .collect();
        let freed = if said.contains(AT_MOST) {
            Freed::up_to
        } else {
            Freed::exactly
        };
        match numbers[..] {
            [files, bytes, changed, failed] if said.starts_with("removed ") => {
                Some(Self::Removed {
                    files,
                    freed: freed(bytes),
                    changed,
                    failed,
                })
            }
            [files, bytes] if said.starts_with("would remove ") => Some(Self::Looked {
                files,
                freed: freed(bytes),
            }),
            _ => None,
        }
    }

    /// The pass as the app reads it.
    #[must_use]
    pub fn json(self) -> serde_json::Value {
        match self {
            Self::Removed {
                files,
                freed,
                changed,
                failed,
            } => serde_json::json!({
                "removed": true, "files": files, "freed": freed.json(), "changed": changed, "failed": failed,
            }),
            Self::Looked { files, freed } => serde_json::json!({
                "removed": false, "files": files, "freed": freed.json(), "changed": 0, "failed": 0,
            }),
        }
    }
}

fn fail(message: &str, code: u8) -> u8 {
    eprintln!("clean: {message}");
    code
}

/// The pass as JSON, as the app shows it: every candidate, skip and worktree, and what is protected.
fn pass_json(pass: &Pass) -> serde_json::Value {
    let mut candidates = Vec::new();
    let mut skipped = Vec::new();
    for f in &pass.found {
        let (Verdict::Take(why) | Verdict::Skip(why)) = f.verdict;
        let mut one = serde_json::json!({
            "path": f.path.display().to_string(),
            "key": f.key,
            "reason": why.to_string(),
            "why": why.key(),
            "keepDays": why.keep_days(),
        });
        if matches!(f.verdict, Verdict::Take(_)) {
            one["bytes"] = serde_json::json!(f.bytes);
            one["freed"] = f.freed.json();
            one["depends"] = serde_json::json!(f.depends);
            candidates.push(one);
        } else {
            skipped.push(one);
        }
    }
    serde_json::json!({
        "candidates": candidates,
        "skipped": skipped,
        "worktrees": pass.worktrees.iter().map(|w| serde_json::json!({ "path": w.path, "branch": w.branch, "changes": w.changes })).collect::<Vec<_>>(),
        "protected": { "files": pass.protected.0, "kinds": pass.protected.1 },
    })
}

fn print(pass: &Pass) {
    for f in &pass.found {
        match &f.verdict {
            Verdict::Take(why) => {
                let from = if f.depends.is_empty() {
                    String::new()
                } else {
                    format!("\tfrom {}", f.depends.join(" "))
                };
                println!(
                    "candidate\t{}\t{}\t{}\t{why}{from}",
                    f.path.display(),
                    f.bytes,
                    f.key
                );
            }
            Verdict::Skip(why) => println!("skipped\t{}\t{}\t{why}", f.path.display(), f.key),
        }
    }
    for w in &pass.worktrees {
        println!(
            "worktree\t{}\tbranch {}\tchanges {}\treview it yourself: Cleaner never removes a worktree",
            w.path, w.branch, w.changes
        );
    }
    println!(
        "protected\t{} place(s) of {} kind(s) are records, settings or state Cleaner never takes",
        pass.protected.0, pass.protected.1
    );
}

/// What `ns clean` was asked: the project, the shift, whether to apply and whether to print JSON.
struct Asked {
    project: PathBuf,
    named: Option<String>,
    apply: bool,
    json: bool,
}

fn parse(args: &[String]) -> Result<Asked, u8> {
    let mut asked = Asked {
        project: super::default_project(),
        named: super::named_shift(),
        apply: false,
        json: false,
    };
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            a @ ("--project" | "--shift") => {
                let Some(v) = args.get(i + 1) else {
                    return Err(fail(&format!("{a} needs a value"), 2));
                };
                if a == "--project" {
                    asked.project = v.into();
                } else {
                    asked.named = Some(v.clone());
                }
                i += 2;
                continue;
            }
            "--preview" => asked.apply = false,
            "--apply" => asked.apply = true,
            "--json" => asked.json = true,
            "-h" | "--help" => {
                print!("{USAGE}");
                return Err(2);
            }
            other => return Err(fail(&format!("unknown argument: {other}"), 2)),
        }
        i += 1;
    }
    Ok(asked)
}

/// `ns clean [--project DIR] [--shift NAME] [--preview | --apply] [--json]`.
pub fn run(args: &[String]) -> u8 {
    let Asked {
        project,
        named,
        apply: apply_it,
        json: as_json,
    } = match parse(args) {
        Ok(a) => a,
        Err(code) => return code,
    };
    let Ok(host) = crate::system::fs::resolved(&project) else {
        return fail(&format!("cannot cd to {}", project.display()), 1);
    };
    let workspace = match workspace_root(&host) {
        Ok(root) => root,
        Err(e) => return fail(&e.to_string(), 1),
    };
    let pass = match find(&workspace, named.as_deref()) {
        Ok(p) => p,
        Err(e) => return fail(&e, 1),
    };
    if !as_json {
        print(&pass);
    }
    let takeable: Vec<&Found> = pass
        .found
        .iter()
        .filter(|f| matches!(f.verdict, Verdict::Take(_)))
        .collect();
    if !apply_it && as_json {
        println!("{}", pass_json(&pass));
        return 0;
    }
    if !apply_it {
        println!(
            "would reclaim {} from {} leftover(s); nothing was changed: --apply removes them",
            in_bytes(takeable.iter().map(|f| f.freed).sum()),
            takeable.len()
        );
        return 0;
    }
    match apply(&workspace, named.as_deref(), &pass) {
        Ok(done) if as_json => {
            let mut out = pass_json(&pass);
            out["removed"] = serde_json::json!(done
                .removed
                .iter()
                .map(|(p, freed)| serde_json::json!({ "path": p.display().to_string(), "freed": freed.json() }))
                .collect::<Vec<_>>());
            out["failed"] = serde_json::json!(done
                .failed
                .iter()
                .map(|(p, e)| serde_json::json!({ "path": p.display().to_string(), "error": e }))
                .collect::<Vec<_>>());
            out["changedSinceFound"] = serde_json::json!(done.skipped);
            println!("{out}");
            u8::from(!done.failed.is_empty()) * 3
        }
        Ok(done) => {
            for (path, freed) in &done.removed {
                println!("removed\t{}\t{}", path.display(), freed.most);
            }
            for (path, why) in &done.failed {
                println!("failed\t{}\t{why}", path.display());
            }
            println!(
                "reclaimed {} from {} leftover(s); skipped {} that changed since they were found, failed {}",
                in_bytes(done.freed()),
                done.removed.len(),
                done.skipped,
                done.failed.len()
            );
            if done.failed.is_empty() {
                0
            } else {
                3
            }
        }
        Err(e) => fail(&e, 1),
    }
}

#[cfg(test)]
mod tests {
    use super::{after, After};
    use std::path::{Path, PathBuf};

    /// A workspace with one finished shift that left its pulse behind, and `rules` as its rules.
    fn workspace(name: &str, rules: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("ns-clean-after-{}-{name}", std::process::id()));
        match std::fs::remove_dir_all(&root) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => panic!("an earlier shift's folder {} stayed: {e}", root.display()),
        }
        let ns = root.join(".nightshift");
        std::fs::create_dir_all(ns.join("shifts/night/runtime")).unwrap();
        std::fs::write(ns.join("state-version"), "5\n").unwrap();
        crate::shift::punch_file::create(
            &ns.join("shifts/night/contract.md"),
            "# Punch List — night\n\n## Items\n\n- [x] **1. Done.** <!-- id: aa11 -->\n",
        )
        .unwrap();
        std::fs::write(ns.join("shifts/night/runtime/.shift-pulse"), "pulse\n").unwrap();
        std::fs::write(
            ns.join("shifts/night/runtime/shift-log.md"),
            "# Shift log\n",
        )
        .unwrap();
        if !rules.is_empty() {
            std::fs::write(ns.join("rules.json"), rules).unwrap();
        }
        root
    }

    fn pulse(root: &Path) -> bool {
        root.join(".nightshift/shifts/night/runtime/.shift-pulse")
            .exists()
    }

    fn log(root: &Path) -> String {
        std::fs::read_to_string(root.join(".nightshift/shifts/night/runtime/shift-log.md")).unwrap()
    }

    #[test]
    fn an_automatic_sweep_runs_only_when_the_owner_set_it_for_that_moment() {
        let never = workspace("never", "");
        after(&never, "night", After::Completion);
        assert!(
            pulse(&never) && !log(&never).contains("cleaner"),
            "no sweep by default"
        );

        let preview = workspace("preview", r#"{ "cleanup": { "after": "completion" } }"#);
        after(&preview, "night", After::Archive);
        assert!(
            !log(&preview).contains("cleaner"),
            "set for completion, not for archive"
        );
        after(&preview, "night", After::Completion);
        assert!(pulse(&preview) && log(&preview).contains("cleaner: would remove 1 leftover(s)"));

        let paused = workspace(
            "paused",
            r#"{ "cleanup": { "after": "archive", "mode": "apply", "paused": true } }"#,
        );
        after(&paused, "night", After::Archive);
        assert!(pulse(&paused), "a paused sweep takes nothing");

        let applied = workspace(
            "apply",
            r#"{ "cleanup": { "after": "archive", "mode": "apply" } }"#,
        );
        after(&applied, "night", After::Archive);
        assert!(!pulse(&applied) && log(&applied).contains("cleaner: removed 1 leftover(s)"));
        for root in [never, preview, paused, applied] {
            std::fs::remove_dir_all(root).unwrap();
        }
    }
}
