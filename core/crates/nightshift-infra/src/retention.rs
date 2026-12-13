//! History retention on disk: what each category holds and its size, what the owner's policies
//! expire, what stays protected and why, and the one operation that removes approved candidates,
//! exports them to a verified archive, or restores one. Nothing is eligible until the owner sets a
//! limit, nothing is removed while any run is armed, and nothing here runs Git to change anything:
//! a removal is local, and Git history and other clones keep what they hold.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use nightshift_domain::attestation::{ACTION_TARGET, DISPUTE};
use nightshift_domain::events::Kind as EventKind;
use nightshift_domain::layout::{
    runs, HISTORY_INDEX_FILE, HISTORY_SUBJECTS_FOLDER, LAYOUT_VERSION, LEGACY_HISTORY_INDEX_FILE,
    STATE_FOLDER,
};
use nightshift_domain::lifecycle::{Lifecycle, Writer};
use nightshift_domain::punch::count_boxes;
use nightshift_domain::retention::{
    self as rules, Category, Item, LogLine, Logged, Policy, BLOCK_KEYS, DAY_SETTINGS, LOG_FILE,
    LOG_HEADING, MANIFEST_FILE,
};
use nightshift_domain::rules::{Kind, Row};
use serde_json::Value;

use crate::lock::PidLock;
use crate::site::Site;
use crate::state_dir::{is_plain_file, is_plain_folder};

const DAY_SECONDS: i64 = 86_400;
/// The file inside an export that names each item it holds: its path, category and fingerprint.
const ITEMS_FILE: &str = "ITEMS.tsv";

/// The session override of one day setting.
fn env_of(setting: &str) -> &'static str {
    if setting == "runtimeLogDays" {
        "NIGHTSHIFT_RETENTION_RUNTIME_LOG_DAYS"
    } else {
        "NIGHTSHIFT_RETENTION_ARCHIVE_DAYS"
    }
}

/// The retention settings in force, and what could not be read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settings {
    pub runtime_log_days: u64,
    pub archive_days: u64,
    /// Every policy, the two day settings first.
    pub policies: Vec<Policy>,
    pub exclude: Vec<String>,
    pub pin: Vec<String>,
    /// Each setting not applied, saying what retention does instead.
    pub problems: Vec<String>,
    /// The rules file is there and cannot be read: nothing is removed until it reads.
    pub unreadable: bool,
}

fn whole(text: &str) -> Option<u64> {
    (!text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

/// The retention block of `site`'s rules, with the session's overrides of the day settings.
#[must_use]
pub fn settings(site: &Site) -> Settings {
    let mut s = Settings::default();
    let rows = retention_rows(site, &mut s);
    let block: Vec<&Row> = rows.iter().filter(|r| r.p1 == "retention").collect();
    for r in block.iter().filter(|r| !r.p2.is_empty() && r.p3.is_empty()) {
        if !BLOCK_KEYS.contains(&r.p2.as_str()) {
            s.problems.push(format!(
                "retention.{} is not a retention setting; it is ignored",
                r.p2
            ));
        }
    }
    for (name, category) in DAY_SETTINGS {
        let days = day_setting(&block, name, &mut s.problems);
        if name == "runtimeLogDays" {
            s.runtime_log_days = days;
        } else {
            s.archive_days = days;
        }
        s.policies.push(Policy::day_setting(name, category, days));
    }
    if let Some(r) = block.iter().find(|r| r.p2 == "policies" && r.p3.is_empty()) {
        add_policies(r, &mut s);
    }
    s.exclude = block_list(&block, "exclude");
    s.pin = block_list(&block, "pin");
    s
}

/// The rows of `site`'s rules; none, with retention marked unreadable, when they cannot be read.
fn retention_rows(site: &Site, s: &mut Settings) -> Vec<Row> {
    let Some(p) = site.path("rules").filter(|p| p.is_file()) else {
        return Vec::new();
    };
    crate::rules_loader::ingest(&p).unwrap_or_else(|why| {
        s.unreadable = true;
        s.problems.push(format!(
            "{} cannot be read ({why}); retention keeps everything until it reads",
            site.name("rules")
        ));
        Vec::new()
    })
}

/// The days the setting `name` keeps: its environment variable, else the retention block's
/// value, else 0. A value that is not a whole number keeps everything and is told.
fn day_setting(block: &[&Row], name: &str, problems: &mut Vec<String>) -> u64 {
    let env = env_of(name);
    if let Some(v) = std::env::var(env).ok().filter(|v| !v.is_empty()) {
        return whole(&v).unwrap_or_else(|| {
            problems.push(format!(
                "{env} is {v:?}, not a whole number of days; {name} keeps everything"
            ));
            0
        });
    }
    let Some(r) = block.iter().find(|r| r.p2 == name && r.p3.is_empty()) else {
        return 0;
    };
    whole(&r.value)
        .filter(|_| r.kind == Kind::Number)
        .unwrap_or_else(|| {
            problems.push(format!(
                "retention.{name} is {}, not a whole number of days; it keeps everything",
                r.value
            ));
            0
        })
}

/// The policies the retention block's `policies` row lists, with any problem in them.
fn add_policies(r: &Row, s: &mut Settings) {
    if r.kind != Kind::Json {
        s.problems
            .push("retention.policies is not a list of policies; no policy applies".into());
        return;
    }
    let (more, problems) = rules::read_policies(&r.value);
    s.policies.extend(more);
    s.problems.extend(problems);
}

/// The entries of the retention block's list `key`.
fn block_list(block: &[&Row], key: &str) -> Vec<String> {
    block
        .iter()
        .filter(|r| r.p2 == key && !r.p3.is_empty())
        .map(|r| crate::rules_loader::json_text(&r.value))
        .collect()
}

/// The run that is armed, `workspace` for a single-shift layout, `None` when nothing is.
#[must_use]
pub fn armed_run(site: &Site) -> Option<String> {
    let rel = site.table().path_at(
        nightshift_domain::layout::layout_version(site.state()),
        "armed",
    )?;
    let ns = site.state().root();
    if let Some(rest) = rel.strip_prefix("runs/*/") {
        return runs(site.state()).into_iter().find(|r| {
            nightshift_domain::layout::run_dir(site.state(), r)
                .is_some_and(|d| ns.join(d).join(rest).is_file())
        });
    }
    ns.join(rel).is_file().then(|| "workspace".to_owned())
}

/// Whether a filed folder still holds work: an armed marker, or, when no shift claimed it, an
/// open box in its punch list or shipped list.
#[must_use]
pub fn has_open_work(dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    if fs::symlink_metadata(dir.join(".shift-armed")).is_ok() {
        return true;
    }
    if is_plain_file(&dir.join(".shift-id")) {
        return false;
    }
    ["punch-list.md", "shipped.md"].iter().any(|name| {
        let f = dir.join(name);
        is_plain_file(&f) && fs::read_to_string(&f).is_ok_and(|t| count_boxes(&t, ' ') > 0)
    })
}

/// Whether a filed shift folder still holds work: at its top as an older layout filed it, or in
/// a run filed inside it, an armed marker or, when no shift claimed it, an open box in a punch list.
fn shift_open_work(site: &Site, dir: &Path) -> bool {
    if has_open_work(dir) || !filed_paths(site, dir, "armed").is_empty() {
        return true;
    }
    !is_plain_file(&dir.join(".shift-id"))
        && filed_paths(site, dir, "punch-list").iter().any(|f| {
            is_plain_file(f) && fs::read_to_string(f).is_ok_and(|t| count_boxes(&t, ' ') > 0)
        })
}

/// Whether a name under the archive root is one a shift is filed as: a date, a date with a shift
/// number, a name a layout gives it, or any folder a shift claimed.
fn filed_name(dir: &Path, name: &str) -> bool {
    let date = |s: &str| {
        let b = s.as_bytes();
        b.len() == 10
            && b.iter().enumerate().all(|(i, c)| {
                if i == 4 || i == 7 {
                    *c == b'-'
                } else {
                    c.is_ascii_digit()
                }
            })
    };
    if date(name) {
        return true;
    }
    if name.len() > 17 && date(&name[..10]) {
        if let Some(n) = name[10..].strip_prefix("-shift-") {
            return n.starts_with(|c: char| ('1'..='9').contains(&c))
                && n.bytes().all(|b| b.is_ascii_digit());
        }
    }
    is_plain_file(&dir.join(".shift-id"))
}

/// Where an item's age was read from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgeFrom {
    /// Its shift's recorded end.
    Ended,
    /// The date its folder is named for.
    Name,
    /// Its last change on disk.
    Modified,
}

impl AgeFrom {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Ended => "ended",
            Self::Name => "name",
            Self::Modified => "modified",
        }
    }

    #[must_use]
    pub fn said(self) -> &'static str {
        match self {
            Self::Ended => "from the shift's recorded end",
            Self::Name => "from the date the folder is named for",
            Self::Modified => "from its last change",
        }
    }
}

