//! Moving a workspace's state into the current layout, on disk.
//!
//! The layout table is the whole plan: every file found at an earlier path of a key moves to that
//! key's current path, whichever layout the workspace started in, so a legacy workspace, a move cut
//! short and a folder tidied by hand are served alike, and a second run finds nothing to do.
//! [`plan`] changes nothing: it works out every step from the state folder as it is, and [`apply`]
//! takes exactly those. A journal holds the steps until the last one is taken, so an apply cut
//! short is finished from it, never from what the half-moved folder looks like. Nothing is deleted
//! or overwritten, and the state-version marker is written last.

mod documents;
mod filed;
mod halves;
mod ignore;
mod judged;
mod layout4;
mod links;
mod moves;
mod named;
mod old_lists;
mod old_logs;
mod own_words;
mod place;
mod records;
mod settings;
mod settings_only;
mod split;
mod steps;
#[cfg(test)]
mod tests;
mod waiting;

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use documents::is_md;
use moves::{composed, inner_first, inside_of, planned_moves, Moves};
use nightshift_domain::layout::{
    shifts, Row, RowKind, AGENTS_FOLDER, LAYOUT_3_AGENTS_FOLDER, LAYOUT_3_RUNTIME_FOLDER,
    LAYOUT_3_SHIFTS_FOLDER, LAYOUT_VERSION, SHIFTS_FOLDER,
};
use nightshift_domain::list_files::ONE_FILE_LIST;
use nightshift_domain::migrate::{offer, Record};
use nightshift_domain::path_text::under;
use nightshift_domain::state_kind::{refuse_message, StateKind};
use old_lists::NewFiles;
pub(crate) use settings::current_rules;
use steps::{Disk, Holds, Setting, Step, Steps};

use crate::project::site::Site;
use crate::project::state_dir::{is_plain_file, is_plain_folder, kind, version_text};
use crate::project::workspace::no_records;

const RULES_TEMPLATE: &str =
    include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json");

const SCHEMA_PREVIOUS: &str =
    include_str!("../../../../../plugins/nightshift/lib/rules-schema-previous.txt");

/// The key of the journal that holds an apply's steps until the last one is taken.
const JOURNAL_KEY: &str = "migration-moves";

/// The keys whose earlier paths the layout-4 steps move a whole folder at a time: the waiting
/// plans, each into a folder of its own.
const WHOLE_FOLDER_KEYS: [&str; 1] = ["plans"];

/// Whether anything, even a dangling link, is at `path`.
fn entry(path: &Path) -> bool {
    path.is_named()
}

/// The names in a folder, dot names included, in byte order.
fn ls(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir).map_or_default(|e| {
        e.filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect()
    });
    names.sort_unstable_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
    names
}

/// A `case` pattern with `*` wildcards, the only kind the layout table writes: `*` matches any
/// run of characters, `/` and a leading dot included.
fn glob_match(pattern: &str, name: &str) -> bool {
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = name.strip_prefix(first) else {
        return false;
    };
    let parts: Vec<&str> = parts.collect();
    let Some((last, middle)) = parts.split_last() else {
        return rest.is_empty();
    };
    for part in middle {
        let Some(at) = rest.find(part) else {
            return false;
        };
        rest = &rest[at + part.len()..];
    }
    rest.len() >= last.len() && rest.ends_with(last)
}

/// A migration of one workspace.
struct Plan<'a> {
    site: &'a Site,
    ns: PathBuf,
    rows: Vec<Row>,
    /// Every key that names a file or folder, table order: read once, as the rows never change.
    keys: Vec<String>,
    run: Option<String>,
    several: bool,
    version: String,
    /// The archive folder, once it was asked for.
    archive: OnceLock<String>,
    /// Whether Git shares the archive, so a folder in it is tagged with its shift's identity.
    shared: bool,
    /// Whether the marker names an earlier layout. A clone that pulled a migration is not behind,
    /// though private files of its own are still at the earlier places.
    behind: bool,
}

