//! Where each state file sits under `.nightshift/`.
//!
//! Every path comes from `state-layout.tsv`, the table the plugin ships: a key resolves to the row
//! with the highest version at or below the workspace's own layout. Layout 3 keeps each shift in its
//! own folder, `runs/<run>/`; a helper of that shift lives in `runs/<run>/helpers/<role>-<item>/`,
//! and a helper folder already at `runs/<name>/` is still that run. A per-run key resolves inside
//! the run the caller names, else inside the only run; with several runs and none named it resolves
//! inside `runs/.unnamed/`, a folder no run is ever given, so nothing guesses between two runs.

use std::collections::{BTreeSet, HashMap, HashSet};

/// The newest layout this runtime writes.
pub const LAYOUT_VERSION: u32 = 3;

/// The folder in a project that holds its Nightshift records.
pub const STATE_FOLDER: &str = ".nightshift";
/// The file in a project folder that points at records kept in another folder.
pub const LINK_FILE: &str = ".nightshift-link";
/// The file inside a run's `evidence` folder that holds its findings, one JSON record a line.
pub const FINDINGS_FILE: &str = "findings.jsonl";
/// The file inside a run's `usage` folder that holds its usage segments.
pub const SEGMENTS_FILE: &str = "segments.tsv";
/// The file inside a run's `usage` folder that holds its tick and arm marks.
pub const MARKS_FILE: &str = "marks.tsv";
/// The file inside a run's `usage` folder that holds its pauses and their reasons.
pub const PAUSES_FILE: &str = "pauses.tsv";
/// The file inside a run's `usage` folder that holds the times work resumed.
pub const RESUMES_FILE: &str = "resumes.tsv";
/// The index of filed shifts, at the top of the archive.
pub const HISTORY_INDEX_FILE: &str = "history-index.md";
/// The index older archives kept, read when there is no history index.
pub const LEGACY_HISTORY_INDEX_FILE: &str = "index.md";
/// The heading a legacy index opens with.
pub const LEGACY_HISTORY_HEADING: &str = "# Archived shifts";
/// The folder inside the archive that holds condensed history, one file a subject.
pub const HISTORY_SUBJECTS_FOLDER: &str = "history";
/// The folder inside a shift's run folder that holds its helpers' run folders.
pub const HELPERS_FOLDER: &str = "helpers";

/// The folder a per-run key resolves in when no single run is named.
pub const UNNAMED_RUN: &str = ".unnamed";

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
    /// A per-run key a helper reads from its parent run.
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
            let line = line.strip_suffix('\r').unwrap_or(line);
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

    /// Whether a helper reads `key` from its parent run.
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
    let line = line.strip_suffix('\r').unwrap_or(&line);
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

/// A name a run folder may have: one path segment, not hidden.
#[must_use]
pub fn run_name_ok(name: &str) -> bool {
    !(name.is_empty()
        || name.starts_with('.')
        || name.contains('/')
        || name.contains('\\')
        || name.contains('\n'))
}

/// Whether `role` is one a helper's folder is named for: `helper`, `review`, or one lane of an
/// item's several attempts or of its judges, `attempt<n>` and `judge<n>`.
#[must_use]
pub fn helper_role_ok(role: &str) -> bool {
    let lane = |word: &str| {
        role.strip_prefix(word).is_some_and(|n| {
            !n.is_empty()
                && n.len() <= 3
                && !n.starts_with('0')
                && n.bytes().all(|b| b.is_ascii_digit())
        })
    };
    role == "helper" || role == "review" || lane("attempt") || lane("judge")
}