/// One item a category holds, as found on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unit {
    /// Its path under the state folder, `/`-separated.
    pub rel: String,
    pub path: PathBuf,
    pub category: Category,
    pub bytes: u64,
    /// Each plain file in it: its path under the state folder, size and modification time.
    pub files: Vec<(String, u64, u128)>,
    /// Links inside it, which nothing here follows or exports.
    pub links: Vec<String>,
    pub age: Option<(u64, AgeFrom)>,
    pub fingerprint: String,
    /// The filed shift it is part of; `None` for a filed shift and for an item outside one.
    pub shift: Option<String>,
}

impl Unit {
    /// Whether `rel` is this item or inside it.
    #[must_use]
    pub fn holds(&self, rel: &str) -> bool {
        inside(&self.rel, rel)
    }
}

/// Whether `rel` is `outer` or inside it.
fn inside(outer: &str, rel: &str) -> bool {
    rel == outer
        || rel
            .strip_prefix(outer)
            .is_some_and(|rest| rest.starts_with('/'))
}

fn rel_of(ns: &Path, path: &Path) -> Option<String> {
    let rel = path.strip_prefix(ns).ok()?;
    let parts: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    (!parts.is_empty()).then(|| parts.join("/"))
}

fn modified_nanos(meta: &fs::Metadata) -> u128 {
    meta.modified()
        .ok()
        .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos())
}

/// Whether a walk goes into a folder that holds a repository of its own, such as a run's worktree.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Nested {
    /// Into it: what it holds counts, as a worktree's size does.
    Walked,
    /// Past it: its files are that repository's, not records of the state folder.
    Skipped,
}

/// Every plain file and link under `path`, without following a link.
fn walk(ns: &Path, path: &Path, files: &mut Vec<(String, u64, u128)>, links: &mut Vec<String>) {
    walk_with(ns, path, Nested::Walked, files, links);
}

/// Every plain file and link under `path`, without following a link; `nested` says whether a
/// folder below `path` that holds a repository of its own is walked.
fn walk_with(
    ns: &Path,
    path: &Path,
    nested: Nested,
    files: &mut Vec<(String, u64, u128)>,
    links: &mut Vec<String>,
) {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return;
    };
    let rel = rel_of(ns, path).unwrap_or_default();
    if meta.file_type().is_symlink() {
        links.push(rel);
    } else if meta.is_file() {
        files.push((rel, meta.len(), modified_nanos(&meta)));
    } else if meta.is_dir() {
        let mut entries: Vec<PathBuf> = fs::read_dir(path)
            .map_or_default(|e| e.filter_map(Result::ok).map(|e| e.path()).collect());
        entries.sort();
        for entry in entries {
            let own_repository = entry.is_dir() && crate::git::holds_repository(&entry);
            if nested == Nested::Skipped && own_repository {
                continue;
            }
            walk_with(ns, &entry, nested, files, links);
        }
    }
}

fn age_from_epoch(then: i64) -> u64 {
    u64::try_from((crate::clock::epoch_now() - then).max(0) / DAY_SECONDS).unwrap_or(0)
}

fn mtime_age(path: &Path) -> Option<u64> {
    let secs = fs::symlink_metadata(path)
        .ok()?
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    Some(age_from_epoch(i64::try_from(secs).ok()?))
}

fn measure(
    ns: &Path,
    path: PathBuf,
    category: Category,
    age: Option<(u64, AgeFrom)>,
    shift: Option<String>,
) -> Option<Unit> {
    let rel = rel_of(ns, &path)?;
    let (mut files, mut links) = (Vec::new(), Vec::new());
    walk(ns, &path, &mut files, &mut links);
    let age = age.or_else(|| mtime_age(&path).map(|d| (d, AgeFrom::Modified)));
    Some(Unit {
        bytes: files.iter().map(|f| f.1).sum(),
        fingerprint: rules::fingerprint(&files),
        rel,
        path,
        category,
        files,
        links,
        age,
        shift,
    })
}

/// Where a key resolves inside a filed shift folder, laid out like the live site: the newest row
/// of the layout that names a present path there, a run's `*` filled with each filed run.
fn filed_paths(site: &Site, dir: &Path, key: &str) -> Vec<PathBuf> {
    let mut rows: Vec<&nightshift_domain::layout::Row> = site
        .table()
        .rows()
        .iter()
        .filter(|r| r.key == key && r.kind.resolves())
        .collect();
    rows.sort_by_key(|r| std::cmp::Reverse(r.since));
    let run_names = |folder: &Path| -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(folder).map_or_default(|e| {
            e.filter_map(Result::ok)
                .filter(|e| is_plain_folder(&e.path()))
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        });
        names.sort();
        names
    };
    for row in rows {
        let found: Vec<PathBuf> = if let Some(rest) = row.path.strip_prefix("runs/*/") {
            if rest.contains('*') {
                continue;
            }
            let runs_folder = site
                .table()
                .path_at(LAYOUT_VERSION, "runs")
                .unwrap_or("runs");
            run_names(&dir.join(runs_folder))
                .into_iter()
                .map(|run| dir.join(runs_folder).join(run).join(rest))
                .filter(|p| fs::symlink_metadata(p).is_ok())
                .collect()
        } else if row.path.contains('*') {
            continue;
        } else {
            Some(dir.join(&row.path))
                .filter(|p| fs::symlink_metadata(p).is_ok())
                .into_iter()
                .collect()
        };
        if !found.is_empty() {
            return found;
        }
    }
    Vec::new()
}

/// The age of a filed shift: its shift's recorded end, else the date its folder is named for, else
/// its last change.
fn shift_age(site: &Site, dir: &Path, name: &str) -> Option<(u64, AgeFrom)> {
    let ended = filed_paths(site, dir, "ended")
        .iter()
        .filter(|p| is_plain_file(p))
        .filter_map(|p| fs::read_to_string(p).ok())
        .filter_map(|t| {
            t.lines()
                .find_map(|l| l.strip_prefix("endedAt="))
                .and_then(|v| v.trim().parse::<i64>().ok())
        })
        .max();
    if let Some(at) = ended {
        return Some((age_from_epoch(at), AgeFrom::Ended));
    }
    nightshift_domain::run_records::archive_date(name)
        .and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .and_then(|d| d.and_local_timezone(chrono::Local).earliest())
        .map(|d| (age_from_epoch(d.timestamp()), AgeFrom::Name))
}

/// Whether a file name ends with the extension `ext`, in any case.
fn has_extension(name: &str, ext: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|x| x.eq_ignore_ascii_case(ext))
}

/// The file names of records that are indexes of others: every derived key's file, and the
/// history index. A link from one is listed, but never keeps what it points to.
fn index_names(site: &Site) -> BTreeSet<String> {
    let mut out: BTreeSet<String> = [HISTORY_INDEX_FILE, LEGACY_HISTORY_INDEX_FILE, LOG_FILE]
        .map(str::to_owned)
        .into();
    let Ok(classes) = crate::lifecycle_table() else {
        return out;
    };
    for row in site.table().rows() {
        if row.kind == nightshift_domain::layout::RowKind::File
            && classes
                .get(&row.key)
                .is_some_and(|c| c.lifecycle == Lifecycle::Derived)
        {
            if let Some(name) = row.path.rsplit('/').next() {
                out.insert(name.to_owned());
            }
        }
    }
    out
}

/// What the archive root and the categories hold.
struct Found {
    units: Vec<Unit>,
    skipped: Vec<(String, String)>,
    /// The archive root under the state folder, when it resolves.
    archive: Option<String>,
}

/// The runtime logs: historical files the host writes that the newest layout keeps outside any run.
fn runtime_logs(site: &Site, out: &mut Vec<Unit>) {
    let ns = site.state().root();
    let Ok(classes) = crate::lifecycle_table() else {
        return;
    };
    for class in classes.values() {
        let shared = site
            .table()
            .path_at(LAYOUT_VERSION, &class.key)
            .is_some_and(|p| !p.starts_with("runs/"));
        if class.lifecycle != Lifecycle::Historical || class.writer != Writer::Host || !shared {
            continue;
        }
        let Some(rel) = site.layout().relative(&class.key, "") else {
            continue;
        };
        let path = ns.join(&rel);
        if is_plain_file(&path) {
            out.extend(measure(ns, path, Category::RuntimeLogs, None, None));
        }
    }
}

