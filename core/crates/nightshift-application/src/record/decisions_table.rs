//! The rows of a decisions table, from the records under a folder: decision files, receipts that
//! name an item, and the entries parking lots still hold, each read as the record it stands for. A
//! shift's page lists open decisions first and links from its inbox; the project's lists the newest
//! first with the shift as a column. The notice table lists watchman notices instead.

use crate::system::fs;
use nightshift_domain::schedule::id_ok;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use nightshift_domain::decision::{
    answered_in, is_notice_record, is_revival_title, shown_title, standing, State, PRIORITY,
};
use nightshift_domain::layout::{LayoutTable, SHIFTS_FOLDER};
use nightshift_domain::line_ends::without_mark;
use nightshift_domain::old_list::{self, Shift, LIST};
use nightshift_domain::person::{Actor, COMPUTER};
use nightshift_domain::record;

use crate::filing::filed_shift;
use crate::rules::labels::Labels;

/// Which page the rows are for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    /// A shift's, in its inbox.
    Run,
    /// A shift's, at the top of its folder.
    Folder,
    Project,
}

/// Which table: decisions, or notices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Table {
    Decisions,
    Notices,
}

/// One record a table reads: its path, relative to the folder the table is for, and its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub path: String,
    pub text: String,
}

static LINK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[([^\]]*)\]\([^)]*\)").expect("compiles"));
static RECEIPT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(^|/)receipts/").expect("compiles"));
static RECEIPT_TAIL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"receipts/[^/]*$").expect("compiles"));
static ROOT_TAIL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(inbox/)?(decisions/[^/]*|parking-lot\.md)$").expect("compiles"));

/// The words `s` as a cell of a table holds them.
pub(crate) fn cell(s: &str) -> String {
    s.replace('|', "\\|")
}

/// The link from a cell to `path`, with the words `text`.
pub(crate) fn link(text: &str, path: &str) -> String {
    // A link inside the words would end this one early.
    let text = LINK.replace_all(text, "$1");
    format!("[{}]({})", cell(&text), path.replace(' ', "%20"))
}

/// The files a table reads in `dir`, as paths relative to `root`, into `out`; its folders go on
/// `stack`.
fn scan_dir(root: &Path, dir: &Path, stack: &mut Vec<PathBuf>, out: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            stack.push(path);
            continue;
        }
        if !kind.is_file() {
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        if is_read(&rel, &entry.file_name().to_string_lossy()) {
            out.push(rel);
        }
    }
}

/// Whether a table reads the file at `rel`, called `name`: a receipt named by an id, a decision
/// file or a parking lot.
fn is_read(rel: &str, name: &str) -> bool {
    let md = Path::new(name).extension().is_some_and(|e| e == "md");
    let receipt = rel.contains("receipts/")
        && md
        && name.len() >= 8
        && name[..name.len() - 3].chars().rev().nth(4) == Some('-');
    let decision = rel.contains("inbox/decisions/") && md;
    receipt || decision || name == LIST
}

/// The relative paths a table reads under `root`, in byte order: receipts named by an id,
/// decision files and parking lots, under each of `under`.
#[must_use]
pub fn paths(root: &Path, under: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    for start in under {
        let mut stack = vec![root.join(start)];
        while let Some(dir) = stack.pop() {
            scan_dir(root, &dir, &mut stack, &mut out);
        }
    }
    out.sort();
    out
}

/// One decision row's fields.
#[derive(Clone, Copy)]
struct Decision<'a> {
    title: &'a str,
    status: &'a str,
    item: &'a str,
    by: &'a str,
    day: &'a str,
    /// The key of its priority; empty when none is set.
    priority: &'a str,
}

/// The rows of a table, and whether any decision in it carries a priority, which gives the table
/// a column for them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rows {
    pub lines: Vec<String>,
    pub ranked: bool,
    /// The files of the open ones, in the order of their rows.
    pub open: Vec<String>,
}

/// One row: what it is ordered by, its cells, and its file when the decision is open.
struct Row {
    key: String,
    line: String,
    open: Option<String>,
}

/// One notice of a restart of the session.
struct Restart {
    title: String,
    during: String,
    day: String,
    path: String,
}

struct Builder<'a> {
    page: Page,
    table: Table,
    priorities: &'a Labels,
    ranked: bool,
    ordered: Vec<Row>,
    restarts: Vec<Restart>,
    receipts: HashMap<(String, String), (String, String)>,
}