fn item_id_ok(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

/// Every run name, in byte order: each folder under `runs/`, and each helper kept inside a shift
/// at `runs/<run>/helpers/<role>-<item>/`, named `<run>-<role>-<item>`.
#[must_use]
pub fn runs(view: &dyn StateView) -> Vec<String> {
    let mut names = BTreeSet::new();
    for run in view.folders("runs") {
        if !run_name_ok(&run) {
            continue;
        }
        for helper in view.folders(&format!("runs/{run}/helpers")) {
            let Some((role, item)) = helper.split_once('-') else {
                continue;
            };
            if helper_role_ok(role) && item_id_ok(item) {
                names.insert(format!("{run}-{helper}"));
            }
        }
        names.insert(run);
    }
    names.into_iter().collect()
}

/// The folder of the run `name`, relative to the state folder: `runs/<name>`, or for a helper
/// `runs/<parent>/helpers/<role>-<item>` when that folder exists.
#[must_use]
pub fn run_dir(view: &dyn StateView, name: &str) -> Option<String> {
    if !run_name_ok(name) {
        return None;
    }
    let top = format!("runs/{name}");
    if view.is_folder(&top) {
        return Some(top);
    }
    let (rest, item) = name.rsplit_once('-')?;
    if !item_id_ok(item) {
        return None;
    }
    let (parent, role) = rest.rsplit_once('-')?;
    if !helper_role_ok(role) || !run_name_ok(parent) {
        return None;
    }
    let nested = format!("runs/{parent}/helpers/{role}-{item}");
    view.is_folder(&nested).then_some(nested)
}

/// The run a per-run key resolves in: `named` when it is a run folder name, else the only run.
#[must_use]
pub fn selected_run(view: &dyn StateView, named: Option<&str>) -> Option<String> {
    if let Some(name) = named.filter(|n| !n.is_empty()) {
        return run_name_ok(name).then(|| name.to_owned());
    }
    let all = runs(view);
    (all.len() == 1).then(|| all[0].clone())
}

/// Resolves keys to paths for one state folder.
pub struct Layout<'a> {
    pub table: &'a LayoutTable,
    pub view: &'a dyn StateView,
    /// The run the caller names, as `NIGHTSHIFT_RUN` does.
    pub named_run: Option<&'a str>,
}

impl Layout<'_> {
    /// One `field=value` line of a helper run's record.
    #[must_use]
    pub fn helper_field(&self, run: &str, field: &str) -> Option<String> {
        let record = self.table.path_at(LAYOUT_VERSION, "helper")?;
        let dir = run_dir(self.view, run)?;
        let rel = format!("{dir}/{}", record.strip_prefix("runs/*/").unwrap_or(record));
        let text = self.view.read_text(&rel)?;
        let prefix = format!("{field}=");
        text.lines()
            .map(|line| line.strip_suffix('\r').unwrap_or(line))
            .find_map(|line| {
                line.strip_prefix(&prefix)
                    .filter(|v| !v.is_empty())
                    .map(str::to_owned)
            })
    }

    /// The path of `key` relative to the state folder, `instance` filling a family's `*`.
    #[must_use]
    pub fn relative(&self, key: &str, instance: &str) -> Option<String> {
        let version = layout_version(self.view);
        let mut rel = self.table.path_at(version, key)?.to_owned();
        if let Some(tail) = rel.strip_prefix("runs/*/") {
            let tail = tail.to_owned();
            let mut run =
                selected_run(self.view, self.named_run).unwrap_or_else(|| UNNAMED_RUN.to_owned());
            if self.table.reads_from_parent(key) && run != UNNAMED_RUN {
                if let Some(parent) = self.helper_field(&run, "parent").filter(|p| run_name_ok(p)) {
                    run = parent;
                }
            }
            rel = match run_dir(self.view, &run).filter(|_| run != UNNAMED_RUN) {
                Some(dir) => format!("{dir}/{tail}"),
                None => format!("runs/{run}/{tail}"),
            };
        }
        if let Some(at) = rel.find('*') {
            rel.replace_range(at..=at, instance);
        }
        Some(rel)
    }
}

/// A text an owner wrote for a session prompt, with `$NIGHTSHIFT_WORKSPACE` and `$NS` filled in and
/// every `.nightshift/` path written for an older layout moved to where this layout keeps it. A
/// path already absolute is left as written; a per-run path is named inside `run`, and left as
/// written with no run. Lines are joined, as the prompt is one line.
#[must_use]
pub fn expand_injected(
    table: &LayoutTable,
    ws: &str,
    version: u32,
    run: &str,
    text: &str,
) -> String {
    if ws.is_empty() {
        return text.to_owned();
    }
    let text = text
        .replace("$NIGHTSHIFT_WORKSPACE", ws)
        .replace("$NS", &format!("{ws}/.nightshift"));
    let rows = run_paths(table, run);
    let moves = moves(&rows, version);
    let mut out = String::new();
    for line in text.split('\n') {
        expand_line(line, ws, &moves, &mut out);
    }
    out
}

/// Every layout path that resolves, as `(key, since, path)`, a per-run path named inside `run`;
/// per-run paths are left out with no run, and patterns always.
fn run_paths(table: &LayoutTable, run: &str) -> Vec<(String, u32, String)> {
    let mut rows: Vec<(String, u32, String)> = Vec::new();
    for row in table.rows().iter().filter(|r| r.kind.resolves()) {
        let path = if let Some(tail) = row.path.strip_prefix("runs/*/") {
            if run.is_empty() {
                continue;
            }
            format!("runs/{run}/{tail}")
        } else {
            row.path.clone()
        };
        if path.contains('*') {
            continue;
        }
        rows.push((row.key.clone(), row.since, path));
    }
    rows
}