fn find(site: &Site) -> Found {
    let ns = site.state().root();
    let mut found = Found {
        units: Vec::new(),
        skipped: Vec::new(),
        archive: None,
    };
    runtime_logs(site, &mut found.units);
    let Some(root) = crate::archive::root(site) else {
        return found;
    };
    found.archive = rel_of(ns, &root);
    if !is_plain_folder(&root) {
        return found;
    }
    let indexes = index_names(site);
    let mut names: Vec<String> = fs::read_dir(&root).map_or_default(|e| {
        e.filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| !n.starts_with('.'))
            .collect()
    });
    names.sort_unstable_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
    for name in names {
        let dir = root.join(&name);
        let rel = rel_of(ns, &dir).unwrap_or_default();
        if name.chars().any(char::is_control) {
            found
                .skipped
                .push((rel, "its name holds a control character".into()));
            continue;
        }
        let meta = fs::symlink_metadata(&dir);
        if meta.as_ref().is_ok_and(|m| m.file_type().is_symlink()) {
            found
                .skipped
                .push((rel, "a link: retention never follows one".into()));
            continue;
        }
        if !is_plain_folder(&dir) {
            if !indexes.contains(&name) {
                found.skipped.push((
                    rel,
                    "a file, not a filed shift: retention leaves it to the owner".into(),
                ));
            }
            continue;
        }
        if name == HISTORY_SUBJECTS_FOLDER {
            history_detail(ns, &dir, &mut found.units);
            continue;
        }
        if !filed_name(&dir, &name) {
            found.skipped.push((
                rel,
                "its name is not one a shift is filed as, and no shift claimed it".into(),
            ));
            continue;
        }
        let age = shift_age(site, &dir, &name);
        let Some(shift) = measure(ns, dir.clone(), Category::FiledShifts, age, None) else {
            continue;
        };
        let parts = parts_of(site, &dir, &shift, &indexes);
        found.units.push(shift);
        found.units.extend(parts);
    }
    found
}

fn history_detail(ns: &Path, dir: &Path, out: &mut Vec<Unit>) {
    let mut entries: Vec<PathBuf> =
        fs::read_dir(dir).map_or_default(|e| e.filter_map(Result::ok).map(|e| e.path()).collect());
    entries.sort();
    for path in entries.into_iter().filter(|p| is_plain_file(p)) {
        out.extend(measure(ns, path, Category::HistoryDetail, None, None));
    }
}

/// The evidence and receipts inside one filed shift, each its own item, as old as the shift.
fn parts_of(site: &Site, dir: &Path, shift: &Unit, indexes: &BTreeSet<String>) -> Vec<Unit> {
    let ns = site.state().root();
    let mut found: Vec<(PathBuf, Category)> = Vec::new();
    for folder in filed_paths(site, dir, "receipts")
        .into_iter()
        .filter(|f| is_plain_folder(f))
    {
        found.extend(
            sorted_entries(&folder)
                .into_iter()
                .filter_map(|path| receipt_part(&path, indexes).map(|c| (path, c))),
        );
    }
    for folder in filed_paths(site, dir, "evidence")
        .into_iter()
        .filter(|f| is_plain_folder(f))
    {
        found.extend(
            sorted_entries(&folder)
                .into_iter()
                .filter(|path| {
                    !path
                        .file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with('.'))
                })
                .map(|path| (path, Category::Evidence)),
        );
    }
    let mut out: Vec<Unit> = Vec::new();
    for (path, category) in found {
        if out.iter().any(|u| u.path == path) {
            continue;
        }
        out.extend(measure(
            ns,
            path,
            category,
            shift.age,
            Some(shift.rel.clone()),
        ));
    }
    out
}

/// The entries of `folder`, in path order.
fn sorted_entries(folder: &Path) -> Vec<PathBuf> {
    let mut e: Vec<PathBuf> = fs::read_dir(folder)
        .map_or_default(|e| e.filter_map(Result::ok).map(|e| e.path()).collect());
    e.sort();
    e
}

/// What an entry of a filed receipts folder is: an item's evidence, filed beside its receipt, or
/// a receipt; `None` for a hidden name, an index or anything else.
fn receipt_part(path: &Path, indexes: &BTreeSet<String>) -> Option<Category> {
    let name = path
        .file_name()
        .map_or_default(|n| n.to_string_lossy().into_owned());
    if name.starts_with('.') || indexes.contains(&name) {
        return None;
    }
    if is_plain_folder(path) {
        Some(Category::Evidence)
    } else {
        (is_plain_file(path) && has_extension(&name, "md")).then_some(Category::Receipts)
    }
}

/// Every link between records under the state folder, every attributed action in its event
/// streams, and the items each item id is marked in.
#[derive(Default)]
struct Records {
    /// `(from, to)`, both under the state folder; `from` an index when its name is one.
    links: Vec<(String, String, bool)>,
    actions: Vec<Action>,
    /// An item id to the records that mark it.
    marks: BTreeMap<String, Vec<String>>,
}

/// One attributed action, as its event stream holds it.
#[derive(Debug, Clone)]
struct Action {
    stream: String,
    id: String,
    verb: String,
    targets: Vec<String>,
    signed: bool,
}

/// `rel`'s folder joined with `target`, climbing `..`; `None` when it climbs out of the state folder.
fn resolve(from: &str, target: &str) -> Option<String> {
    let mut parts: Vec<&str> = from.split('/').collect();
    parts.pop();
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            p => parts.push(p),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

fn records(site: &Site, indexes: &BTreeSet<String>) -> Records {
    let ns = site.state().root();
    let events_folder = site
        .table()
        .path_at(LAYOUT_VERSION, "events")
        .and_then(|p| p.rsplit('/').next())
        .unwrap_or_default()
        .to_owned();
    let mark = regex::Regex::new(r"<!-- id: ([^ ]+) -->").expect("compiles");
    let mut out = Records::default();
    let (mut files, mut links) = (Vec::new(), Vec::new());
    walk_with(ns, ns, Nested::Skipped, &mut files, &mut links);
    let repo = site
        .layout()
        .relative("receipts-repo", "")
        .unwrap_or_default();
    for (rel, _, _) in files {
        if !repo.is_empty() && inside(&repo, &rel) {
            continue;
        }
        let name = rel.rsplit('/').next().unwrap_or_default();
        if has_extension(name, "md") {
            if let Ok(text) = fs::read_to_string(ns.join(&rel)) {
                read_record(&rel, &text, (indexes.contains(name), &mark), &mut out);
            }
        } else if has_extension(name, "jsonl")
            && rel.rsplit('/').nth(1) == Some(events_folder.as_str())
        {
            stream_actions(&ns.join(&rel), &rel, &mut out.actions);
        }
    }
    out
}

/// The links of the Markdown record at `rel` and the item ids it marks, into `out`; `index` says
/// whether its name is an index's.
fn read_record(rel: &str, text: &str, (index, mark): (bool, &regex::Regex), out: &mut Records) {
    for target in nightshift_domain::archive::relative_links(text) {
        if let Some(to) = resolve(rel, target) {
            out.links.push((rel.to_owned(), to, index));
        }
    }
    for id in mark.captures_iter(text).filter_map(|c| c.get(1)) {
        out.marks
            .entry(id.as_str().to_owned())
            .or_default()
            .push(rel.to_owned());
    }
}

/// The attributed actions of one event stream: lines of kind `action` whose data holds a payload.
fn stream_actions(path: &Path, rel: &str, out: &mut Vec<Action>) {
    let Ok(text) = fs::read_to_string(path) else {
        return;
    };
    for line in text.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if v.get("kind").and_then(Value::as_str) != Some(EventKind::Action.word()) {
            continue;
        }
        let payload = &v["data"]["payload"];
        let text_of = |f: &str| {
            payload
                .get(f)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned()
        };
        out.push(Action {
            stream: rel.to_owned(),
            id: text_of("actionId"),
            verb: text_of("action"),
            targets: payload["targets"].as_array().map_or_default(|t| {
                t.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            }),
            signed: v["data"]["signature"]
                .as_str()
                .is_some_and(|s| !s.is_empty()),
        });
    }
}

