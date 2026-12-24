//! History retention on disk: what each category holds and its size, what the owner's policies
//! expire, what stays protected and why, and the one operation that removes approved candidates,
//! exports them to a verified archive, or restores one. Nothing is eligible until the owner sets a
//! limit, nothing is removed while any run is armed, and nothing here runs Git to change anything:
//! a removal is local, and Git history and other clones keep what they hold.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::attestation::{ACTION_TARGET, DISPUTE};
use nightshift_domain::bytes::size;
use nightshift_domain::events::Kind as EventKind;
use nightshift_domain::layout::{
    shifts, AGENTS_FOLDER, HISTORY_DELIVERY_FOLDER, HISTORY_INDEX_FILE, HISTORY_SUBJECTS_FOLDER,
    LAYOUT_3_AGENTS_FOLDER, LAYOUT_3_SHIFTS_FOLDER, LAYOUT_VERSION, LEGACY_HISTORY_INDEX_FILE,
    RECEIPTS_FOLDER, RUNTIME_FOLDER, STATE_FOLDER,
};
use nightshift_domain::lifecycle::{Lifecycle, Writer};
use nightshift_domain::punch::count_boxes;
use nightshift_domain::retention::{
    self as rules, Category, Item, LogLine, Logged, Past, Policy, Unapplied, BLOCK_KEYS,
    DAY_SETTINGS, LOG_FILE, LOG_HEADING,
};
use nightshift_domain::rules::{Kind, Row};
use serde_json::Value;

use crate::lock::PidLock;
use crate::said::{said, Said};
use crate::site::Site;
use crate::state_dir::{is_plain_file, is_plain_folder};

mod apply;
mod archive;
mod protect;
mod records;

use protect::judge;

pub use apply::{apply, Applied};
pub use archive::{export, restore, Exported, Restored};
use records::{records, target_records, Action, Records};

/// A path retention left as it was, and why.
pub type Left = (String, Said);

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
    pub problems: Vec<Said>,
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
            s.problems.push(said!(
                "rulesUnknown",
                "{setting} is not a retention setting; it is ignored",
                setting = format!("retention.{}", r.p2)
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
        s.problems.push(said!(
            "rulesUnreadable",
            "{file} cannot be read ({why}); retention keeps everything until it reads",
            file = site.name("rules"),
            why = why
        ));
        Vec::new()
    })
}