impl<'a> Plan<'a> {
    fn new(site: &'a Site) -> Self {
        // A list has no earlier path in the files it is split into.
        let mut rows = site.table().rows().to_vec();
        rows.retain(|r| {
            !split::LIST_KEYS.contains(&r.key.as_str()) || r.since <= split::laid_in(&r.key)
        });
        let per_run = site
            .table()
            .path_at(LAYOUT_VERSION, "punch-list")
            .is_some_and(nightshift_domain::layout::is_per_shift);
        let (run, several) = if per_run {
            match run_name(site, &rows) {
                Some(r) => (Some(r), false),
                None => (None, true),
            }
        } else {
            (None, false)
        };
        let keys = resolving_keys(&rows);
        Self {
            site,
            ns: site.state().root().to_path_buf(),
            rows,
            keys,
            run,
            several,
            version: version_text(site).unwrap_or_default(),
            archive: OnceLock::new(),
            shared: false,
            behind: kind(site.workspace()) == StateKind::Legacy,
        }
    }
}

impl Plan<'_> {
    fn abs(&self, rel: &str) -> PathBuf {
        self.ns.join(rel)
    }

    /// Every key that names a file or folder, table order.
    fn keys(&self) -> Vec<String> {
        self.keys.clone()
    }

    /// Every path `key` has had, oldest first.
    fn paths(&self, key: &str) -> Vec<String> {
        self.rows
            .iter()
            .filter(|r| r.key == key)
            .map(|r| r.path.clone())
            .collect()
    }

    /// The field or retired keys, table order.
    fn kind_keys(&self, kind: RowKind) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for r in &self.rows {
            if r.kind == kind && !out.contains(&r.key) {
                out.push(r.key.clone());
            }
        }
        out
    }

    /// The path the moves take `key` to, as the table writes it.
    fn place_of(&self, key: &str) -> Option<&str> {
        self.site.table().path_at(split::laid_in(key), key)
    }

    /// `key`'s current path, the shift this move fills written for its `*`.
    fn cur(&self, key: &str) -> Option<String> {
        let rel = self.place_of(key)?;
        Some(filled(rel, self.run.as_deref().unwrap_or("*")))
    }

    /// A table path as this move sees it: a per-shift file names the shift it goes into and every
    /// shift and agent there is, under the folders of either layout.
    fn concrete(&self, path: &str) -> Vec<String> {
        let Some(rest) = nightshift_domain::layout::shift_tail(path) else {
            return vec![path.to_owned()];
        };
        let mut out: Vec<String> = self.run.iter().map(|run| filled(path, run)).collect();
        for folder in self.shift_folders() {
            let at = under(&folder, rest);
            if !out.contains(&at) {
                out.push(at);
            }
        }
        out
    }

    /// The folder of every live shift, and of every agent in it, in either layout.
    fn shift_folders(&self) -> Vec<String> {
        let mut out = Vec::new();
        for name in self.shift_names() {
            for root in [LAYOUT_3_SHIFTS_FOLDER, SHIFTS_FOLDER] {
                let shift = under(root, &name);
                for agents in [LAYOUT_3_AGENTS_FOLDER, AGENTS_FOLDER] {
                    let agents = under(&shift, agents);
                    out.extend(ls(&self.abs(&agents)).iter().map(|a| under(&agents, a)));
                }
                out.push(shift);
            }
        }
        out.retain(|f| is_plain_folder(&self.abs(f)));
        out
    }

    fn concrete_rows(&self, key: &str) -> Vec<String> {
        self.paths(key)
            .iter()
            .flat_map(|p| self.concrete(p))
            .collect()
    }

    /// Whether `path` is the current path of another key this workspace's version already uses.
    fn claimed(&self, path: &str, key: &str) -> bool {
        let Ok(ver) = self.version.parse::<u32>() else {
            return false;
        };
        self.keys().iter().filter(|o| *o != key).any(|other| {
            if self.cur(other).as_deref() != Some(path) {
                return false;
            }
            self.rows
                .iter()
                .filter(|r| r.key == *other && r.since <= LAYOUT_VERSION)
                .map(|r| r.since)
                .max()
                .is_some_and(|since| ver >= since)
        })
    }
}

