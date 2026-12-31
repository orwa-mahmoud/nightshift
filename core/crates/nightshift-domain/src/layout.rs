//! Where each state file sits in a project's records folder.
//!
//! Every path comes from `state-layout.tsv`, the table the plugin ships: a key resolves to the row
//! with the highest version at or below the workspace's own layout. Layout 4 keeps each shift in its
//! own folder, `shifts/<shift>/`; an agent of one of its items lives in
//! `shifts/<shift>/agents/<role>-<item>/`, and an agent folder already at `shifts/<name>/` is still
//! that shift. Layout 3 kept the same folders as `runs/<shift>/` and `runs/<shift>/helpers/`. A
//! per-shift key resolves inside the shift the caller names, else inside the only shift; with
//! several shifts and none named it resolves inside `shifts/.unnamed/`, a folder no shift is ever
//! given, so nothing guesses between two shifts.

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::list_files::{CONTRACT_FILE, ITEMS_FOLDER};
use crate::own_parts::GATES_FILE;
use crate::path_text::is_absolute;

/// The newest layout this runtime writes.
pub const LAYOUT_VERSION: u32 = 5;
/// The last layout that kept a plan and a shift's items in one file.
pub const ONE_FILE_LIST_LAYOUT: u32 = 4;
/// The first layout that keeps each shift in a folder of its own.
pub const FIRST_SHIFT_FOLDER_LAYOUT: u32 = 3;

/// The folder that holds the live shifts, one folder each.
pub const SHIFTS_FOLDER: &str = "shifts";
/// The folder layout 3 held the live shifts in.
pub const LAYOUT_3_SHIFTS_FOLDER: &str = "runs";
/// The folder inside a schedules folder that holds each schedule's starts, one folder each.
pub const STARTS_FOLDER: &str = "starts";
/// The folder layout 3 held them in.
pub const LAYOUT_3_STARTS_FOLDER: &str = "runs";
/// The folder that holds the plans waiting to start, one folder each.
pub const PLANS_FOLDER: &str = "plans";
/// The folder that holds the agents' own copies of the repositories, one folder each.
pub const WORKTREES_FOLDER: &str = "worktrees";
/// The folder inside a shift's folder, and inside an agent's, that holds its runtime files.
pub const RUNTIME_FOLDER: &str = "runtime";

/// The name a project's records folder has unless the project gives it another.
pub const STATE_FOLDER: &str = ".nightshift";
/// The file at the top of every records folder that says which layout it has.
pub const STATE_VERSION_FILE: &str = "state-version";
/// The file in a project folder that points at records kept in another folder.
pub const LINK_FILE: &str = ".nightshift-link";
/// The file inside a shift's `evidence` folder that holds its findings, one JSON record a line.
pub const FINDINGS_FILE: &str = "findings.jsonl";
/// The file inside a shift's `usage` folder that holds its usage segments.
pub const SEGMENTS_FILE: &str = "segments.tsv";
/// The file inside a shift's `usage` folder that holds its tick and arm marks.
pub const MARKS_FILE: &str = "marks.tsv";
/// The file inside a shift's `usage` folder that names the item its own worker has in hand.
pub const ACTIVE_FILE: &str = "active";
/// The file inside a shift's `usage` folder that holds its pauses and their reasons.
pub const PAUSES_FILE: &str = "pauses.tsv";
/// The file inside a shift's `usage` folder that holds the times work resumed.
pub const RESUMES_FILE: &str = "resumes.tsv";
/// The index of filed shifts, at the top of the archive.
pub const HISTORY_INDEX_FILE: &str = "history-index.md";
/// The index older archives kept, read when there is no history index.
pub const LEGACY_HISTORY_INDEX_FILE: &str = "index.md";
/// The heading a legacy index opens with.
pub const LEGACY_HISTORY_HEADING: &str = "# Archived shifts";
/// The folder inside the archive that holds condensed history, one file a subject.
pub const HISTORY_SUBJECTS_FOLDER: &str = "history";
/// The folder inside that one that holds the delivery summary of each filed shift, one file a shift
/// named as its archive folder.
pub const HISTORY_DELIVERY_FOLDER: &str = "shifts";
/// The folder of a shift that keeps its receipts, each with its evidence in a folder beside it.
pub const RECEIPTS_FOLDER: &str = "receipts";
/// The folder inside a shift's folder that holds the folders of its items' agents.
pub const AGENTS_FOLDER: &str = "agents";
/// The key of the record that names an agent's shift, item and role.
pub const AGENT_RECORD: &str = "agent";
/// The folder layout 3 kept a shift's agents in.
pub const LAYOUT_3_AGENTS_FOLDER: &str = "helpers";
/// The folder layout 3 kept runtime files in, inside a shift's folder, an agent's and at the top.
pub const LAYOUT_3_RUNTIME_FOLDER: &str = "run";