/// The records under the state folder a target names; empty when it names none there.
fn target_records(target: &str, records: &Records) -> Vec<String> {
    let Some((kind, id)) = target.split_once(':') else {
        return Vec::new();
    };
    match kind {
        "file" => id
            .strip_prefix(&format!("{STATE_FOLDER}/"))
            .map_or_default(|r| vec![r.to_owned()]),
        "item" => records.marks.get(id).cloned().unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// Why retention keeps an item a policy would expire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    Active,
    Referenced,
    Disputed,
    RecoveryCritical,
    Signed,
    Pinned,
}

impl Why {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Referenced => "referenced",
            Self::Disputed => "disputed",
            Self::RecoveryCritical => "recoveryCritical",
            Self::Signed => "signed",
            Self::Pinned => "pinned",
        }
    }
}

/// How one item stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standing {
    /// No policy expires it.
    Kept,
    /// An exclusion keeps it out of every policy.
    Excluded(String),
    /// A policy expires it.
    Candidate {
        rules: Vec<String>,
        reasons: Vec<String>,
    },
    /// A policy expires it, and retention keeps it.
    Protected {
        why: Why,
        detail: String,
        rules: Vec<String>,
    },
    /// It is inside a filed shift that is a candidate, and goes with it.
    GoesWith(String),
}

/// One item as retention judged it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Judged {
    pub unit: Unit,
    pub standing: Standing,
    /// The records that link to it, from outside it.
    pub dependencies: Vec<String>,
}

/// A repository that holds part of the state folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repo {
    /// Which repository it is, as a person reads it.
    pub name: &'static str,
    pub remote: bool,
    /// The files it tracks, under the state folder.
    pub files: BTreeSet<String>,
}

/// What Git tracks of the state folder: the receipts repository inside it, and the project's own.
fn repositories(site: &Site, problems: &mut Vec<String>) -> Vec<Repo> {
    let ns = site.state().root();
    let mut out = Vec::new();
    let mut ask = |name: &'static str, root: &Path, pathspec: &str, prefix: &str| {
        let listed = crate::git::read(root, &["ls-files", "-z", "--", pathspec], usize::MAX);
        let text = match listed {
            Ok((t, _)) => t,
            Err(e) => {
                problems.push(format!(
                    "what {name} tracks could not be read ({e}); each candidate reads as untracked there"
                ));
                return;
            }
        };
        let files: BTreeSet<String> = text
            .split('\0')
            .filter_map(|f| f.strip_prefix(prefix))
            .filter(|f| !f.is_empty())
            .map(str::to_owned)
            .collect();
        let remote = crate::git::read(root, &["remote"], usize::MAX)
            .is_ok_and(|(t, _)| !t.trim().is_empty());
        out.push(Repo {
            name,
            remote,
            files,
        });
    };
    if site
        .path("receipts-repo")
        .is_some_and(|p| fs::symlink_metadata(p).is_ok())
    {
        ask("the receipts repository", ns, ".", "");
    }
    if let Some(top) = crate::git::toplevel(site.workspace()) {
        let canon_ns = fs::canonicalize(ns).unwrap_or_else(|_| ns.to_path_buf());
        let canon_top = fs::canonicalize(&top).unwrap_or(top);
        if let Ok(rel) = canon_ns.strip_prefix(&canon_top) {
            let spec = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            if !spec.is_empty() {
                let prefix = format!("{spec}/");
                ask("the project repository", &canon_top, &spec, &prefix);
            }
        }
    }
    out
}

/// A dangling link in a kept record: its target is gone, by retention or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Missing {
    pub from: String,
    pub to: String,
    /// When retention expired it; `None` when it never did, so the evidence is missing.
    pub expired_on: Option<String>,
}

/// An export that holds an item as it is now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    pub archive: String,
}

/// Everything a preview shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    pub settings: Settings,
    pub armed: Option<String>,
    pub archive: Option<String>,
    pub judged: Vec<Judged>,
    pub skipped: Vec<(String, String)>,
    pub missing: Vec<Missing>,
    pub repos: Vec<Repo>,
    /// The export holding each item, by path and fingerprint.
    pub exports: BTreeMap<(String, String), Held>,
}

impl Preview {
    /// The candidates, in path order.
    pub fn candidates(&self) -> impl Iterator<Item = &Judged> {
        self.judged
            .iter()
            .filter(|j| matches!(j.standing, Standing::Candidate { .. }))
    }

    /// The items an exclusion keeps out, each named once: a part of an excluded shift is not
    /// named again.
    pub fn excluded(&self) -> impl Iterator<Item = (&Judged, &str)> {
        self.judged.iter().filter_map(|j| match &j.standing {
            Standing::Excluded(p) => {
                let shift_out = j.unit.shift.as_ref().is_some_and(|s| {
                    self.judged
                        .iter()
                        .any(|o| o.unit.rel == *s && matches!(o.standing, Standing::Excluded(_)))
                });
                (!shift_out).then_some((j, p.as_str()))
            }
            _ => None,
        })
    }

    /// The repositories that track any of `unit`.
    #[must_use]
    pub fn tracked_in(&self, unit: &Unit) -> Vec<&Repo> {
        self.repos
            .iter()
            .filter(|r| {
                r.files.contains(&unit.rel)
                    || r.files
                        .range(format!("{}/", unit.rel)..)
                        .next()
                        .is_some_and(|f| unit.holds(f))
            })
            .collect()
    }

    /// What removing `unit` means for other clones, in words a person reads.
    #[must_use]
    pub fn collaborators(&self, unit: &Unit) -> String {
        let repos = self.tracked_in(unit);
        if repos.is_empty() {
            return "not tracked in Git: no other clone has it, and this copy is the only one unless it was exported".into();
        }
        repos
            .iter()
            .map(|r| {
                if r.remote {
                    format!("tracked in {}, which has a remote: removing it here leaves it in Git history and in every clone that has it, until a commit of the removal, which Nightshift never makes, is pulled", r.name)
                } else {
                    format!("tracked in {}: removing it here leaves it in Git history; Nightshift never runs git rm or rewrites history", r.name)
                }
            })
            .collect::<Vec<_>>()
            .join("; ")
    }

    /// The verified export that holds `unit` as it is now.
    #[must_use]
    pub fn export_of(&self, unit: &Unit) -> Option<&Held> {
        self.exports
            .get(&(unit.rel.clone(), unit.fingerprint.clone()))
    }
}

fn log_path(site: &Site, archive: Option<&str>) -> Option<PathBuf> {
    archive.map(|a| site.state().root().join(a).join(LOG_FILE))
}

fn read_log(site: &Site, archive: Option<&str>) -> Vec<LogLine> {
    log_path(site, archive)
        .filter(|p| is_plain_file(p))
        .and_then(|p| fs::read_to_string(p).ok())
        .map_or_default(|t| rules::read_log(&t))
}

/// The first of `patterns` that names `u` or a file inside it.
fn matching(patterns: &[String], u: &Unit) -> Option<String> {
    patterns
        .iter()
        .find(|p| rules::names(p, &u.rel) || u.files.iter().any(|f| rules::names(p, &f.0)))
        .cloned()
}

/// What the policies expire of the items no exclusion keeps out.
fn expiries(
    settings: &Settings,
    units: &[Unit],
    excluded: &[Option<String>],
) -> Vec<Option<rules::Expiry>> {
    let open: Vec<usize> = (0..units.len())
        .filter(|&i| excluded[i].is_none())
        .collect();
    let items: Vec<Item<'_>> = open
        .iter()
        .map(|&i| Item {
            rel: &units[i].rel,
            category: units[i].category,
            bytes: units[i].bytes,
            age_days: units[i].age.map(|a| a.0),
        })
        .collect();
    let mut expiry: Vec<Option<rules::Expiry>> = vec![None; units.len()];
    for (k, e) in rules::expire(&items, &settings.policies)
        .into_iter()
        .enumerate()
    {
        expiry[open[k]] = e;
    }
    expiry
}

/// The filed folders a live shift files into, each with the run it belongs to.
fn live_folders(site: &Site) -> Vec<(String, String)> {
    let ns = site.state().root();
    let mut out: Vec<(String, String)> = runs(site.state())
        .into_iter()
        .filter_map(|run| {
            let id = crate::work_target::policy_shift_id(&site.for_run(&run))?;
            let folder = crate::archive::folder_of(site, &id)?;
            Some((rel_of(ns, &folder)?, run))
        })
        .collect();
    if !site.keeps_runs() {
        out.extend(
            crate::work_target::policy_shift_id(site)
                .and_then(|id| crate::archive::folder_of(site, &id))
                .and_then(|f| rel_of(ns, &f))
                .map(|f| (f, "the workspace".to_owned())),
        );
    }
    out
}