/// Every path under `dir`, as `(relative, is_file)`: `.git` entries are left out, and a folder
/// that holds a repository of its own is named but not walked.
pub(crate) fn walk(root: &Path, dir: &Path, visit: &mut dyn FnMut(&str, bool)) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for e in entries.filter_map(Result::ok) {
        let path = e.path();
        if e.file_name() == crate::checkout::git::GIT_FOLDER {
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace(std::path::MAIN_SEPARATOR, "/");
        let Ok(t) = e.file_type() else { continue };
        visit(&rel, t.is_file());
        // A repository of its own, such as a run's worktree, holds that repository's files.
        if t.is_dir() && !crate::checkout::git::holds_repository(&path) {
            walk(root, &path, visit);
        }
    }
}

/// The shift a plan record's last `started` line names, and the revision it started from.
fn record_started(file: &Path) -> Option<(String, String)> {
    let text = fs::read_to_string(file).ok()?;
    let mut found = None;
    for line in text.lines().filter(|l| l.starts_with("- started · ")) {
        let (mut run, mut revision) = (None, None);
        for part in line.split(" · ").skip(1) {
            let part = part.trim_end_matches('\r');
            if let Some(r) = crate::planning::plan_record::shift_named(part) {
                run = Some(r.to_owned());
            } else if let Some(r) = part.strip_prefix("revision ") {
                revision = Some(r.to_owned());
            }
        }
        if let Some(run) = run.filter(|r| !r.is_empty()) {
            found = Some((run, revision.unwrap_or_default()));
        }
    }
    found
}

/// The run folder a live shift moves into: the only run, or the name `runs.layout` gives it.
/// `None` when the shifts folder already holds several shifts.
/// Every key of `rows` that names a file or folder, each once, table order.
fn resolving_keys(rows: &[Row]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for r in rows {
        if r.kind.resolves() && !out.contains(&r.key) {
            out.push(r.key.clone());
        }
    }
    out
}

/// The text the project's own rules file holds at `block.key`, as the owner wrote it, read as
/// plain JSON: the file may still hold the settings of an earlier layout, which the rules reader
/// no longer takes.
pub(crate) fn rules_value(site: &Site, block: &str, key: &str) -> Option<String> {
    let path = site.path("rules").filter(|p| is_plain_file(p))?;
    let doc = crate::rules::rule_change::document(&path).ok()?;
    doc.get(block)?
        .get(key)?
        .as_str()
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
}

impl Plan<'_> {
    /// The value the project's own rules file holds at `block.key`.
    fn rules_value(&self, block: &str, key: &str) -> Option<String> {
        rules_value(self.site, block, key)
    }
}

fn run_name(site: &Site, rows: &[Row]) -> Option<String> {
    let all = shifts(site.state());
    match all.as_slice() {
        [one] => return Some(one.clone()),
        [] => {}
        _ => return None,
    }
    let ns = site.state().root();
    let title = rows
        .iter()
        .filter(|r| r.key == "punch-list" && !r.path.contains('*'))
        .map(|r| ns.join(&r.path))
        .find(|p| is_plain_file(p))
        .and_then(|p| crate::shift::punch_file::read(&p).ok())
        .map_or_default(|t| nightshift_domain::punch::shift_name(&t));
    let id = site
        .path("ended")
        .and_then(|e| crate::record::records::field(&e, "shiftId"))
        .unwrap_or_else(|| "unknown".to_owned());
    let layout = rules_value(site, "runs", "layout")
        .or_else(|| rules_value(site, "shifts", "layout"))
        .filter(|v| matches!(v.as_str(), "date" | "shift" | "name" | "date-name"))
        .unwrap_or_else(|| "name".to_owned());
    Some(nightshift_domain::archive::named_base(
        &layout,
        &crate::system::clock::today(),
        &id,
        &title,
    ))
}