/// The folder a per-shift key resolves in when no single shift is named.
pub const UNNAMED_SHIFT: &str = ".unnamed";

/// The folder that holds the live shifts in layout `version`: `shifts`, or `runs` in layout 3.
#[must_use]
pub fn shifts_folder_at(version: u32) -> &'static str {
    if version <= FIRST_SHIFT_FOLDER_LAYOUT {
        LAYOUT_3_SHIFTS_FOLDER
    } else {
        SHIFTS_FOLDER
    }
}

/// The folder inside a shift's folder that holds its agents in layout `version`.
#[must_use]
pub fn agents_folder_at(version: u32) -> &'static str {
    if version <= FIRST_SHIFT_FOLDER_LAYOUT {
        LAYOUT_3_AGENTS_FOLDER
    } else {
        AGENTS_FOLDER
    }
}

/// The part of a per-shift row's path after its `shifts/*/` (or layout 3's `runs/*/`); `None` for
/// a path every shift shares.
#[must_use]
pub fn shift_tail(path: &str) -> Option<&str> {
    [SHIFTS_FOLDER, LAYOUT_3_SHIFTS_FOLDER]
        .into_iter()
        .find_map(|root| path.strip_prefix(root)?.strip_prefix("/*/"))
}

/// Where a record kept at `rel` (relative to the state folder) sits inside its shift's archive
/// folder: a shift's own file directly in it (`shifts/<shift>/receipts/a.md` files as
/// `receipts/a.md`, an agent's as `agents/<role>-<item>/...`), and a record every shift shares
/// under its own path.
#[must_use]
pub fn filed_rel(rel: &str) -> &str {
    rel.strip_prefix(SHIFTS_FOLDER)
        .and_then(|r| r.strip_prefix('/'))
        .and_then(|r| r.split_once('/'))
        .map_or(rel, |(_, tail)| tail)
}

/// The live shift whose folder holds the record at `rel` (relative to the state folder).
#[must_use]
pub fn shift_of(rel: &str) -> Option<&str> {
    let inside = rel.strip_prefix(SHIFTS_FOLDER)?.strip_prefix('/')?;
    inside.split_once('/').map(|(shift, _)| shift)
}

/// Whether a row's path belongs to one shift.
#[must_use]
pub fn is_per_shift(path: &str) -> bool {
    shift_tail(path).is_some()
}

/// What a layout row names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    File,
    Dir,
    Group,
    /// A top-level JSON key inside the file another key names.
    Field,
    /// A JSON key no version reads.
    Retired,
    /// A file an earlier plugin wrote by mistake and no version reads.
    Stray,
}

impl RowKind {
    fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "file" => Self::File,
            "dir" => Self::Dir,
            "group" => Self::Group,
            "field" => Self::Field,
            "retired" => Self::Retired,
            "stray" => Self::Stray,
            _ => return None,
        })
    }

    /// Whether the row names a place a key resolves to.
    #[must_use]
    pub fn resolves(self) -> bool {
        !matches!(self, Self::Field | Self::Retired | Self::Stray)
    }
}

/// One row of the table: a path a key has had since a layout version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub key: String,
    pub since: u32,
    pub path: String,
    pub kind: RowKind,
    /// A per-shift key an item's agent reads from the shift it works for.
    pub parent: bool,
}

/// A table row that could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableError {
    pub line: usize,
    pub text: String,
}

impl std::fmt::Display for TableError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "state-layout.tsv line {}: cannot read row {:?}",
            self.line, self.text
        )
    }
}

impl std::error::Error for TableError {}

/// The layout table, read once.
#[derive(Debug, Clone)]
pub struct LayoutTable {
    rows: Vec<Row>,
    /// `(version, key)` to the path that key has in that layout.
    paths: HashMap<(u32, String), String>,
    parent_keys: HashSet<String>,
}