/// What keeps each item whatever the policies say: open work, a live shift, an interrupted
/// archive, the key roster, a pin. A part of a filed shift that is active or needed for recovery
/// is so with it.
fn fixed_protections(
    site: &Site,
    settings: &Settings,
    units: &[Unit],
) -> Vec<Option<(Why, String)>> {
    let journals = crate::archive_journal::all(site);
    let live = live_folders(site);
    let roster = site
        .path("roster")
        .and_then(|p| rel_of(site.state().root(), &p));
    let fixed = |u: &Unit| -> Option<(Why, String)> {
        if u.category == Category::FiledShifts && shift_open_work(site, &u.path) {
            return Some((Why::Active, "it holds open work".into()));
        }
        if let Some((_, run)) = live.iter().find(|(f, _)| *f == u.rel) {
            return Some((
                Why::Active,
                format!("the shift of {run} is still live and files into it"),
            ));
        }
        if let Some(j) = journals
            .iter()
            .find(|j| !j.dest.is_empty() && (u.holds(&j.dest) || inside(&j.dest, &u.rel)))
        {
            return Some((
                Why::RecoveryCritical,
                format!(
                    "an archive of {} into it was started and did not finish; ns repair archive needs it",
                    if j.run.is_empty() { "the shift" } else { &j.run }
                ),
            ));
        }
        if roster
            .as_deref()
            .is_some_and(|r| u.holds(r) || inside(&u.rel, r))
        {
            return Some((Why::Signed, "it holds the key roster".into()));
        }
        matching(&settings.pin, u).map(|p| (Why::Pinned, format!("the pin {p} keeps it")))
    };
    let mut protected: Vec<Option<(Why, String)>> = units.iter().map(fixed).collect();
    for i in 0..units.len() {
        let Some(shift) = &units[i].shift else {
            continue;
        };
        let held = units
            .iter()
            .position(|u| u.rel == *shift)
            .and_then(|s| protected[s].clone())
            .filter(|(w, _)| matches!(w, Why::Active | Why::RecoveryCritical));
        if let Some((why, detail)) = held {
            protected[i].get_or_insert((why, format!("its filed shift {shift}: {detail}")));
        }
    }
    protected
}

/// Why a kept record still needs `u`, with everything `gone` names going: a link from a kept
/// record, a signed action that verifies only with it, a dispute.
fn needed(
    u: &Unit,
    recs: &Records,
    disputed: &BTreeSet<String>,
    gone: &dyn Fn(&str) -> bool,
) -> Option<(Why, String)> {
    if let Some((from, _, _)) = recs
        .links
        .iter()
        .find(|(from, to, index)| !index && u.holds(to) && !u.holds(from) && !gone(from))
    {
        return Some((
            Why::Referenced,
            format!("the kept record {from} links to it"),
        ));
    }
    recs.actions.iter().find_map(|a| {
        let records: Vec<String> = a
            .targets
            .iter()
            .flat_map(|t| target_records(t, recs))
            .collect();
        dispute_need(u, a, (recs, disputed), &records, gone)
            .or_else(|| signed_need(u, a, &records, gone))
    })
}

/// Why a dispute keeps `u`: it holds a disputed action, or the dispute of a kept action, or a
/// record a kept disputed action names. `records` are the records `a` acts on.
fn dispute_need(
    u: &Unit,
    a: &Action,
    (recs, disputed): (&Records, &BTreeSet<String>),
    records: &[String],
    gone: &dyn Fn(&str) -> bool,
) -> Option<(Why, String)> {
    let in_here = u.holds(&a.stream);
    if in_here && disputed.contains(&a.id) {
        return Some((Why::Disputed, format!("its action {} is disputed", a.id)));
    }
    let disputes_kept = a.verb == DISPUTE
        && a.targets
            .iter()
            .filter_map(|t| t.strip_prefix(ACTION_TARGET))
            .any(|id| recs.actions.iter().any(|b| b.id == id && !gone(&b.stream)));
    if in_here && disputes_kept {
        return Some((
            Why::Disputed,
            format!("it holds the dispute {} of a kept action", a.id),
        ));
    }
    let names_here = records.iter().any(|r| u.holds(r));
    (!gone(&a.stream) && names_here && disputed.contains(&a.id)).then(|| {
        (
            Why::Disputed,
            format!("the disputed action {} names a record in it", a.id),
        )
    })
}

/// Why a signed action keeps `u`: it holds one on a kept record, which needs it to verify, or a
/// kept one acted on a record in it. `records` are the records `a` acts on.
fn signed_need(
    u: &Unit,
    a: &Action,
    records: &[String],
    gone: &dyn Fn(&str) -> bool,
) -> Option<(Why, String)> {
    if !a.signed {
        return None;
    }
    if u.holds(&a.stream) && records.iter().any(|r| !gone(r)) {
        return Some((
            Why::Signed,
            format!(
                "it holds the signed {} {} on a kept record, which needs it to verify",
                a.verb, a.id
            ),
        ));
    }
    (!gone(&a.stream) && records.iter().any(|r| u.holds(r))).then(|| {
        (
            Why::Signed,
            format!(
                "the kept signed {} {} acted on a record in it",
                a.verb, a.id
            ),
        )
    })
}

/// Judge every item: exclusions first, then the policies; then pins and protections, and the
/// references and signed actions that keep what a kept record needs, again until nothing moves.
/// Only items `considered` accepts may become candidates: every eligible one for a preview, the
/// approved ones for an apply.
fn judge(
    site: &Site,
    settings: &Settings,
    units: Vec<Unit>,
    considered: &dyn Fn(&Unit) -> bool,
) -> Vec<Judged> {
    let recs = records(site, &index_names(site));
    let excluded: Vec<Option<String>> = units
        .iter()
        .map(|u| matching(&settings.exclude, u))
        .collect();
    let expiry = expiries(settings, &units, &excluded);
    let mut protected = fixed_protections(site, settings, &units);
    let eligible: Vec<bool> = (0..units.len())
        .map(|i| expiry[i].is_some() && considered(&units[i]))
        .collect();
    protect_needed(&units, &eligible, &recs, &mut protected);
    let going: Vec<String> = (0..units.len())
        .filter(|&i| eligible[i] && protected[i].is_none() && units[i].shift.is_none())
        .map(|i| units[i].rel.clone())
        .collect();
    units
        .into_iter()
        .enumerate()
        .map(|(i, unit)| {
            let standing = if let Some(p) = &excluded[i] {
                Standing::Excluded(p.clone())
            } else if let Some(shift) = unit.shift.as_ref().filter(|s| going.contains(s)) {
                Standing::GoesWith(shift.clone())
            } else if !eligible[i] {
                Standing::Kept
            } else {
                judged_standing(expiry[i].clone().unwrap_or_default(), protected[i].clone())
            };
            let dependencies = dependencies_of(&unit, &recs);
            Judged {
                unit,
                standing,
                dependencies,
            }
        })
        .collect()
}

/// Each eligible unit a kept record still needs, protected, again until nothing moves.
fn protect_needed(
    units: &[Unit],
    eligible: &[bool],
    recs: &Records,
    protected: &mut [Option<(Why, String)>],
) {
    let disputed: BTreeSet<String> = recs
        .actions
        .iter()
        .filter(|a| a.verb == DISPUTE)
        .flat_map(|a| {
            a.targets
                .iter()
                .filter_map(|t| t.strip_prefix(ACTION_TARGET))
        })
        .map(str::to_owned)
        .collect();
    loop {
        let going: Vec<&Unit> = (0..units.len())
            .filter(|&i| eligible[i] && protected[i].is_none())
            .map(|i| &units[i])
            .collect();
        let gone = |rel: &str| going.iter().any(|g| g.holds(rel));
        let moved: Vec<(usize, (Why, String))> = (0..units.len())
            .filter(|&i| eligible[i] && protected[i].is_none())
            .filter_map(|i| needed(&units[i], recs, &disputed, &gone).map(|w| (i, w)))
            .collect();
        if moved.is_empty() {
            return;
        }
        for (i, w) in moved {
            protected[i] = Some(w);
        }
    }
}