/// What a migration of one workspace does: the records an owner reads, and the steps an apply
/// takes, worked out together so the two never differ.
#[derive(Debug, Clone)]
pub struct Migration {
    pub records: Vec<Record>,
    steps: Steps,
}

impl Migration {
    /// Whether it gives decisions of filed shifts files of their own, which the project's index of
    /// decisions then lists.
    #[must_use]
    pub fn files_decisions(&self) -> bool {
        self.steps.list.iter().any(|step| {
            matches!(
                step,
                Step::Write {
                    holds: Holds::Decision,
                    ..
                }
            )
        })
    }
}

/// The name of every shift marked at work, wherever its layout keeps it; empty for one a layout
/// without shift folders keeps.
#[must_use]
pub fn at_work(site: &Site) -> Vec<String> {
    let p = Plan::new(site);
    let mut names: Vec<String> = p
        .concrete_rows("armed")
        .iter()
        .filter(|marker| p.abs(marker).holds_file())
        .map(|marker| {
            let mut folders = marker.split('/');
            match (folders.next(), folders.next(), folders.next()) {
                (Some(_), Some(name), Some(_)) => name.to_owned(),
                _ => String::new(),
            }
        })
        .collect();
    names.sort();
    names.dedup();
    names
}

/// The plan for `site`'s workspace. `Err` carries the refusal when there is no usable state folder.
///
/// # Errors
/// No state folder, one newer or malformed, or a journal or ignore rules that cannot be read.
pub fn plan(site: &Site) -> Result<Migration, String> {
    let (mut p, mut out) = plan_start(site)?;
    if let Some(steps) = Steps::journaled(&p.abs(&journal_path(site)))? {
        out.push(Record::Note(
            "an earlier apply stopped part way; what is left of it is below".into(),
        ));
        out.extend(steps.remaining(&p.ns));
        if let Some(to) = steps.marker {
            out.push(Record::Marker(p.version.clone(), to.to_string()));
        }
        return Ok(Migration {
            records: out,
            steps,
        });
    }
    p.shared = p.shares_archive()?;
    p.migration(out)
}

/// What every plan starts from: the workspace as it is, its version and what refuses a change now.
///
/// # Errors
/// No state folder, or one newer or malformed.
fn plan_start(site: &Site) -> Result<(Plan<'_>, Vec<Record>), String> {
    let ws = site.workspace();
    match kind(ws) {
        StateKind::Absent => {
            return Err(format!("{} - run Setup first", no_records(ws)));
        }
        k @ (StateKind::Future | StateKind::Malformed) => return Err(refuse_message(k)),
        _ => {}
    }
    let p = Plan::new(site);
    let mut out = vec![Record::State(p.version.clone())];
    p.refusals(&mut out);
    Ok((p, out))
}

/// The plan that makes only the moves of `named`, each a record and the place in a shift's folder
/// somebody found it belongs at, both relative to the state folder. A move that cannot be made
/// refuses them all.
///
/// # Errors
/// As [`plan`].
pub fn plan_named(site: &Site, named: &Moves) -> Result<Migration, String> {
    let (p, mut out) = plan_start(site)?;
    if entry(&p.abs(&journal_path(site))) {
        out.push(Record::Refuse(
            "an earlier apply stopped part way - finish it with ns migrate-state --apply, then name the moves again".into(),
        ));
        return Ok(Migration {
            records: out,
            steps: Steps::default(),
        });
    }
    p.named_moves(named, out)
}