impl LayoutTable {
    /// Read the table text.
    ///
    /// # Errors
    /// A row without a key, version, path and known kind.
    pub fn parse(text: &str) -> Result<Self, TableError> {
        let mut rows = Vec::new();
        let mut paths = HashMap::new();
        let mut parent_keys = HashSet::new();
        for (index, line) in text.lines().enumerate() {
            let line = crate::line_ends::bare(line);
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let fail = || TableError {
                line: index + 1,
                text: line.to_owned(),
            };
            let mut cells = line.split('\t');
            let key = cells.next().filter(|k| !k.is_empty()).ok_or_else(fail)?;
            let since = cells
                .next()
                .and_then(|v| v.parse::<u32>().ok())
                .ok_or_else(fail)?;
            let path = cells.next().filter(|p| !p.is_empty()).ok_or_else(fail)?;
            let kind = cells.next().and_then(RowKind::parse).ok_or_else(fail)?;
            let parent = cells.next() == Some("parent");
            let row = Row {
                key: key.to_owned(),
                since,
                path: path.to_owned(),
                kind,
                parent,
            };
            if kind.resolves() {
                if parent {
                    parent_keys.insert(row.key.clone());
                }
                for version in since..=LAYOUT_VERSION {
                    paths.insert((version, row.key.clone()), row.path.clone());
                }
            }
            rows.push(row);
        }
        Ok(Self {
            rows,
            paths,
            parent_keys,
        })
    }

    /// Every row, in table order.
    #[must_use]
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// The path `key` has in layout `version`, as the table writes it.
    #[must_use]
    pub fn path_at(&self, version: u32, key: &str) -> Option<&str> {
        self.paths
            .get(&(version, key.to_owned()))
            .map(String::as_str)
    }

    /// Whether an item's agent reads `key` from the shift it works for.
    #[must_use]
    pub fn reads_from_parent(&self, key: &str) -> bool {
        self.parent_keys.contains(key)
    }
}

/// What the layout needs to know about a state folder. Paths are relative to it.
pub trait StateView {
    /// The first line of `state-version`, when it is a regular file that can be read.
    fn state_version_line(&self) -> Option<String>;
    /// The names of the real folders (not links) directly inside `rel`.
    fn folders(&self, rel: &str) -> Vec<String>;
    /// Whether `rel` is a real folder, not a link.
    fn is_folder(&self, rel: &str) -> bool;
    /// The text of `rel`, when it is a regular file, not a link.
    fn read_text(&self, rel: &str) -> Option<String>;
}

/// The layout a state folder uses: its `state-version` when this runtime knows it, 1 for version
/// 1, a legacy folder or a marker that cannot be read; a newer marker reads as the newest layout.
#[must_use]
pub fn layout_version(view: &dyn StateView) -> u32 {
    let line = view.state_version_line().unwrap_or_default();
    let line = crate::line_ends::bare(&line);
    let well_formed = !line.is_empty()
        && line.bytes().all(|b| b.is_ascii_digit())
        && !(line.len() > 1 && line.starts_with('0'))
        && line.len() < 9;
    let version = if well_formed {
        line.parse::<u32>().unwrap_or(1)
    } else {
        1
    };
    version.clamp(1, LAYOUT_VERSION)
}

/// The folder that holds the live shifts of this state folder.
#[must_use]
pub fn shifts_folder(view: &dyn StateView) -> &'static str {
    shifts_folder_at(layout_version(view))
}

/// A name a shift folder may have: one path segment, not hidden.
#[must_use]
pub fn shift_name_ok(name: &str) -> bool {
    !(name.is_empty()
        || name.starts_with('.')
        || name.contains('/')
        || name.contains('\\')
        || name.contains('\n'))
}

/// Whether `n` numbers a candidate or a Judge: one to three digits, no leading zero.
#[must_use]
pub fn agent_number_ok(n: &str) -> bool {
    !n.is_empty() && n.len() <= 3 && !n.starts_with('0') && n.bytes().all(|b| b.is_ascii_digit())
}

/// Whether `role` is one an agent's folder is named for: `builder`, `review` and `review<n>` from
/// the second review on, the Builder of one candidate of a competition, `builder<n>`, or one of its
/// Judges, `judge<n>`.
#[must_use]
pub fn agent_role_ok(role: &str) -> bool {
    use crate::shift_records::{BUILDER, JUDGE, REVIEW};
    let numbered = |word: &str| role.strip_prefix(word).is_some_and(agent_number_ok);
    let later_review = numbered(REVIEW) && role.strip_prefix(REVIEW) != Some("1");
    role == BUILDER || role == REVIEW || later_review || numbered(BUILDER) || numbered(JUDGE)
}