/// An eligible unit's standing: protected for the reason it is kept, else a candidate.
fn judged_standing(e: rules::Expiry, protected: Option<(Why, String)>) -> Standing {
    match protected {
        Some((why, detail)) => Standing::Protected {
            why,
            detail,
            rules: e.rules,
        },
        None => Standing::Candidate {
            rules: e.rules,
            reasons: e.reasons,
        },
    }
}

/// The records that link to `unit` from outside it, sorted, each once.
fn dependencies_of(unit: &Unit, recs: &Records) -> Vec<String> {
    let mut dependencies: Vec<String> = recs
        .links
        .iter()
        .filter(|(from, to, _)| unit.holds(to) && !unit.holds(from))
        .map(|(from, _, _)| from.clone())
        .collect();
    dependencies.sort();
    dependencies.dedup();
    dependencies
}

fn dangling(site: &Site, log: &[LogLine]) -> Vec<Missing> {
    let ns = site.state().root();
    let recs = records(site, &index_names(site));
    let mut out: Vec<Missing> = Vec::new();
    for (from, to, _) in &recs.links {
        if fs::symlink_metadata(ns.join(to)).is_ok()
            || out.iter().any(|m| m.from == *from && m.to == *to)
        {
            continue;
        }
        let expired_on = log
            .iter()
            .rev()
            .find(|l| matches!(l.what, Logged::Expired | Logged::Restored) && inside(&l.path, to))
            .filter(|l| l.what == Logged::Expired)
            .map(|l| l.at.clone());
        out.push(Missing {
            from: from.clone(),
            to: to.clone(),
            expired_on,
        });
    }
    out
}

/// What the owner's rules make of the history: every item judged, what is skipped and why, the
/// links whose targets are gone, Git tracking and the exports that hold each item. Writes nothing.
#[must_use]
pub fn preview(site: &Site) -> Preview {
    preview_of(site, &|_| true)
}

fn preview_of(site: &Site, considered: &dyn Fn(&Unit) -> bool) -> Preview {
    let settings = settings(site);
    let found = find(site);
    let mut problems = Vec::new();
    let repos = repositories(site, &mut problems);
    let log = read_log(site, found.archive.as_deref());
    let mut exports = BTreeMap::new();
    for l in log.iter().filter(|l| l.what == Logged::Exported) {
        if let Some((fp, bytes, _, archive)) = rules::read_export_detail(&l.detail) {
            let present =
                fs::symlink_metadata(archive).is_ok_and(|m| m.is_file() && m.len() == bytes);
            if present {
                exports.insert(
                    (l.path.clone(), fp.to_owned()),
                    Held {
                        archive: archive.to_owned(),
                    },
                );
            }
        }
    }
    let judged = judge(site, &settings, found.units, considered);
    let mut settings = settings;
    settings.problems.extend(problems);
    Preview {
        armed: armed_run(site),
        missing: dangling(site, &log),
        archive: found.archive,
        skipped: found.skipped,
        judged,
        repos,
        exports,
        settings,
    }
}

/// A path the person names, under the state folder: relative to it, or absolute inside it.
#[must_use]
pub fn state_rel(site: &Site, path: &str) -> Option<String> {
    let ns = site.state().root();
    let p = Path::new(path);
    let rel = if p.is_absolute() {
        let canon_ns = fs::canonicalize(ns).ok()?;
        p.strip_prefix(ns)
            .ok()
            .or_else(|| p.strip_prefix(&canon_ns).ok())?
            .to_path_buf()
    } else {
        PathBuf::from(
            path.strip_prefix(&format!("{STATE_FOLDER}/"))
                .unwrap_or(path),
        )
    };
    let parts: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    (!parts.is_empty() && parts.iter().all(|p| !p.is_empty() && p != ".." && p != "."))
        .then(|| parts.join("/"))
}

/// Why nothing at all was done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// A run is armed.
    Armed(String),
    /// The rules file cannot be read, the archive root does not resolve, or an export failed.
    Unsafe(String),
}

/// What an apply did with each approved candidate.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Applied {
    /// `(path, bytes, category, missing)`: missing when it was already gone, which is not expiry.
    pub removed: Vec<(String, u64, Option<Category>, bool)>,
    pub skipped: Vec<(String, String)>,
    pub failed: Vec<(String, String)>,
    pub exported: Option<Exported>,
}

fn append_log(site: &Site, archive: &str, lines: &[LogLine]) -> Result<(), String> {
    let path = site.state().root().join(archive).join(LOG_FILE);
    if fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(format!(
            "{} is a link; the retention log is never written through one",
            path.display()
        ));
    }
    let mut text = if is_plain_file(&path) {
        fs::read_to_string(&path).map_err(|e| format!("{} cannot be read: {e}", path.display()))?
    } else {
        format!("{LOG_HEADING}\n\n")
    };
    for l in lines {
        text.push_str(&rules::log_line(l));
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("{} was not created: {e}", dir.display()))?;
    }
    crate::write::replace(&path, &text)
        .map_err(|e| format!("{} was not written: {e}", path.display()))
}

fn line(what: Logged, path: &str, detail: String) -> LogLine {
    LogLine {
        at: crate::clock::plain_now(),
        what,
        path: path.to_owned(),
        detail,
    }
}

/// Refuse what no removal may go past: a run armed, rules that do not read, no archive root to
/// record the removal in.
fn removal_refusal(p: &Preview) -> Option<Refused> {
    if let Some(run) = &p.armed {
        return Some(Refused::Armed(run.clone()));
    }
    if p.settings.unreadable {
        return Some(Refused::Unsafe(
            "the rules file cannot be read, so retention removes nothing".into(),
        ));
    }
    p.archive.is_none().then(|| {
        Refused::Unsafe("the archive root does not resolve, so no removal could be recorded".into())
    })
}

/// Each approved item as it stands under the lock: the ones that still go, and a skip or a
/// missing record for each of the others.
fn recheck<'a>(
    site: &Site,
    now: &'a Preview,
    asked: &BTreeMap<String, String>,
    done: &mut Applied,
    log: &mut Vec<LogLine>,
) -> Vec<&'a Judged> {
    let mut going: Vec<&Judged> = Vec::new();
    for (rel, fp) in asked {
        let Some(j) = now.judged.iter().find(|j| j.unit.rel == *rel) else {
            if fs::symlink_metadata(site.state().root().join(rel)).is_err() {
                done.removed.push((rel.clone(), 0, None, true));
                log.push(line(
                    Logged::Missing,
                    rel,
                    "approved, and already gone before the apply: missing, not expired".into(),
                ));
            } else {
                let why = "it is no longer an item retention governs".to_owned();
                log.push(line(Logged::Skipped, rel, why.clone()));
                done.skipped.push((rel.clone(), why));
            }
            continue;
        };
        let skip = match &j.standing {
            Standing::Candidate { .. } if j.unit.fingerprint != *fp => {
                Some("it changed since the preview".to_owned())
            }
            Standing::Candidate { .. } | Standing::GoesWith(_) => None,
            Standing::Protected { detail, .. } => Some(format!("it is protected now: {detail}")),
            Standing::Excluded(p) => Some(format!("the exclusion {p} keeps it now")),
            Standing::Kept => Some("no policy expires it now".to_owned()),
        };
        if let Some(why) = skip {
            log.push(line(Logged::Skipped, rel, why.clone()));
            done.skipped.push((rel.clone(), why));
        } else {
            going.push(j);
        }
    }
    going
}