/// Each older path and where layout `version` keeps it, the longest first so a file is never
/// read as the folder it sits in.
fn moves(rows: &[(String, u32, String)], version: u32) -> Vec<(&str, &str)> {
    let mut best: HashMap<&str, (&str, u32)> = HashMap::new();
    for (key, since, path) in rows {
        if *since <= version && best.get(key.as_str()).is_none_or(|(_, v)| since >= v) {
            best.insert(key, (path, *since));
        }
    }
    let mut moves: Vec<(&str, &str)> = rows
        .iter()
        .filter_map(|(key, _, path)| {
            let (to, _) = best.get(key.as_str())?;
            (path != to).then_some((path.as_str(), *to))
        })
        .collect();
    moves.sort_by_key(|m| std::cmp::Reverse(m.0.len()));
    moves
}

/// One line with every relative `.nightshift/` path made absolute under `ws` and moved where
/// the layout keeps it.
fn expand_line(line: &str, ws: &str, moves: &[(&str, &str)], out: &mut String) {
    let word = |c: char| c.is_ascii_alphanumeric() || "._-".contains(c);
    let mut s = line;
    while let Some(at) = s
        .find(".nightshift/")
        .into_iter()
        .chain(s.find(".nightshift\\"))
        .min()
    {
        let (prefix, rest) = s.split_at(at);
        let chunk = &rest[..".nightshift/".len()];
        let sep = &chunk[chunk.len() - 1..];
        out.push_str(prefix);
        if prefix.ends_with('/') || prefix.ends_with('\\') {
            out.push_str(chunk);
        } else {
            out.push_str(ws);
            out.push_str("/.nightshift");
            out.push_str(sep);
        }
        s = &rest[chunk.len()..];
        if let Some((from, to)) = moves.iter().find(|(from, _)| {
            s.starts_with(from) && !s[from.len()..].chars().next().is_some_and(word)
        }) {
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
        armed\t3\truns/*/run/.shift-armed\tfile\n\
        usage\t3\truns/*/run/usage-*/\tdir\n\
        helper\t3\truns/*/run/helper\tfile\n\
        note\t0\trules.json#note\tfield\n";

    fn table() -> LayoutTable {
        LayoutTable::parse(TABLE).expect("the test table reads")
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
            named_run: None,
        };
        assert_eq!(layout.relative("note", ""), None);
    }

    #[test]
    fn a_per_run_key_resolves_in_the_only_run_and_unnamed_among_several() {
        let mut view = Fake {
            version: Some("3".into()),
            ..Fake::default()
        };
        view.folders = vec!["runs".into(), "runs/night".into()];
        let t = table();
        let layout = Layout {
            table: &t,
            view: &view,
            named_run: None,
        };
        assert_eq!(
            layout.relative("punch-list", "").as_deref(),
            Some("runs/night/punch-list.md")
        );
        view.folders.push("runs/day".into());
        let layout = Layout {
            table: &t,
            view: &view,
            named_run: None,
        };
        assert_eq!(
            layout.relative("armed", "").as_deref(),
            Some("runs/.unnamed/run/.shift-armed")
        );
        let layout = Layout {
            table: &t,
            view: &view,
            named_run: Some("day"),
        };
        assert_eq!(
            layout.relative("usage", "s1").as_deref(),
            Some("runs/day/run/usage-s1/")
        );
    }

    #[test]
    fn a_helper_reads_its_parents_contract_from_the_parent_folder() {
        let mut view = Fake {
            version: Some("3".into()),
            ..Fake::default()
        };
        view.folders = vec![
            "runs".into(),
            "runs/night".into(),
            "runs/night/helpers".into(),
            "runs/night/helpers/helper-ab12".into(),
        ];
        view.files.insert(
            "runs/night/helpers/helper-ab12/run/helper".into(),
            "parent=night\nitem=ab12\n".into(),
        );
        let t = table();
        assert_eq!(
            runs(&view),
            vec!["night".to_owned(), "night-helper-ab12".to_owned()]
        );
        let layout = Layout {
            table: &t,
            view: &view,
            named_run: Some("night-helper-ab12"),
        };
        assert_eq!(
            layout.relative("punch-list", "").as_deref(),
            Some("runs/night/punch-list.md")
        );
        assert_eq!(
            layout.relative("armed", "").as_deref(),
            Some("runs/night/helpers/helper-ab12/run/.shift-armed")
        );
    }
}