/// Every shift name, in byte order: each folder under the shifts folder, and each agent kept
/// inside a shift at `<shift>/agents/<role>-<item>/`, named `<shift>-<role>-<item>`.
#[must_use]
pub fn shifts(view: &dyn StateView) -> Vec<String> {
    let version = layout_version(view);
    let root = shifts_folder_at(version);
    let agents = agents_folder_at(version);
    let mut names = BTreeSet::new();
    for shift in view.folders(root) {
        if !shift_name_ok(&shift) {
            continue;
        }
        for agent in view.folders(&format!("{root}/{shift}/{agents}")) {
            let Some((role, item)) = agent.split_once('-') else {
                continue;
            };
            if agent_role_ok(role) && crate::punch::is_item_id(item) {
                names.insert(format!("{shift}-{agent}"));
            }
        }
        names.insert(shift);
    }
    names.into_iter().collect()
}

/// The agents of the shift `parent`, as their own records name it, in byte order. Those kept inside
/// another shift are its own, so their records are not read.
#[must_use]
pub fn agents_of(table: &LayoutTable, view: &dyn StateView, parent: &str) -> Vec<String> {
    let version = layout_version(view);
    let Some(record) = table.path_at(version, AGENT_RECORD) else {
        return Vec::new();
    };
    let record = shift_tail(record).unwrap_or(record);
    let root = shifts_folder_at(version);
    let inside = format!("{root}/{parent}/{}", agents_folder_at(version));
    let of_this = |dir: &str| {
        let text = view.read_text(&format!("{dir}/{record}"));
        text.and_then(|text| record_field(&text, "parent"))
            .as_deref()
            == Some(parent)
    };
    let nested = view.folders(&inside).into_iter().filter(|agent| {
        let named = agent.split_once('-');
        named.is_some_and(|(role, item)| agent_role_ok(role) && crate::punch::is_item_id(item))
            && of_this(&format!("{inside}/{agent}"))
    });
    let beside = view
        .folders(root)
        .into_iter()
        .filter(|name| shift_name_ok(name) && of_this(&format!("{root}/{name}")));
    let named = nested.map(|agent| format!("{parent}-{agent}"));
    named
        .chain(beside)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// One `field=value` line of an agent's record.
fn record_field(record: &str, field: &str) -> Option<String> {
    let prefix = format!("{field}=");
    record.lines().map(crate::line_ends::bare).find_map(|line| {
        line.strip_prefix(&prefix)
            .filter(|v| !v.is_empty())
            .map(str::to_owned)
    })
}

/// The folder of the shift `name`, relative to the state folder: `shifts/<name>`, or for an
/// item's agent `shifts/<parent>/agents/<role>-<item>` when that folder exists.
#[must_use]
pub fn shift_dir(view: &dyn StateView, name: &str) -> Option<String> {
    shift_dir_at(view, layout_version(view), name)
}

/// [`shift_dir`] in a state folder known to be of layout `version`.
fn shift_dir_at(view: &dyn StateView, version: u32, name: &str) -> Option<String> {
    if !shift_name_ok(name) {
        return None;
    }
    let root = shifts_folder_at(version);
    let top = format!("{root}/{name}");
    if view.is_folder(&top) {
        return Some(top);
    }
    let (rest, item) = name.rsplit_once('-')?;
    if !crate::punch::is_item_id(item) {
        return None;
    }
    let (parent, role) = rest.rsplit_once('-')?;
    if !agent_role_ok(role) || !shift_name_ok(parent) {
        return None;
    }
    let nested = format!(
        "{root}/{parent}/{}/{role}-{item}",
        agents_folder_at(version)
    );
    view.is_folder(&nested).then_some(nested)
}

/// The shift a per-shift key resolves in: `named` when it is a shift folder name, else the only
/// shift. The agents that work for it, which are kept inside it, are no further shifts.
#[must_use]
pub fn selected_shift(view: &dyn StateView, named: Option<&str>) -> Option<String> {
    if let Some(name) = named.filter(|n| !n.is_empty()) {
        return shift_name_ok(name).then(|| name.to_owned());
    }
    let mut own = view
        .folders(shifts_folder(view))
        .into_iter()
        .filter(|name| shift_name_ok(name));
    match (own.next(), own.next()) {
        (Some(only), None) => Some(only),
        _ => None,
    }
}

/// Resolves keys to paths for one state folder.
pub struct Layout<'a> {
    pub table: &'a LayoutTable,
    pub view: &'a dyn StateView,
    /// The shift the caller names, as `NIGHTSHIFT_SHIFT` does.
    pub named_shift: Option<&'a str>,
}