/// Remove the approved candidates, each `(path, fingerprint)` as a preview showed it: under the
/// site lock `held`, every one is judged again with only the approved ones going, and removed
/// only when it is still a candidate with the same fingerprint and nothing kept now needs it.
/// Each removal, skip and missing one is recorded in the retention log; with `export_to`, the
/// approved candidates are exported and verified first, and nothing goes when that fails.
///
/// # Errors
/// A run is armed, the rules do not read, the archive root does not resolve, or the export failed.
pub fn apply(
    site: &Site,
    held: &PidLock,
    approved: &[(String, String)],
    export_to: Option<&Path>,
) -> Result<Applied, Refused> {
    let asked: BTreeMap<String, String> = approved
        .iter()
        .filter_map(|(path, fp)| Some((state_rel(site, path)?, fp.clone())))
        .collect();
    let now = preview_of(site, &|u| asked.contains_key(&u.rel));
    if let Some(r) = removal_refusal(&now) {
        return Err(r);
    }
    let archive = now.archive.clone().unwrap_or_default();
    let mut done = Applied::default();
    let mut log: Vec<LogLine> = Vec::new();
    for (path, _) in approved
        .iter()
        .filter(|(p, _)| state_rel(site, p).is_none())
    {
        done.skipped
            .push((path.clone(), "not a path inside .nightshift/".into()));
    }
    let mut going = recheck(site, &now, &asked, &mut done, &mut log);
    if let Some(dir) = export_to.filter(|_| !going.is_empty()) {
        let units: Vec<&Unit> = going.iter().map(|j| &j.unit).collect();
        let exported = export(site, held, &units, dir).map_err(Refused::Unsafe)?;
        going.retain(|j| exported.items.contains(&j.unit.rel));
        for (rel, why) in &exported.skipped {
            log.push(line(Logged::Skipped, rel, format!("not exported: {why}")));
            done.skipped
                .push((rel.clone(), format!("not exported: {why}")));
        }
        done.exported = Some(exported);
    }
    for j in going {
        expire_one(site, &now, j, &mut done, &mut log);
    }
    append_log(site, &archive, &log).map_err(|e| {
        Refused::Unsafe(format!(
            "the retention log was not written ({e}); removed: {}",
            done.removed
                .iter()
                .map(|r| r.0.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        ))
    })?;
    Ok(done)
}

/// Remove one item that still goes, and record it: expired, or not removed and why.
fn expire_one(site: &Site, now: &Preview, j: &Judged, done: &mut Applied, log: &mut Vec<LogLine>) {
    let u = &j.unit;
    let held = done
        .exported
        .as_ref()
        .map(|e| e.archive.clone())
        .or_else(|| now.export_of(u).map(|h| h.archive.clone()));
    let rules_text = match &j.standing {
        Standing::Candidate { rules, .. } => rules.join(", "),
        Standing::GoesWith(shift) => format!("with its filed shift {shift}"),
        _ => String::new(),
    };
    let detail = format!(
        "{}, {rules_text}, {} bytes, {}",
        u.category.word(),
        u.bytes,
        held.map_or_else(|| "not exported".to_owned(), |a| format!("exported to {a}"))
    );
    let covered = matches!(j.standing, Standing::GoesWith(_));
    let result = if covered {
        Ok(())
    } else {
        removable(site, u)
            .and_then(|()| crate::write::drop_path(&u.path).map_err(|e| e.to_string()))
    };
    match result {
        Ok(()) => {
            done.removed
                .push((u.rel.clone(), u.bytes, Some(u.category), false));
            log.push(line(Logged::Expired, &u.rel, detail));
        }
        Err(e) => {
            log.push(line(Logged::Skipped, &u.rel, format!("not removed: {e}")));
            done.failed.push((u.rel.clone(), e));
        }
    }
}

/// Whether the item is still a plain file or folder inside the state folder, reached through no
/// link.
fn removable(site: &Site, u: &Unit) -> Result<(), String> {
    let ns = fs::canonicalize(site.state().root()).map_err(|e| e.to_string())?;
    let meta = fs::symlink_metadata(&u.path).map_err(|e| e.to_string())?;
    if meta.file_type().is_symlink() {
        return Err("it is a link now".into());
    }
    let parent = u
        .path
        .parent()
        .and_then(|p| fs::canonicalize(p).ok())
        .ok_or("its folder does not resolve")?;
    (parent.starts_with(&ns) && parent.join(u.path.file_name().unwrap_or_default()) != ns)
        .then_some(())
        .ok_or_else(|| "it is not inside .nightshift/ now".to_owned())
}

/// What an export wrote.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Exported {
    pub archive: String,
    pub files: usize,
    /// The items it holds, by path under the state folder.
    pub items: Vec<String>,
    pub skipped: Vec<(String, String)>,
}

fn tar(args: &[&std::ffi::OsStr]) -> Result<(), String> {
    let out = Command::new("tar")
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("tar could not start: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "tar failed (exit {}): {}",
            out.status
                .code()
                .map_or_else(|| "signal".to_owned(), |c| c.to_string()),
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

/// The plain files under `dir`, by path relative to it; an error names anything else found there.
fn plain_files(dir: &Path) -> Result<Vec<String>, String> {
    let (mut files, mut links) = (Vec::new(), Vec::new());
    walk(dir, dir, &mut files, &mut links);
    if let Some(l) = links.first() {
        return Err(format!("it holds {l}, which is not a plain file"));
    }
    Ok(files.into_iter().map(|f| f.0).collect())
}

/// Check an extracted export at `dir` against its own manifest: every file listed, each digest
/// the same, nothing else there. Answers the manifest's `(digest, path)` pairs.
fn check_extracted(dir: &Path) -> Result<Vec<(String, String)>, String> {
    let text = fs::read_to_string(dir.join(MANIFEST_FILE))
        .map_err(|e| format!("it holds no readable {MANIFEST_FILE}: {e}"))?;
    let listed = rules::read_manifest(&text)?;
    let mut present: BTreeSet<String> = plain_files(dir)?.into_iter().collect();
    present.remove(MANIFEST_FILE);
    present.remove(ITEMS_FILE);
    for (digest, rel) in &listed {
        if !present.remove(rel) {
            return Err(format!(
                "{rel} is listed in its manifest and missing from it"
            ));
        }
        let bytes = fs::read(dir.join(rel)).map_err(|e| format!("{rel} cannot be read: {e}"))?;
        if rules::sha256_hex(&bytes) != *digest {
            return Err(format!("{rel} does not match its digest"));
        }
    }
    if let Some(extra) = present.first() {
        return Err(format!("{extra} is in it and not in its manifest"));
    }
    Ok(listed)
}

fn fresh_dir(base: &Path, name: &str) -> Result<PathBuf, String> {
    let dir = base.join(name);
    crate::write::drop_path(&dir).map_err(|e| format!("{} was not cleared: {e}", dir.display()))?;
    fs::create_dir_all(&dir).map_err(|e| format!("{} was not created: {e}", dir.display()))?;
    Ok(dir)
}

fn cleanup(dir: &Path) {
    if let Err(e) = crate::write::drop_path(dir) {
        eprintln!(
            "retain-history: the working folder {} was not removed: {e}",
            dir.display()
        );
    }
}

/// Write the archive at `partial` from `entries` under the state folder `ns`: each file is staged
/// in `staging` beside the manifest and item list (linked where the file system allows, copied
/// otherwise), packed, then read back and checked against the manifest.
fn pack(
    staging: &Path,
    partial: &Path,
    ns: &Path,
    entries: &[(String, String)],
    items_text: &str,
) -> Result<(), String> {
    let content = staging.join("content");
    fs::create_dir_all(&content)
        .map_err(|e| format!("{} was not created: {e}", content.display()))?;
    fs::write(content.join(MANIFEST_FILE), rules::manifest(entries)).map_err(|e| e.to_string())?;
    fs::write(content.join(ITEMS_FILE), items_text).map_err(|e| e.to_string())?;
    for (_, rel) in entries {
        let (from, to) = (ns.join(rel), content.join(rel));
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("{} was not created: {e}", parent.display()))?;
        }
        if fs::hard_link(&from, &to).is_err() {
            fs::copy(&from, &to).map_err(|e| format!("{rel} was not staged: {e}"))?;
        }
    }
    tar(&[
        "-czf".as_ref(),
        partial.as_os_str(),
        "-C".as_ref(),
        content.as_os_str(),
        ".".as_ref(),
    ])?;
    let check = staging.join("check");
    fs::create_dir_all(&check).map_err(|e| e.to_string())?;
    tar(&[
        "-xzf".as_ref(),
        partial.as_os_str(),
        "-C".as_ref(),
        check.as_os_str(),
    ])?;
    let read_back = check_extracted(&check)?;
    if read_back.len() != entries.len() {
        return Err("the archive read back lists other files than were written".into());
    }
    Ok(())
}