/// The first file or folder of the project's live records still to move in a clone that pulled a
/// migration made in another: its own private files, which Git left at the earlier places. `None`
/// when there is none, or when only files whose place another holds are left.
///
/// # Errors
/// As [`plan`].
pub fn left_behind(site: &Site) -> Result<Option<String>, String> {
    let live = [LAYOUT_3_SHIFTS_FOLDER, LAYOUT_3_RUNTIME_FOLDER];
    let root = site.state().root();
    let one_file = || {
        let folder = root.join(SHIFTS_FOLDER);
        shifts(site.state())
            .iter()
            .any(|name| is_plain_file(&folder.join(name).join(ONE_FILE_LIST)))
    };
    if kind(site.workspace()) != StateKind::Current
        || !(live.iter().any(|d| is_plain_folder(&root.join(d))) || one_file())
    {
        return Ok(None);
    }
    Ok(plan(site)?.records.into_iter().find_map(|r| match r {
        Record::Move(from, _) if live.iter().any(|d| inside_of(&from, d).is_some()) => Some(from),
        // A list of its own that no pull split.
        Record::Split(list, _) if inside_of(&list, SHIFTS_FOLDER).is_some() => Some(list),
        _ => None,
    }))
}

/// What to tell somebody whose project has to be migrated before a shift of it starts: it is on an
/// earlier layout, or this clone pulled a migration and its own private files are still to follow.
/// `None` for a project that is where this version keeps it.
///
/// # Errors
/// As [`plan`].
pub fn due(site: &Site) -> Result<Option<String>, String> {
    if kind(site.workspace()) == StateKind::Legacy {
        let version = crate::project::state_dir::version_text(site).unwrap_or_default();
        return Ok(Some(format!(
            "this project is on layout {version}; move it to layout {LAYOUT_VERSION} with ns migrate-state --apply, then run this again"
        )));
    }
    Ok(left_behind(site)?.map(|place| format!(
        "this clone keeps private files at their earlier places ({place}); join them to the records it pulled with ns migrate-state --apply, then run this again"
    )))
}

/// What to tell somebody who starts a shift while a migration has changes to make that no shift has
/// to wait for: the project is on the current layout, and this version still has records to move or
/// write again. `None` when it has nothing to change.
///
/// # Errors
/// As [`plan`].
pub fn pending(site: &Site) -> Result<Option<String>, String> {
    const COMMAND: &str = "ns migrate-state";
    Ok(offer(&plan(site)?.records, COMMAND, LAYOUT_VERSION).map(|_| format!(
        "some of this project's records are not yet as this version keeps them; while no shift is running, preview the changes with {COMMAND}, then make them with {COMMAND} --apply"
    )))
}

/// Where the journal is kept, relative to the state folder.
fn journal_path(site: &Site) -> String {
    site.table()
        .path_at(LAYOUT_VERSION, JOURNAL_KEY)
        .unwrap_or(".migration-moves")
        .to_owned()
}

impl Plan<'_> {
    /// Every step of this workspace's migration, worked out from the state folder as it is, with
    /// its records after those of `out`.
    fn migration(&self, mut out: Vec<Record>) -> Result<Migration, String> {
        let carry = self.carry();
        let mut whole = self.layout4(&mut out);
        self.settings_only(&mut whole, &mut out);
        let placed = self.waiting_plans(&mut whole, &mut out);
        whole.prunes(&mut out);
        let mut moves = whole.list;
        let first = out.len();
        let mut each = self.moves(&carry, &mut out);
        inner_first(&mut each, &mut out[first..]);
        moves.extend(each);
        if let Some(plugin) = crate::installed::plugin::root() {
            self.catalogs(&plugin, &mut moves, &mut out);
        }
        self.plan_records(&composed(&moves), &placed, &mut out);
        let mut map = composed(&planned_moves(&out));
        map.extend(whole.renamed);
        self.settings(&mut out);
        self.saved_settings(&map, &whole.kept, &mut out);
        self.worker_records(&map, &mut out);
        let mut new = NewFiles::default();
        let edits = self.rewrites((&map, &carry), true, &mut new, &mut out)?;
        let contracts = self.own_words(&map, &mut new.made, &mut out);
        let ignore = self.ignores(&map, &new.made, &mut out)?;
        self.schema(&mut out);
        self.unknowns(&mut out);
        if let Some(log) = self.cur("scheduled-log") {
            if moves.iter().any(|(_, to)| *to == log) {
                out.push(Record::Note("a schedule registered before this move writes its output to the log's earlier place; ns doctor names each one and what to write in it".into()));
            }
        }
        if self
            .cur("receipts-repo")
            .is_some_and(|f| self.abs(&f).holds_folder())
            && !moves.is_empty()
        {
            out.push(Record::Note("the receipts repository shows each move once you commit; runtime/ is left out of it from now on".into()));
        }
        let mut list = steps_of(&out);
        list.extend(edits);
        list.extend(contracts);
        list.extend(ignore);
        let behind = self.behind;
        let marker = behind.then_some(LAYOUT_VERSION);
        let mut hold = self.held();
        if hold.is_some() && list.is_empty() && !behind {
            out.extend(hold.clone().map(Record::Release));
        }
        if hold.is_none() && !list.is_empty() {
            hold = self.hold();
        }
        if behind {
            out.push(Record::Marker(
                self.version.clone(),
                LAYOUT_VERSION.to_string(),
            ));
        }
        Ok(Migration {
            records: out,
            steps: Steps { list, hold, marker },
        })
    }
}