impl Layout<'_> {
    /// One `field=value` line of an agent's record.
    #[must_use]
    pub fn agent_field(&self, shift: &str, field: &str) -> Option<String> {
        let record = self
            .table
            .path_at(layout_version(self.view), AGENT_RECORD)?;
        let dir = shift_dir(self.view, shift)?;
        let rel = format!("{dir}/{}", shift_tail(record).unwrap_or(record));
        let text = self.view.read_text(&rel)?;
        record_field(&text, field)
    }

    /// The path of `key` relative to the state folder, `instance` filling a family's `*`.
    #[must_use]
    pub fn relative(&self, key: &str, instance: &str) -> Option<String> {
        let version = layout_version(self.view);
        let mut rel = self.table.path_at(version, key)?.to_owned();
        if let Some(tail) = shift_tail(&rel) {
            let tail = tail.to_owned();
            let mut shift = selected_shift(self.view, self.named_shift)
                .unwrap_or_else(|| UNNAMED_SHIFT.to_owned());
            if self.table.reads_from_parent(key) && shift != UNNAMED_SHIFT {
                if let Some(parent) = self
                    .agent_field(&shift, "parent")
                    .filter(|p| shift_name_ok(p))
                {
                    shift = parent;
                }
            }
            rel = match shift_dir_at(self.view, version, &shift).filter(|_| shift != UNNAMED_SHIFT)
            {
                Some(dir) => format!("{dir}/{tail}"),
                None => format!("{}/{shift}/{tail}", shifts_folder_at(version)),
            };
        }
        if let Some(at) = rel.find('*') {
            rel.replace_range(at..=at, instance);
        }
        Some(rel)
    }
}

/// The path of the records folder called `records` in the workspace written as `ws`. One outside
/// the workspace is called by its full path already.
#[must_use]
pub fn records_in(ws: &str, records: &str) -> String {
    if is_absolute(records) {
        records.to_owned()
    } else {
        format!("{ws}/{records}")
    }
}

/// The two folders a session prompt names paths from.
struct Home<'a> {
    ws: &'a str,
    /// The records folder's full path.
    records: String,
    /// The name the project gives the records folder, when it is not the default one.
    own: Option<&'a str>,
}

/// Where a line names the records folder.
struct Named {
    at: usize,
    len: usize,
    /// It is written with its full path.
    full: bool,
}

/// Whether `c` goes on a name.
fn in_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || "._-".contains(c)
}

/// Whether a name goes on in `rest`. A dot that no name follows ends the sentence, not the name.
fn name_goes_on(rest: &str) -> bool {
    rest.trim_start_matches('.').starts_with(in_name)
}

/// Whether a path goes on from the end of `before`.
fn goes_on(before: &str) -> bool {
    before.ends_with(|c: char| in_name(c) || matches!(c, '/' | '\\'))
}

impl Home<'_> {
    /// `prefix` without the project's folder at its end, written in full or as `.`.
    fn before_project<'p>(&self, prefix: &'p str) -> Option<&'p str> {
        let folder = prefix.strip_suffix(['/', '\\'])?;
        folder
            .strip_suffix(self.ws)
            .or_else(|| folder.strip_suffix('.'))
            .filter(|before| !goes_on(before))
    }

    /// The first path of the records in `line`: one that opens with the default name, as a path
    /// kept in a text always does, or with the project's own name for the folder.
    fn first_in(&self, line: &str) -> Option<Named> {
        let find = |name: &str, whole: bool, full: bool| {
            line.match_indices(name)
                .map(|(at, _)| at)
                .find(|&at| {
                    line[at + name.len()..].starts_with(['/', '\\'])
                        && !(whole && goes_on(&line[..at]))
                })
                .map(|at| Named {
                    at,
                    len: name.len(),
                    full,
                })
        };
        let default = find(STATE_FOLDER, false, false);
        let Some(own) = self.own else {
            return default;
        };
        [
            find(&self.records, true, true),
            find(own, true, false),
            default,
        ]
        .into_iter()
        .flatten()
        .min_by_key(|named| named.at)
    }
}