impl Builder<'_> {
    fn link(&self, text: &str, path: &str) -> String {
        let path = match self.page {
            Page::Run => path
                .strip_prefix("inbox/")
                .map_or_else(|| format!("../{path}"), str::to_owned),
            Page::Folder | Page::Project => path.to_owned(),
        };
        link(text, &path)
    }

    fn place(&mut self, row: Row) {
        let at = self
            .ordered
            .iter()
            .position(|r| r.key < row.key)
            .unwrap_or(self.ordered.len());
        self.ordered.insert(at, row);
    }

    fn item_cell(&self, item: &str, root: &str) -> String {
        if let Some((label, path)) = self
            .receipts
            .get(&(root.to_owned(), item.to_owned()))
            .filter(|_| !item.is_empty())
        {
            return self.link(label, path);
        }
        if !item.is_empty() && !id_ok(item) {
            return cell(item);
        }
        String::new()
    }

    fn add(&mut self, d: &Decision<'_>, path: &str, root: &str) {
        let Decision {
            title,
            status,
            item,
            by,
            day,
            priority,
        } = *d;
        if title.is_empty() || self.table == Table::Notices {
            return;
        }
        // Open ones first, the most urgent of them first, then the newest. The rows sort by their
        // key downwards, so a rank counts down too.
        let open = status == "open";
        let rank = if open {
            999usize.saturating_sub(self.priorities.rank(priority))
        } else {
            0
        };
        let key = format!("{}{rank:03}{day}", u8::from(open));
        let priority = if self.ranked {
            format!("{} | ", cell(self.priorities.name(priority)))
        } else {
            String::new()
        };
        let trimmed = root.strip_suffix('/').unwrap_or(root);
        let mut shift = trimmed.rsplit('/').next().unwrap_or_default().to_owned();
        if shift.is_empty() && path.contains("inbox/decisions/") {
            "live".clone_into(&mut shift);
        }
        let shift_cell = if self.page == Page::Project {
            format!("{} | ", cell(&shift))
        } else {
            String::new()
        };
        let date: String = day.chars().take(10).collect();
        let line = format!(
            "| {} | {priority}{shift_cell}{} | {} | {} | {date} |",
            self.link(title, path),
            cell(status),
            self.item_cell(item, root),
            cell(by)
        );
        self.place(Row {
            key,
            line,
            open: (open && path.contains("inbox/decisions/")).then(|| path.to_owned()),
        });
    }

    fn add_notice(&mut self, title: &str, during: &str, day: &str, path: &str) {
        if title.is_empty() || self.table != Table::Notices {
            return;
        }
        if is_revival_title(title) {
            self.restarts.push(Restart {
                title: title.to_owned(),
                during: during.to_owned(),
                day: day.to_owned(),
                path: path.to_owned(),
            });
            return;
        }
        self.notice_row(title, during, day, path);
    }

    /// The restarts of the session as one row: how many there were, and the last of them.
    fn sum_up_restarts(&mut self) {
        self.restarts.sort_by(|a, b| a.day.cmp(&b.day));
        let count = self.restarts.len();
        let Some(last) = self.restarts.pop() else {
            return;
        };
        let title = if count == 1 {
            last.title
        } else {
            format!("The watchman brought the session back {count} times, this one last")
        };
        self.notice_row(&title, &last.during, &last.day, &last.path);
    }

    fn notice_row(&mut self, title: &str, during: &str, day: &str, path: &str) {
        let during = if id_ok(during) { "" } else { during };
        let date: String = day.chars().take(10).collect();
        let line = format!("| {} | {} | {date} |", self.link(title, path), cell(during));
        self.place(Row {
            key: day.to_owned(),
            line,
            open: None,
        });
    }

    /// The item a receipt is for, by the shift's folder and the item's id.
    fn receipt(&mut self, Source { path, text }: &Source) {
        let root = RECEIPT_TAIL.replace(path, "").into_owned();
        let stem = path.strip_suffix(".md").unwrap_or(path);
        let id = stem.rsplit('-').next().unwrap_or(stem).to_owned();
        let label = match text.split('\n').next().filter(|_| !text.is_empty()) {
            Some(line) => {
                let line = nightshift_domain::line_ends::bare(line);
                line.strip_prefix("# ").unwrap_or(line).to_owned()
            }
            None => id.clone(),
        };
        self.receipts.insert((root, id), (label, path.clone()));
    }

    fn decision(&mut self, Source { path, text }: &Source) {
        let root = ROOT_TAIL.replace(path, "");
        let value = fields_of(text);
        let get = |k: &str| value.get(k).cloned().unwrap_or_default();
        let or = |a: String, b: String| if a.is_empty() { b } else { a };
        if is_notice_record(&get("kind"), &get("title")) {
            self.add_notice(
                &get("title"),
                &or(get("during"), get("item")),
                &or(get("created"), get("answered")),
                path,
            );
            return;
        }
        let item = get("item");
        // An answer written into the words of an open record counts, as everywhere else.
        let status = match get("status") {
            status if status.is_empty() => status,
            status => match State::of(&status) {
                State::Open => standing(text).word().to_owned(),
                State::Answered => status,
                known => known.word().to_owned(),
            },
        };
        let by = or(get("by"), answered_in(text).0);
        let by = Actor::new(by, get(COMPUTER)).to_string();
        let title = if get("title").is_empty() {
            String::new()
        } else {
            shown_title(text)
        };
        let day = or(get("answered"), get("created"));
        let (priorities, priority) = (self.priorities, get(PRIORITY));
        self.add(
            &Decision {
                title: &title,
                status: &status,
                item: &item,
                by: &by,
                day: &day,
                priority: priorities.key_of(&priority).unwrap_or(&priority),
            },
            path,
            &root,
        );
    }
}