/// The steps that make the moves, writes and settings changes `records` name, in their order: the
/// moves first, then what is written, the folders left empty, and the settings, each file once.
fn steps_of(records: &[Record]) -> Vec<Step> {
    let (mut moves, mut writes, mut prunes, mut schemas) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut settings: Vec<(String, Vec<Setting>)> = Vec::new();
    let mut set =
        |file: &String, change: Setting| match settings.iter_mut().find(|(f, _)| f == file) {
            Some((_, changes)) => changes.push(change),
            None => settings.push((file.clone(), vec![change])),
        };
    for r in records {
        match r {
            Record::Move(from, to) | Record::Sort(from, to) => moves.push(Step::Move {
                from: from.clone(),
                to: to.clone(),
                sort: matches!(r, Record::Sort(..)),
            }),
            Record::Write(file, text) | Record::Decision(file, text) | Record::Snag(file, text) => {
                writes.push(Step::Write {
                    file: file.clone(),
                    text: text.clone(),
                    holds: match r {
                        Record::Decision(..) => Holds::Decision,
                        Record::Snag(..) => Holds::Snag,
                        _ => Holds::Other,
                    },
                });
            }
            Record::Prune(dir) => prunes.push(Step::Prune(dir.clone())),
            Record::Rename(f, old, new) => set(f, Setting::Rename(old.clone(), new.clone())),
            Record::Drop(f, old, new) => set(f, Setting::Drop(old.clone(), new.clone())),
            Record::Retire(f, key) => set(f, Setting::Retire(key.clone())),
            Record::Schema(file, old, new) => schemas.push(Step::Schema {
                file: file.clone(),
                old: old.clone(),
                new: new.clone(),
            }),
            _ => {}
        }
    }
    let settings = settings
        .into_iter()
        .map(|(file, changes)| Step::Settings { file, changes });
    moves
        .into_iter()
        .chain(writes)
        .chain(prunes)
        .chain(settings)
        .chain(schemas)
        .collect()
}

/// Take the steps of a plan [`plan`] made and that holds no refusal or conflict.
///
/// # Errors
/// A move or write failed; whatever finished stands, and running it again completes it.
pub fn apply(site: &Site, migration: &Migration) -> io::Result<()> {
    let root = site.state().root();
    take(site, migration, &Disk::new(root, &journal_path(site)))
}

fn take(site: &Site, migration: &Migration, disk: &Disk<'_>) -> io::Result<()> {
    let marker = site
        .table()
        .path_at(LAYOUT_VERSION, "state-version")
        .ok_or_else(|| io::Error::other("the layout keeps no state-version"))?;
    migration.steps.take(disk, marker)
}

/// A per-shift layout path with its shift's `*` filled with `shift`, in the folder of the layout
/// the row belongs to; any other path as it is.
fn filled(path: &str, shift: &str) -> String {
    match nightshift_domain::layout::shift_tail(path) {
        Some(rest) => {
            let root = &path[..path.len() - rest.len() - "/*/".len()];
            format!("{root}/{shift}/{rest}")
        }
        None => path.to_owned(),
    }
}