/// A text an owner wrote for a session prompt, with `$NIGHTSHIFT_WORKSPACE` and `$NS` filled in and
/// every path of the records written for an older layout moved to where this layout keeps it.
/// `records` is the records folder's name, and a path that opens with the default name leads there
/// too. A path already absolute is left as written; a per-shift path is named inside `shift`, and
/// left as written with no shift. Lines are joined, as the prompt is one line.
#[must_use]
pub fn expand_injected(
    table: &LayoutTable,
    ws: &str,
    records: &str,
    version: u32,
    shift: &str,
    text: &str,
) -> String {
    if ws.is_empty() {
        return text.to_owned();
    }
    let home = Home {
        ws,
        records: records_in(ws, records),
        own: (records != STATE_FOLDER).then_some(records),
    };
    let text = text
        .replace("$NIGHTSHIFT_WORKSPACE", ws)
        .replace("$NS", &home.records);
    let rows = shift_paths(table, shift);
    let mut moves = moves(&rows, version);
    moves.extend(list_names(&rows, version));
    let mut out = String::new();
    for line in text.split('\n') {
        expand_line(line, &home, &moves, &mut out);
    }
    out
}

/// Every layout path that resolves, as `(key, since, path)`, a per-shift path named inside
/// `shift`; with no shift a per-shift path is `None`, as it has no one place, and patterns are
/// always left out.
fn shift_paths(table: &LayoutTable, shift: &str) -> Vec<(String, u32, Option<String>)> {
    let mut rows: Vec<(String, u32, Option<String>)> = Vec::new();
    for row in table.rows().iter().filter(|r| r.kind.resolves()) {
        let path = if let Some(tail) = shift_tail(&row.path) {
            (!shift.is_empty()).then(|| format!("{}/{shift}/{tail}", shifts_folder_at(row.since)))
        } else {
            Some(row.path.clone())
        };
        if path.as_deref().is_some_and(|p| p.contains('*')) {
            continue;
        }
        rows.push((row.key.clone(), row.since, path));
    }
    rows
}

/// The parts of the shift's punch list by the names they have in its folder, and where layout
/// `version` keeps them: an earlier one holds them in one file.
fn list_names(
    rows: &[(String, u32, Option<String>)],
    version: u32,
) -> impl Iterator<Item = (&str, &str)> {
    let kept = move |key: &str| {
        rows.iter()
            .filter(|(k, since, _)| k == key && *since <= version)
            .max_by_key(|(_, since, _)| *since)
            .and_then(|(_, _, path)| path.as_deref())
    };
    let list = kept("punch-list");
    [
        (CONTRACT_FILE, list),
        (ITEMS_FOLDER, kept("shift-items").or(list)),
        (GATES_FILE, kept("shift-gates").or(list)),
    ]
    .into_iter()
    .filter_map(|(name, to)| Some((name, to?)))
}

/// Each older path and where layout `version` keeps it, the longest first so a file is never
/// read as the folder it sits in. A key whose newest place belongs to a shift none is named for
/// stays where it is written, even inside a folder that moved.
fn moves(rows: &[(String, u32, Option<String>)], version: u32) -> Vec<(&str, &str)> {
    let mut best: HashMap<&str, (Option<&str>, u32)> = HashMap::new();
    for (key, since, path) in rows {
        if *since <= version && best.get(key.as_str()).is_none_or(|(_, v)| since >= v) {
            best.insert(key, (path.as_deref(), *since));
        }
    }
    let mut moves: Vec<(&str, &str)> = rows
        .iter()
        .filter_map(|(key, _, path)| {
            let (to, _) = best.get(key.as_str())?;
            let from = path.as_deref()?;
            // With no place to go, the path stays, matched before the folder it sits in.
            let to = to.unwrap_or(from);
            (from != to || best.get(key.as_str()).is_some_and(|(t, _)| t.is_none()))
                .then_some((from, to))
        })
        .collect();
    moves.sort_by_key(|m| std::cmp::Reverse(m.0.len()));
    moves
}