/// The days the setting `name` keeps: its environment variable, else the retention block's
/// value, else 0. A value that is not a whole number keeps everything and is told.
fn day_setting(block: &[&Row], name: &str, problems: &mut Vec<Said>) -> u64 {
    let env = env_of(name);
    if let Some(v) = std::env::var(env).ok().filter(|v| !v.is_empty()) {
        return whole(&v).unwrap_or_else(|| {
            problems.push(said!(
                "rulesDaysVariable",
                "{env} is {value}, not a whole number of days; {setting} keeps everything",
                env = env,
                value = format!("{v:?}"),
                setting = name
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
            problems.push(said!(
                "rulesDays",
                "{setting} is {value}, not a whole number of days; it keeps everything",
                setting = format!("retention.{name}"),
                value = r.value
            ));
            0
        })
}

/// The policies the retention block's `policies` row lists, with any problem in them.
fn add_policies(r: &Row, s: &mut Settings) {
    if r.kind != Kind::Json {
        s.problems.push(unapplied(&Unapplied::NotAList));
        return;
    }
    let (more, problems) = rules::read_policies(&r.value);
    s.policies.extend(more);
    s.problems.extend(problems.iter().map(unapplied));
}

/// What is wrong with something of the policies list, and what retention does instead.
fn unapplied(why: &Unapplied) -> Said {
    match why {
        Unapplied::NotAList => said!(
            "rulesNotAList",
            "retention.policies is not a list of policies; no policy applies"
        ),
        Unapplied::NotAPolicy { field } => said!(
            "rulesNotAPolicy",
            "{setting} is not an object; it is not applied",
            setting = field
        ),
        Unapplied::UnknownField { field } => said!(
            "rulesUnknownField",
            "{setting} is not a policy field; it is ignored",
            setting = field
        ),
        Unapplied::NotACategory { field, value } => said!(
            "rulesNotACategory",
            "{setting} is {value}, not one of {known}; the policy is not applied",
            setting = field,
            value = value,
            known = Category::ALL.map(Category::word).join(", ")
        ),
        Unapplied::NotAPattern { field, value } => said!(
            "rulesNotAPattern",
            "{setting} is {value}, not a path pattern; the policy is not applied",
            setting = field,
            value = value
        ),
        Unapplied::NotANumber { field, value } => said!(
            "rulesNotANumber",
            "{setting} is {value}, not a whole number; that limit keeps everything",
            setting = field,
            value = value
        ),
    }
}

/// The entries of the retention block's list `key`.
fn block_list(block: &[&Row], key: &str) -> Vec<String> {
    block
        .iter()
        .filter(|r| r.p2 == key && !r.p3.is_empty())
        .map(|r| crate::rules_loader::json_text(&r.value))
        .collect()
}

/// What an armed shift is called in a layout that holds one shift, which has no name.
const WHOLE_WORKSPACE: &str = "workspace";

/// The run that is armed, `workspace` for a single-shift layout, `None` when nothing is.
#[must_use]
pub fn armed_shift(site: &Site) -> Option<String> {
    let rel = site.table().path_at(
        nightshift_domain::layout::layout_version(site.state()),
        "armed",
    )?;
    let ns = site.state().root();
    if let Some(rest) = nightshift_domain::layout::shift_tail(rel) {
        return shifts(site.state()).into_iter().find(|r| {
            nightshift_domain::layout::shift_dir(site.state(), r)
                .is_some_and(|d| ns.join(d).join(rest).is_file())
        });
    }
    ns.join(rel).is_file().then(|| WHOLE_WORKSPACE.to_owned())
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
/// number, a name a layout gives it, or any folder a shift claimed or that still holds a group of
/// them.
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
    if let Some((_, rest)) = name.split_at_checked(10).filter(|(day, _)| date(day)) {
        let numbered = rest.strip_prefix("-shift-").is_some_and(|n| {
            n.starts_with(|c: char| ('1'..='9').contains(&c))
                && n.bytes().all(|b| b.is_ascii_digit())
        });
        if numbered {
            return true;
        }
    }
    let claimed = |shift: &Path| is_plain_file(&shift.join(".shift-id"));
    claimed(dir)
        || grouped_shifts(dir)
            .iter()
            .any(|shift| claimed(shift) || is_plain_file(&shift.join("punch-list.md")))
}

/// What makes an item a candidate.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Basis {
    /// The owner's retention policies.
    #[default]
    Policies,
    /// A delivery summary in the condensed history that can be checked against the filed shift's
    /// own list, whatever the policies say.
    Condensed,
    /// What programs wrote while a filed shift was worked, whatever the policies say: it is nearly
    /// all of an archive's size, and no written record is among it.
    Raw,
}

/// What the rule that makes a condensed shift a candidate is called.
const CONDENSED: &str = "condensed";
/// What the rule that makes a filed shift's raw data a candidate is called.
const RAW: &str = "raw";

/// A log by its key in the layout, and what it is to a person.
type RawLog = (&'static str, fn() -> Said);

/// The logs programs wrote inside a filed shift, by the key of each, and what each is to a person.
const RAW_LOGS: [RawLog; 3] = [
    ("worker-output", || {
        said!(
            "rawAgentLog",
            "what an agent's program printed while it worked; its receipt says what came of it"
        )
    }),
    ("events", || {
        said!(
            "rawEvents",
            "the event log a replay of the shift is drawn from; without it the shift cannot be replayed"
        )
    }),
    ("watchman-log", || {
        said!(
            "rawWatchmanLog",
            "what the watchman printed while it looked after the shift"
        )
    }),
];

/// What the rest of a filed shift is to a person.
const WRITTEN: &str =
    "the written records: receipts, lists, decisions, shift logs and what the shift used";

/// Why an item is a candidate: each rule that makes it one, and what that says of it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Expiry {
    rules: Vec<String>,
    reasons: Vec<Said>,
}

impl Expiry {
    /// A candidate by `rule` alone.
    fn by(rule: &str, reason: Said) -> Self {
        Self {
            rules: vec![rule.to_owned()],
            reasons: vec![reason],
        }
    }
}

impl From<rules::Expiry> for Expiry {
    fn from(e: rules::Expiry) -> Self {
        Self {
            rules: e.rules,
            reasons: e.past.iter().map(past_limit).collect(),
        }
    }
}

/// What the limit of a policy says of an item that is past it.
fn past_limit(past: &Past) -> Said {
    match past {
        Past::Age {
            policy,
            days,
            keeps,
        } => said!(
            "pastAge",
            "{days} days old; {policy} keeps {keeps} days",
            days = days,
            policy = policy,
            keeps = keeps
        ),
        Past::Count {
            policy,
            number,
            keeps,
        } => said!(
            "pastCount",
            "number {number} from the newest; {policy} keeps the newest {keeps}",
            number = number,
            policy = policy,
            keeps = keeps
        ),
        Past::Size {
            policy,
            total,
            keeps,
        } => said!(
            "pastSize",
            "{total} with everything newer; {policy} keeps {keeps}",
            total = size(*total),
            policy = policy,
            keeps = size(*keeps)
        ),
    }
}

/// Whether the archive folder `u` was only claimed: beside its claim it holds the files a program
/// keeps for itself, and nothing a person or an agent wrote.
fn left_behind(u: &Unit) -> bool {
    let runtime = format!("{}/{RUNTIME_FOLDER}/", u.rel);
    let claim = format!("{}/{}", u.rel, crate::shift_folder::CLAIM);
    u.category == Category::FiledShifts
        && u.links.is_empty()
        && u.files.iter().any(|(rel, _, _)| *rel != claim)
        && u.files.iter().all(|(rel, _, _)| {
            *rel == claim || (rel.starts_with(&runtime) && !has_extension(rel, "md"))
        })
}

/// Whether the evidence `u` was filed beside a receipt and holds no page a person or an agent
/// wrote: findings, notes and reports are written records.
fn raw_evidence(u: &Unit) -> bool {
    let beside_a_receipt = u
        .path
        .parent()
        .and_then(Path::file_name)
        .is_some_and(|n| n == RECEIPTS_FOLDER);
    beside_a_receipt && !u.files.iter().any(|(rel, _, _)| has_extension(rel, "md"))
}

/// Why `u` is a candidate as raw data: a program wrote it, and it is part of a filed shift or all
/// that one left.
fn raw_expiry(site: &Site, u: &Unit) -> Option<Expiry> {
    let reason = match u.category {
        Category::FiledShifts if left_behind(u) => said!(
            "rawInterrupted",
            "settings and usage readings left by a start of a shift that was interrupted; no list, receipt or log is with them"
        ),
        Category::Evidence if raw_evidence(u) => said!(
            "rawEvidence",
            "files kept as evidence beside a receipt, such as screenshots and what a check printed"
        ),
        Category::RuntimeLogs => {
            let (_, reason) = RAW_LOGS.iter().find(|(key, _)| {
                site.table()
                    .rows()
                    .iter()
                    .filter(|row| row.key == *key)
                    .filter_map(|row| row.path.rsplit('/').next())
                    .any(|name| u.path.file_name().is_some_and(|n| n == name))
            })?;
            reason()
        }
        _ => return None,
    };
    if u.category != Category::FiledShifts {
        u.shift.as_ref()?;
    }
    Some(Expiry::by(RAW, reason))
}

/// How many bytes of the filed shift in the archive folder `dir` are raw data: what programs wrote,
/// apart from its written records.
#[must_use]
pub fn raw_bytes(site: &Site, dir: &Path) -> u64 {
    let ns = site.state().root();
    let Some(shift) = measure(ns, dir.to_path_buf(), Category::FiledShifts, None, None) else {
        return 0;
    };
    parts_of(site, dir, &shift, &index_names(site))
        .iter()
        .filter(|u| raw_expiry(site, u).is_some())
        .map(|u| u.bytes)
        .sum()
}

/// Where the condensed history keeps its summaries and details, under the archive root `root`.
fn condensed_folder(root: &Path) -> PathBuf {
    root.join(HISTORY_SUBJECTS_FOLDER)
}

/// The delivery summary of the filed shift `u`; `None` for one whose history was never condensed.
fn summary_of(u: &Unit) -> Option<PathBuf> {
    let name = u.path.file_name()?.to_string_lossy();
    let file = condensed_folder(u.path.parent()?)
        .join(HISTORY_DELIVERY_FOLDER)
        .join(format!("{name}.md"));
    is_plain_file(&file).then_some(file)
}

/// Why the filed shift `u` is a candidate once its history is condensed: its delivery summary is
/// there, and so is the list it is checked against.
fn condensed_expiry(site: &Site, u: &Unit) -> Option<Expiry> {
    let checked = u.category == Category::FiledShifts
        && summary_of(u).is_some()
        && filed_paths(site, &u.path, "punch-list")
            .iter()
            .any(|list| is_plain_file(list) && fs::read_to_string(list).is_ok());
    checked.then(|| {
        Expiry::by(
            CONDENSED,
            said!(
                "summaryCovers",
                "its delivery summary covers every item it completed"
            ),
        )
    })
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

/// The shifts that stay in the archive folder `dir` as layout 3 filed them, `<dir>/runs/<shift>/`.
fn grouped_shifts(dir: &Path) -> Vec<PathBuf> {
    sorted_entries(&dir.join(LAYOUT_3_SHIFTS_FOLDER))
        .into_iter()
        .filter(|p| is_plain_folder(p))
        .collect()
}

/// Where a key resolves inside a filed shift folder, and inside each shift a group folder still
/// holds: the newest row of the layout that names a present path there, a shift's own record
/// directly in its folder, as it was live.
fn filed_paths(site: &Site, dir: &Path, key: &str) -> Vec<PathBuf> {
    let mut homes = grouped_shifts(dir);
    homes.insert(0, dir.to_path_buf());
    paths_in(site, &homes, key)
}

/// The folders of a filed shift that keep records laid out as a shift's: its own, each shift a
/// group folder still holds, and each of their agents'.
fn record_homes(dir: &Path) -> Vec<PathBuf> {
    let mut homes = grouped_shifts(dir);
    homes.insert(0, dir.to_path_buf());
    let agents: Vec<PathBuf> = homes
        .iter()
        .flat_map(|home| {
            [AGENTS_FOLDER, LAYOUT_3_AGENTS_FOLDER].map(|name| sorted_entries(&home.join(name)))
        })
        .flatten()
        .filter(|p| is_plain_folder(p))
        .collect();
    homes.extend(agents);
    homes
}

/// Where a key resolves inside each of `homes`.
fn paths_in(site: &Site, homes: &[PathBuf], key: &str) -> Vec<PathBuf> {
    let mut rows: Vec<&nightshift_domain::layout::Row> = site
        .table()
        .rows()
        .iter()
        .filter(|r| r.key == key && r.kind.resolves())
        .collect();
    rows.sort_by_key(|r| std::cmp::Reverse(r.since));
    let inside: Vec<&str> = rows
        .iter()
        .map(|r| nightshift_domain::layout::shift_tail(&r.path).unwrap_or(&r.path))
        .filter(|p| !p.contains('*'))
        .collect();
    homes
        .iter()
        .filter_map(|shift| {
            inside
                .iter()
                .map(|p| shift.join(p))
                .find(|p| fs::symlink_metadata(p).is_ok())
        })
        .collect()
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
    nightshift_domain::shift_records::archive_date(name)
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
    skipped: Vec<Left>,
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
            .is_some_and(|p| !nightshift_domain::layout::is_per_shift(p));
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
            found.skipped.push((
                rel,
                said!("unreadControl", "its name holds a control character"),
            ));
            continue;
        }
        let meta = fs::symlink_metadata(&dir);
        if meta.as_ref().is_ok_and(|m| m.file_type().is_symlink()) {
            found.skipped.push((
                rel,
                said!("unreadLink", "a link: retention never follows one"),
            ));
            continue;
        }
        if !is_plain_folder(&dir) {
            if !indexes.contains(&name) {
                found.skipped.push((
                    rel,
                    said!(
                        "unreadFile",
                        "a file, not a filed shift: retention leaves it to the owner"
                    ),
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
                said!(
                    "unreadUnclaimed",
                    "its name is not one a shift is filed as, and no shift claimed it"
                ),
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

/// The evidence, the receipts and the logs inside one filed shift and its agents, each its own item,
/// as old as the shift.
fn parts_of(site: &Site, dir: &Path, shift: &Unit, indexes: &BTreeSet<String>) -> Vec<Unit> {
    let ns = site.state().root();
    let homes = record_homes(dir);
    let mut found: Vec<(PathBuf, Category)> = Vec::new();
    for folder in paths_in(site, &homes, "receipts")
        .into_iter()
        .filter(|f| is_plain_folder(f))
    {
        found.extend(
            sorted_entries(&folder)
                .into_iter()
                .filter_map(|path| receipt_part(&path, indexes).map(|c| (path, c))),
        );
    }
    for (key, _) in RAW_LOGS {
        found.extend(
            paths_in(site, &homes, key)
                .into_iter()
                .filter(|log| is_plain_file(log) || is_plain_folder(log))
                .map(|log| (log, Category::RuntimeLogs)),
        );
    }
    for folder in paths_in(site, &homes, "evidence")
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

/// Why retention keeps an item a policy would expire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    Active,
    Referenced,
    Disputed,
    RecoveryCritical,
    Signed,
    Pinned,
    /// Its delivery summary leaves out items it completed.
    NotCovered,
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
            Self::NotCovered => "notCovered",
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
        reasons: Vec<Said>,
    },
    /// A policy expires it, and retention keeps it.
    Protected {
        why: Why,
        detail: Said,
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
    pub name: Said,
    pub remote: bool,
    /// The files it tracks, under the state folder.
    pub files: BTreeSet<String>,
    /// The ones among them its last commit holds as they are now: Git can give these back.
    pub committed: BTreeSet<String>,
}

/// What Git tracks of the state folder: the receipts repository inside it, and the project's own.
fn repositories(site: &Site, problems: &mut Vec<Said>) -> Vec<Repo> {
    let ns = site.state().root();
    let mut out = Vec::new();
    let mut ask = |name: Said, root: &Path, pathspec: &str, prefix: &str| {
        let listed = crate::git::read(root, &["ls-files", "-z", "--", pathspec], usize::MAX);
        let text = match listed {
            Ok((t, _)) => t,
            Err(e) => {
                problems.push(said!(
                    "gitUnread",
                    "what {repository} tracks could not be read ({why}); each candidate reads as untracked there",
                    repository = name,
                    why = e
                ));
                return;
            }
        };
        let named = |text: &str| -> BTreeSet<String> {
            text.split('\0')
                .filter_map(|f| f.strip_prefix(prefix))
                .filter(|f| !f.is_empty())
                .map(str::to_owned)
                .collect()
        };
        let files = named(&text);
        // With no commit yet, or none that can be compared with, Git holds nothing to give back.
        let changed = ["diff", "--name-only", "-z", "HEAD", "--", pathspec];
        let committed = crate::git::read(root, &changed, usize::MAX)
            .map_or_default(|(t, _)| files.difference(&named(&t)).cloned().collect());
        out.push(Repo {
            name,
            remote: crate::git::has_remote(root),
            files,
            committed,
        });
    };
    if site
        .path("receipts-repo")
        .is_some_and(|p| fs::symlink_metadata(p).is_ok())
    {
        ask(
            said!("repositoryReceipts", "the receipts repository"),
            ns,
            ".",
            "",
        );
    }
    if let Some(top) = crate::git::toplevel(site.workspace()) {
        let canon_ns = crate::paths::resolved(ns).unwrap_or_else(|_| ns.to_path_buf());
        let canon_top = crate::paths::resolved(&top).unwrap_or(top);
        if let Ok(rel) = canon_ns.strip_prefix(&canon_top) {
            let spec = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            if !spec.is_empty() {
                let prefix = format!("{spec}/");
                let name = said!("repositoryProject", "the project repository");
                ask(name, &canon_top, &spec, &prefix);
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
    pub skipped: Vec<Left>,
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

    /// What removing `unit` means for other clones: one sentence for each repository that tracks it,
    /// or that none does.
    #[must_use]
    pub fn collaborators(&self, unit: &Unit) -> Vec<Said> {
        let repos = self.tracked_in(unit);
        if repos.is_empty() {
            return vec![said!(
                "gitUntracked",
                "not tracked in Git: no other clone has it, and this copy is the only one unless it was exported"
            )];
        }
        repos
            .iter()
            .map(|r| {
                if r.remote {
                    said!(
                        "gitTrackedShared",
                        "tracked in {repository}, which has a remote: removing it here leaves it in Git history and in every clone that has it, until a commit of the removal, which Nightshift never makes, is pulled",
                        repository = r.name
                    )
                } else {
                    said!(
                        "gitTracked",
                        "tracked in {repository}: removing it here leaves it in Git history; Nightshift never runs git rm or rewrites history",
                        repository = r.name
                    )
                }
            })
            .collect()
    }

    /// What takes room in the filed shifts, the biggest first: each kind of raw data, and the
    /// written records, as what it is, its files and its bytes.
    #[must_use]
    pub fn room(&self, site: &Site) -> Vec<(String, usize, u64)> {
        let mut kinds: Vec<(String, usize, u64)> = Vec::new();
        let mut written = (0, 0);
        for j in &self.judged {
            let (files, bytes) = (j.unit.files.len(), j.unit.bytes);
            if j.unit.category == Category::FiledShifts {
                written = (written.0 + files, written.1 + bytes);
            }
            let Some(said) = raw_expiry(site, &j.unit).and_then(|e| e.reasons.into_iter().next())
            else {
                continue;
            };
            written = (written.0 - files, written.1 - bytes);
            match kinds.iter_mut().find(|(kind, _, _)| *kind == said.text) {
                Some(kind) => {
                    kind.1 += files;
                    kind.2 += bytes;
                }
                None => kinds.push((said.text, files, bytes)),
            }
        }
        if written.0 > 0 {
            kinds.push((WRITTEN.to_owned(), written.0, written.1));
        }
        kinds.sort_by_key(|(_, _, bytes)| std::cmp::Reverse(*bytes));
        kinds
    }

    /// How many of the files of `unit` a commit holds as they are now.
    #[must_use]
    pub fn in_history(&self, unit: &Unit) -> usize {
        unit.files
            .iter()
            .filter(|(rel, _, _)| self.repos.iter().any(|r| r.committed.contains(rel)))
            .count()
    }

    /// Whether `unit` can be brought back once it is removed, and from where, in words a person
    /// reads.
    #[must_use]
    pub fn recoverable(&self, unit: &Unit) -> String {
        if let Some(held) = self.export_of(unit) {
            return format!("yes: a checked copy is at {}", held.archive);
        }
        let (held, all) = (self.in_history(unit), unit.files.len());
        if all > 0 && held == all {
            return "only from a commit, by hand and for as long as Git keeps it".to_owned();
        }
        if held > 0 {
            return format!(
                "{held} of its {all} files only from a commit, by hand; the rest not at all"
            );
        }
        "no: nothing else holds it, so it is gone for good unless a copy is made first".to_owned()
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
) -> Vec<Option<Expiry>> {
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
    let mut expiry: Vec<Option<Expiry>> = vec![None; units.len()];
    for (k, e) in rules::expire(&items, &settings.policies)
        .into_iter()
        .enumerate()
    {
        expiry[open[k]] = e.map(Expiry::from);
    }
    expiry
}

/// The filed folders a live shift files into, each with the shift it belongs to. One that has ended
/// and waits to be filed has its policy in there already, so its ending names it too.
fn live_folders(site: &Site) -> Vec<(String, String)> {
    let ns = site.state().root();
    let mut out: Vec<(String, String)> = shifts(site.state())
        .into_iter()
        .flat_map(|name| {
            let own = site.for_shift(&name);
            let ended = own
                .path("ended")
                .and_then(|e| crate::records::field(&e, "shiftId"));
            [crate::work_target::policy_shift_id(&own), ended]
                .into_iter()
                .flatten()
                .filter_map(|id| rel_of(ns, &crate::archive::folder_of(site, &id)?))
                .map(|folder| (folder, name.clone()))
                .collect::<Vec<_>>()
        })
        .collect();
    if !site.keeps_shifts() {
        out.extend(
            crate::work_target::policy_shift_id(site)
                .and_then(|id| crate::archive::folder_of(site, &id))
                .and_then(|f| rel_of(ns, &f))
                .map(|f| (f, "the workspace".to_owned())),
        );
    }
    out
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
pub fn preview(site: &Site, basis: Basis) -> Preview {
    preview_of(site, basis, &|_| true)
}

fn preview_of(site: &Site, basis: Basis, considered: &dyn Fn(&Unit) -> bool) -> Preview {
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
    let judged = judge(site, &settings, found.units, (basis, considered));
    let mut settings = settings;
    settings.problems.extend(problems);
    Preview {
        armed: armed_shift(site),
        missing: dangling(site, &log),
        archive: found.archive,
        skipped: found.skipped,
        judged,
        repos,
        exports,
        settings,
    }
}

/// A path the person names, from inside the records folder: one that opens with the folder's own or
/// default name, one relative to it, or an absolute one in it.
#[must_use]
pub fn state_rel(site: &Site, path: &str) -> Option<String> {
    let ns = site.state().root();
    let p = Path::new(path);
    let rel = if p.is_absolute() {
        let canon_ns = crate::paths::resolved(ns).ok()?;
        p.strip_prefix(ns)
            .ok()
            .or_else(|| p.strip_prefix(&canon_ns).ok())?
            .to_path_buf()
    } else {
        let named = site.below_records(path);
        PathBuf::from(
            named
                .strip_prefix(&format!("{STATE_FOLDER}/"))
                .unwrap_or(named),
        )
    };
    let parts: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    (!parts.is_empty() && parts.iter().all(|p| !p.is_empty() && p != ".." && p != "."))
        .then(|| parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_filed_folder_may_have_a_name_in_any_letters() {
        let scratch = crate::scratch::Scratch::new(&std::env::temp_dir()).expect("a folder");
        let name = "修复登录页面的错误";
        let shift = scratch.path().join(name);
        fs::create_dir(&shift).expect("the filed shift");
        assert!(!filed_name(&shift, name));
        fs::write(shift.join(".shift-id"), "a1\n").expect("its id");
        assert!(filed_name(&shift, name));
    }

    #[test]
    fn the_record_walk_passes_a_worktree_and_the_size_walk_counts_it() {
        let ns = std::env::temp_dir().join(format!("ns-retention-walk-{}", std::process::id()));
        let _ = fs::remove_dir_all(&ns);
        fs::create_dir_all(ns.join("shifts/r1")).expect("the run folder is made");
        fs::write(ns.join("shifts/r1/punch-list.md"), "# r1\n").expect("the punch list is written");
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

        assert_eq!(records, ["shifts/r1/punch-list.md"]);
        assert_eq!(
            sized,
            [
                "shifts/r1/punch-list.md",
                "worktrees/w1/.git",
                "worktrees/w1/docs/readme.md"
            ]
        );
    }
}