/// The fields a record states between its `---` lines, by their names in small letters, and its
/// heading as `title`.
fn fields_of(text: &str) -> HashMap<String, String> {
    let mut value: HashMap<String, String> = HashMap::new();
    let mut fences = 0;
    for line in without_mark(text).split('\n') {
        let line = nightshift_domain::line_ends::bare(line);
        if line == "---" && fences < 2 {
            fences += 1;
        } else if fences == 1 {
            if let Some((key, rest)) = line.split_once(':') {
                value.insert(key.trim().to_ascii_lowercase(), rest.trim().to_owned());
            }
        } else if fences == 2 && line.starts_with("# ") {
            value.insert("title".into(), line[2..].to_owned());
            break;
        }
    }
    value
}

/// The records under `base` at `paths`, read: of a parking lot, each entry it still holds.
#[must_use]
pub fn sources(base: &Path, paths: &[String]) -> Vec<Source> {
    sources_held(base, paths, |_| None)
}

/// As [`sources`], with the text of each record the caller has read already from `held`.
pub fn sources_held(
    base: &Path,
    paths: &[String],
    held: impl Fn(&str) -> Option<String>,
) -> Vec<Source> {
    let layout =
        crate::project::tables::layout_table().map_err(|e| format!("the layout table: {e}"));
    let mut out = Vec::new();
    for path in paths {
        let text =
            held(path).unwrap_or_else(|| crate::record::record_files::shown(&base.join(path)));
        if path.ends_with(LIST) {
            out.extend(listed(base, path, &text, layout.as_ref().copied()));
        } else {
            out.push(Source {
                path: path.clone(),
                text,
            });
        }
    }
    out
}

/// The entries the parking lot at `path`, which reads `text`, still holds, each as the record it
/// stands for.
fn listed(
    base: &Path,
    path: &str,
    text: &str,
    layout: Result<&LayoutTable, &String>,
) -> Vec<Source> {
    let undated = || old_list::entries(text, &Shift::default());
    let live = path
        .strip_prefix(SHIFTS_FOLDER)
        .is_some_and(|inside| inside.starts_with('/'));
    // An entry of a live shift gets its day when it becomes a file.
    let entries = if live {
        undated()
    } else {
        let dir = base.join(&*ROOT_TAIL.replace(path, ""));
        layout
            .map_err(Clone::clone)
            .and_then(|table| filed_shift::unfiled(table, &dir, text).map_err(|e| e.to_string()))
            .unwrap_or_else(|why| {
                eprintln!(
                    "ns: the decisions in {path} are listed without their shift's day: {why}"
                );
                undated()
            })
    };
    entries
        .iter()
        .map(|entry| Source {
            path: path.to_owned(),
            text: entry.record(),
        })
        .collect()
}

/// The table rows for the records under `base` at `paths`, each priority by its name in
/// `priorities` and the open ones in its order.
#[must_use]
pub fn rows(base: &Path, paths: &[String], page: Page, table: Table, priorities: &Labels) -> Rows {
    rows_of(&sources(base, paths), page, table, priorities)
}

/// The table rows for `sources`, as [`rows`] gives them.
#[must_use]
pub fn rows_of(sources: &[Source], page: Page, table: Table, priorities: &Labels) -> Rows {
    let (receipts, records): (Vec<&Source>, Vec<&Source>) =
        sources.iter().partition(|s| RECEIPT.is_match(&s.path));
    let ranked = table == Table::Decisions
        && records
            .iter()
            .any(|s| !record::get(&s.text, PRIORITY).is_empty());
    let mut rows = Builder {
        page,
        table,
        priorities,
        ranked,
        ordered: Vec::new(),
        restarts: Vec::new(),
        receipts: HashMap::new(),
    };
    for receipt in receipts {
        rows.receipt(receipt);
    }
    for record in records {
        rows.decision(record);
    }
    rows.sum_up_restarts();
    Rows {
        open: rows.ordered.iter().filter_map(|r| r.open.clone()).collect(),
        lines: rows.ordered.into_iter().map(|r| r.line).collect(),
        ranked,
    }
}