/// One line with every relative path of the records made absolute and moved where the layout keeps
/// it.
fn expand_line(line: &str, home: &Home<'_>, moves: &[(&str, &str)], out: &mut String) {
    let mut s = line;
    while let Some(named) = home.first_in(s) {
        let (prefix, rest) = s.split_at(named.at);
        let (folder, rest) = rest.split_at(named.len);
        let (sep, rest) = rest.split_at(1);
        // The default name in the project's folder leads to the folder the project keeps instead.
        let in_project = home
            .own
            .filter(|_| !named.full)
            .and_then(|_| home.before_project(prefix));
        if let Some(before) = in_project {
            out.push_str(before);
            out.push_str(&home.records);
        } else {
            out.push_str(prefix);
            let absolute = named.full || prefix.ends_with(['/', '\\']);
            out.push_str(if absolute { folder } else { &home.records });
        }
        out.push_str(sep);
        s = rest;
        if let Some((from, to)) = moves
            .iter()
            .find(|(from, _)| s.strip_prefix(from).is_some_and(|rest| !name_goes_on(rest)))
        {
            out.push_str(to);
            s = &s[from.len()..];
        }
    }
    out.push_str(s);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Default)]
    struct Fake {
        version: Option<String>,
        folders: Vec<String>,
        files: HashMap<String, String>,
    }

    impl StateView for Fake {
        fn state_version_line(&self) -> Option<String> {
            self.version.clone()
        }
        fn folders(&self, rel: &str) -> Vec<String> {
            let prefix = format!("{rel}/");
            let mut out: Vec<String> = self
                .folders
                .iter()
                .filter_map(|f| f.strip_prefix(&prefix))
                .filter(|rest| !rest.contains('/'))
                .map(str::to_owned)
                .collect();
            out.sort();
            out
        }
        fn is_folder(&self, rel: &str) -> bool {
            self.folders.iter().any(|f| f == rel)
        }
        fn read_text(&self, rel: &str) -> Option<String> {
            self.files.get(rel).cloned()
        }
    }

    const TABLE: &str = "punch-list\t0\tpunch-list.md\tfile\n\
        punch-list\t3\truns/*/punch-list.md\tfile\tparent\n\
        punch-list\t4\tshifts/*/punch-list.md\tfile\tparent\n\
        armed\t3\truns/*/run/.shift-armed\tfile\n\
        armed\t4\tshifts/*/runtime/.shift-armed\tfile\n\
        usage\t3\truns/*/run/usage-*/\tdir\n\
        usage\t4\tshifts/*/runtime/usage-*/\tdir\n\
        agent\t3\truns/*/run/helper\tfile\n\
        agent\t4\tshifts/*/runtime/agent\tfile\n\
        plan-list\t4\tplans/*/punch-list.md\tfile\n\
        note\t0\trules.json#note\tfield\n";

    fn table() -> LayoutTable {
        LayoutTable::parse(TABLE).expect("the test table reads")
    }

    fn at(version: &str, folders: &[&str]) -> Fake {
        Fake {
            version: Some(version.into()),
            folders: folders.iter().map(|f| (*f).to_owned()).collect(),
            ..Fake::default()
        }
    }

    #[test]
    fn the_agents_of_the_only_shift_leave_it_the_only_one() {
        let mut view = Fake {
            version: Some("4".to_owned()),
            folders: vec![
                "shifts/night".to_owned(),
                "shifts/night/agents/builder-ab12".to_owned(),
            ],
            ..Fake::default()
        };
        assert_eq!(selected_shift(&view, None).as_deref(), Some("night"));
        view.folders.push("shifts/day".to_owned());
        assert_eq!(selected_shift(&view, None), None);
    }

    #[test]
    fn a_prompt_leads_to_the_folder_the_records_are_in() {
        for records in ["notes", "/x/notes"] {
            let told = |text: &str| expand_injected(&table(), "/w", records, 4, "night", text);
            let list = format!("{}/shifts/night/punch-list.md", records_in("/w", records));
            for text in [
                ".nightshift/punch-list.md",
                "./.nightshift/punch-list.md",
                "$NIGHTSHIFT_WORKSPACE/.nightshift/punch-list.md",
                "$NS/punch-list.md",
                &format!("{records}/punch-list.md"),
            ] {
                assert_eq!(told(text), list, "{text}");
            }
            let beside = "my-notes/punch-list.md";
            assert_eq!(told(beside), beside);
        }
    }

    #[test]
    fn a_prompt_leads_to_the_contract_and_the_items_wherever_the_layout_keeps_them() {
        let table = LayoutTable::parse(&format!(
            "{TABLE}punch-list\t5\tshifts/*/contract.md\tfile\tparent\n\
             shift-items\t5\tshifts/*/items\tdir\tparent\n"
        ))
        .unwrap();
        let told = |version, shift, text: &str| {
            expand_injected(&table, "/w", STATE_FOLDER, version, shift, text)
        };
        let words = "Read .nightshift/contract.md, then (.nightshift/items).";
        assert_eq!(
            told(5, "night", words),
            "Read /w/.nightshift/shifts/night/contract.md, then (/w/.nightshift/shifts/night/items)."
        );
        assert_eq!(
            told(4, "night", words),
            "Read /w/.nightshift/shifts/night/punch-list.md, then (/w/.nightshift/shifts/night/punch-list.md)."
        );
        assert_eq!(
            told(5, "", words),
            "Read /w/.nightshift/contract.md, then (/w/.nightshift/items)."
        );
    }

    #[test]
    fn a_legacy_folder_reads_its_first_layout_and_a_newer_one_the_newest() {
        let mut view = Fake::default();
        assert_eq!(layout_version(&view), 1);
        view.version = Some("007".into());
        assert_eq!(layout_version(&view), 1);
        view.version = Some("9".into());
        assert_eq!(layout_version(&view), LAYOUT_VERSION);
        let t = table();
        let layout = Layout {
            table: &t,
            view: &view,
            named_shift: None,
        };
        assert_eq!(layout.relative("note", ""), None);
    }

    #[test]
    fn a_per_shift_key_resolves_in_the_only_shift_and_unnamed_among_several() {
        let mut view = at("4", &["shifts", "shifts/night"]);
        let t = table();
        let layout = Layout {
            table: &t,
            view: &view,
            named_shift: None,
        };
        assert_eq!(
            layout.relative("punch-list", "").as_deref(),
            Some("shifts/night/punch-list.md")
        );
        view.folders.push("shifts/day".into());
        let layout = Layout {
            table: &t,
            view: &view,
            named_shift: None,
        };
        assert_eq!(
            layout.relative("armed", "").as_deref(),
            Some("shifts/.unnamed/runtime/.shift-armed")
        );
        let layout = Layout {
            table: &t,
            view: &view,
            named_shift: Some("day"),
        };
        assert_eq!(
            layout.relative("usage", "s1").as_deref(),
            Some("shifts/day/runtime/usage-s1/")
        );
        assert_eq!(
            layout.relative("plan-list", "night-work").as_deref(),
            Some("plans/night-work/punch-list.md")
        );
    }

    #[test]
    fn an_agent_reads_its_shifts_contract_from_the_shift_folder() {
        let mut view = at(
            "4",
            &[
                "shifts",
                "shifts/night",
                "shifts/night/agents",
                "shifts/night/agents/builder-ab12",
            ],
        );
        view.files.insert(
            "shifts/night/agents/builder-ab12/runtime/agent".into(),
            "parent=night\nitem=ab12\n".into(),
        );
        let t = table();
        assert_eq!(
            shifts(&view),
            vec!["night".to_owned(), "night-builder-ab12".to_owned()]
        );
        let layout = Layout {
            table: &t,
            view: &view,
            named_shift: Some("night-builder-ab12"),
        };
        assert_eq!(
            layout.relative("punch-list", "").as_deref(),
            Some("shifts/night/punch-list.md")
        );
        assert_eq!(
            layout.relative("armed", "").as_deref(),
            Some("shifts/night/agents/builder-ab12/runtime/.shift-armed")
        );
    }

    #[test]
    fn a_shifts_own_record_files_directly_in_its_archive_folder() {
        assert_eq!(
            filed_rel("shifts/night/receipts/01-a.md"),
            "receipts/01-a.md"
        );
        assert_eq!(
            filed_rel("shifts/night/agents/builder-ab12/runtime/agent"),
            "agents/builder-ab12/runtime/agent"
        );
        assert_eq!(filed_rel("shifts/night"), "shifts/night");
        assert_eq!(filed_rel("inbox/snag-log.md"), "inbox/snag-log.md");
    }

    #[test]
    fn a_layout_3_folder_still_resolves_where_it_keeps_its_shifts() {
        let mut view = at(
            "3",
            &[
                "runs",
                "runs/night",
                "runs/night/helpers",
                "runs/night/helpers/review-ab12",
            ],
        );
        view.files.insert(
            "runs/night/helpers/review-ab12/run/helper".into(),
            "parent=night\n".into(),
        );
        let t = table();
        assert_eq!(shifts_folder(&view), "runs");
        let layout = Layout {
            table: &t,
            view: &view,
            named_shift: Some("night-review-ab12"),
        };
        assert_eq!(
            layout.relative("punch-list", "").as_deref(),
            Some("runs/night/punch-list.md")
        );
        assert_eq!(
            layout.relative("armed", "").as_deref(),
            Some("runs/night/helpers/review-ab12/run/.shift-armed")
        );
        assert_eq!(layout.relative("plan-list", "x"), None);
    }
}