/// Write `units` to a compressed archive in `dir` with a manifest of SHA-256 digests, read it back
/// and check every file against the manifest, and only then give it its name and record it. An
/// archive cut short keeps its `.partial` name and is never trusted. An item holding a link is
/// not exported.
///
/// # Errors
/// The folder is inside the state folder or cannot be written, or the archive did not verify.
pub fn export(
    site: &Site,
    _held: &PidLock,
    units: &[&Unit],
    dir: &Path,
) -> Result<Exported, String> {
    let ns = site.state().root();
    fs::create_dir_all(dir).map_err(|e| format!("{} was not created: {e}", dir.display()))?;
    let dir =
        fs::canonicalize(dir).map_err(|e| format!("{} does not resolve: {e}", dir.display()))?;
    if fs::canonicalize(ns).is_ok_and(|n| dir.starts_with(n)) {
        return Err("an export inside .nightshift/ could be removed with what it keeps".into());
    }
    let archive_rel = crate::archive::root(site)
        .and_then(|r| rel_of(ns, &r))
        .ok_or("the archive root does not resolve, so the export could not be recorded")?;
    let mut done = Exported::default();
    let mut entries: Vec<(String, String)> = Vec::new();
    let mut items_text = String::new();
    for u in units {
        if let Some(l) = u.links.first() {
            done.skipped.push((
                u.rel.clone(),
                format!("it holds the link {l}, which an export never carries"),
            ));
            continue;
        }
        let mut digests = Vec::new();
        for (rel, _, _) in &u.files {
            let bytes = fs::read(ns.join(rel)).map_err(|e| format!("{rel} cannot be read: {e}"))?;
            digests.push((rules::sha256_hex(&bytes), rel.clone()));
        }
        entries.extend(digests);
        nightshift_domain::put!(
            items_text,
            "{}\t{}\t{}\n",
            u.rel,
            u.category.word(),
            u.fingerprint
        );
        done.items.push(u.rel.clone());
    }
    if done.items.is_empty() {
        return Ok(done);
    }
    let mut name = format!("nightshift-retention-{}", crate::clock::utc_stamp());
    let mut n = 2;
    while fs::symlink_metadata(dir.join(format!("{name}.tar.gz"))).is_ok() {
        name = format!("nightshift-retention-{}-{n}", crate::clock::utc_stamp());
        n += 1;
    }
    let staging = fresh_dir(&dir, &format!(".{name}.staging"))?;
    let partial = dir.join(format!("{name}.tar.gz.partial"));
    let finished = pack(&staging, &partial, ns, &entries, &items_text);
    cleanup(&staging);
    if let Err(e) = finished {
        cleanup(&partial);
        return Err(format!(
            "the export did not verify, so nothing counts as exported: {e}"
        ));
    }
    let archive = dir.join(format!("{name}.tar.gz"));
    fs::rename(&partial, &archive)
        .map_err(|e| format!("{} was not named: {e}", archive.display()))?;
    let bytes =
        fs::read(&archive).map_err(|e| format!("{} cannot be read: {e}", archive.display()))?;
    let digest = rules::sha256_hex(&bytes);
    done.archive = archive.display().to_string();
    done.files = entries.len();
    let log: Vec<LogLine> = units
        .iter()
        .filter(|u| done.items.contains(&u.rel))
        .map(|u| {
            line(
                Logged::Exported,
                &u.rel,
                rules::export_detail(&u.fingerprint, bytes.len() as u64, &digest, &done.archive),
            )
        })
        .collect();
    append_log(site, &archive_rel, &log)?;
    Ok(done)
}

/// What a restore put back.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Restored {
    pub archive: String,
    pub files: usize,
    pub restored: Vec<String>,
    pub skipped: Vec<(String, String)>,
}

/// Put an export back into this workspace's state folder: the whole archive is read and checked
/// against its manifest first, and nothing is written unless it matches. A file already there
/// unchanged is left; a different one there is never overwritten. Each file written is read back
/// against its digest, and each item restored is recorded.
///
/// # Errors
/// The archive cannot be read or does not match its manifest, or a file could not be written.
pub fn restore(site: &Site, _held: &PidLock, archive: &Path) -> Result<Restored, String> {
    let ns = site.state().root();
    if !is_plain_file(archive) {
        return Err(format!("{} is not an export file", archive.display()));
    }
    let base = std::env::temp_dir();
    let work = fresh_dir(
        &base,
        &format!(
            "nightshift-restore-{}-{}",
            std::process::id(),
            crate::clock::utc_stamp()
        ),
    )?;
    let listed = tar(&[
        "-xzf".as_ref(),
        archive.as_os_str(),
        "-C".as_ref(),
        work.as_os_str(),
    ])
    .and_then(|()| check_extracted(&work))
    .map_err(|e| {
        format!(
            "{} does not match its manifest, so nothing was restored: {e}",
            archive.display()
        )
    });
    let listed = match listed {
        Ok(l) => l,
        Err(e) => {
            cleanup(&work);
            return Err(e);
        }
    };
    let items: Vec<String> = fs::read_to_string(work.join(ITEMS_FILE))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split('\t').next().map(str::to_owned))
        .filter(|r| rules::safe_member(r))
        .collect();
    let mut done = Restored {
        archive: archive.display().to_string(),
        files: listed.len(),
        ..Restored::default()
    };
    let result = listed
        .iter()
        .try_for_each(|(digest, rel)| restore_file(ns, &work, (digest, rel), &mut done));
    cleanup(&work);
    result?;
    let archive_rel = crate::archive::root(site)
        .and_then(|r| rel_of(ns, &r))
        .ok_or("the archive root does not resolve, so the restore could not be recorded")?;
    let log: Vec<LogLine> = items
        .iter()
        .filter(|i| done.restored.iter().any(|r| inside(i, r)))
        .map(|i| line(Logged::Restored, i, format!("from {}", done.archive)))
        .collect();
    if !log.is_empty() {
        append_log(site, &archive_rel, &log)?;
    }
    Ok(done)
}

/// One extracted file at `rel` in `work` written back into the state folder `ns` and checked
/// against its `digest`; skipped, with the reason, when anything is already there.
///
/// # Errors
/// The file would be written through a link or outside the state folder, or could not be read,
/// written or verified.
fn restore_file(
    ns: &Path,
    work: &Path,
    (digest, rel): (&str, &str),
    done: &mut Restored,
) -> Result<(), String> {
    let dest = ns.join(rel);
    if let Ok(have) = fs::read(&dest) {
        let why = if rules::sha256_hex(&have) == digest {
            "already there, unchanged"
        } else {
            "a different file is there; restore never overwrites one"
        };
        done.skipped.push((rel.to_owned(), why.into()));
        return Ok(());
    }
    if fs::symlink_metadata(&dest).is_ok() {
        done.skipped.push((
            rel.to_owned(),
            "something other than a file is there".into(),
        ));
        return Ok(());
    }
    if let Some(parent) = dest.parent() {
        crate::archive::state_path(ns, &rel_of(ns, parent).unwrap_or_default())
            .or_else(|| (parent == ns).then(|| ns.to_path_buf()))
            .ok_or_else(|| {
                format!("{rel} would be written through a link or outside .nightshift/")
            })?;
        fs::create_dir_all(parent)
            .map_err(|e| format!("{} was not created: {e}", parent.display()))?;
    }
    let bytes = fs::read(work.join(rel)).map_err(|e| format!("{rel} cannot be read: {e}"))?;
    crate::write::replace_bytes(&dest, &bytes)
        .map_err(|e| format!("{rel} was not written: {e}"))?;
    let back = fs::read(&dest).map_err(|e| format!("{rel} cannot be read back: {e}"))?;
    if rules::sha256_hex(&back) != digest {
        return Err(format!("{rel} does not match its digest once written"));
    }
    done.restored.push(rel.to_owned());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_record_walk_passes_a_worktree_and_the_size_walk_counts_it() {
        let ns = std::env::temp_dir().join(format!("ns-retention-walk-{}", std::process::id()));
        let _ = fs::remove_dir_all(&ns);
        fs::create_dir_all(ns.join("runs/r1")).expect("the run folder is made");
        fs::write(ns.join("runs/r1/punch-list.md"), "# r1\n").expect("the punch list is written");
        fs::create_dir_all(ns.join("worktrees/w1/docs")).expect("the worktree is made");
        fs::write(ns.join("worktrees/w1/.git"), "gitdir: elsewhere\n")
            .expect("the worktree's link is written");
        fs::write(
            ns.join("worktrees/w1/docs/readme.md"),
            "# The code's own docs\n",
        )
        .expect("a worktree file is written");
        let read = |nested| {
            let (mut files, mut links) = (Vec::new(), Vec::new());
            walk_with(&ns, &ns, nested, &mut files, &mut links);
            files.into_iter().map(|(rel, _, _)| rel).collect::<Vec<_>>()
        };

        let records = read(Nested::Skipped);
        let sized = read(Nested::Walked);
        fs::remove_dir_all(&ns).expect("the scratch folder is removed");

        assert_eq!(records, ["runs/r1/punch-list.md"]);
        assert_eq!(
            sized,
            [
                "runs/r1/punch-list.md",
                "worktrees/w1/.git",
                "worktrees/w1/docs/readme.md"
            ]
        );
    }
}
