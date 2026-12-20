//! The rows of a decisions table, from the records under a folder: decision files, receipts that
//! name an item, and parking lots that still hold bullets. A shift's page lists open decisions first
//! and links from its inbox; the project's lists the newest first with the shift as a column. The
//! notice table lists watchman notices instead.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use nightshift_domain::decision::{is_notice_title, shown_title, PRIORITY};
use nightshift_domain::record;

use crate::labels::Labels;

/// Which page the rows are for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Run,
    Project,
}

/// Which table: decisions, or notices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Table {
    Decisions,
    Notices,
}

static DAY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[0-9]{4}-[0-9]{2}-[0-9]{2}").expect("compiles"));
static LOT_MARKER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^ *(- )?(\*\*)?(Default|Rollback):").expect("compiles"));
static LINK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[([^\]]*)\]\([^)]*\)").expect("compiles"));
static RECEIPT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(^|/)receipts/").expect("compiles"));
static RECEIPT_TAIL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"receipts/[^/]*$").expect("compiles"));
static ROOT_TAIL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(inbox/)?(decisions/[^/]*|parking-lot\.md)$").expect("compiles"));

fn cell(s: &str) -> String {
    s.replace('|', "\\|")
}

fn raw_id(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 4
        && b[0].is_ascii_lowercase()
        && b[1..]
            .iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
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
    receipt || decision || name == "parking-lot.md"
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

struct Builder<'a> {
    page: Page,
    table: Table,
    priorities: &'a Labels,
    ranked: bool,
    ordered: Vec<Row>,
    receipts: HashMap<(String, String), (String, String)>,
}

impl Builder<'_> {
    fn link(&self, text: &str, path: &str) -> String {
        let path = match self.page {
            Page::Run => path
                .strip_prefix("inbox/")
                .map_or_else(|| format!("../{path}"), str::to_owned),
            Page::Project => path.to_owned(),
        };
        // A link inside the words would end this one early.
        let text = LINK.replace_all(text, "$1");
        format!("[{}]({})", cell(&text), path.replace(' ', "%20"))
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
        if !item.is_empty() && !raw_id(item) {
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
        let shift_cell = if self.page == Page::Run {
            String::new()
        } else {
            format!("{} | ", cell(&shift))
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
        let during = if raw_id(during) { "" } else { during };
        let date: String = day.chars().take(10).collect();
        let line = format!("| {} | {} | {date} |", self.link(title, path), cell(during));
        self.place(Row {
            key: day.to_owned(),
            line,
            open: None,
        });
    }

    fn decision(&mut self, base: &Path, path: &str, root: &str) {
        let text = fs::read_to_string(base.join(path)).unwrap_or_default();
        let mut value: HashMap<String, String> = HashMap::new();
        let mut fences = 0;
        for line in text.split('\n') {
            let line = line.strip_suffix('\r').unwrap_or(line);
            if line == "---" && fences < 2 {
                fences += 1;
            } else if fences == 1 && line.contains(':') {
                let at = line.find(':').unwrap_or(0);
                let rest = line.get(at + 2..).unwrap_or_default();
                value.insert(line[..at].to_owned(), rest.to_owned());
            } else if fences == 2 && line.starts_with("# ") {
                value.insert("title".into(), line[2..].to_owned());
                break;
            }
        }
        let get = |k: &str| value.get(k).cloned().unwrap_or_default();
        let or = |a: String, b: String| if a.is_empty() { b } else { a };
        if get("kind") == "notice" || is_notice_title(&get("title")) {
            self.add_notice(
                &get("title"),
                &or(get("during"), get("item")),
                &or(get("created"), get("answered")),
                path,
            );
            return;
        }
        let (status, item, by) = (get("status"), get("item"), get("by"));
        let title = if get("title").is_empty() {
            String::new()
        } else {
            shown_title(&text)
        };
        let day = or(get("answered"), get("created"));
        self.add(
            &Decision {
                title: &title,
                status: &status,
                item: &item,
                by: &by,
                day: &day,
                priority: &get("priority"),
            },
            path,
            root,
        );
    }

    fn bullet(&mut self, text: &str, path: &str, root: &str, day: &str) {
        let title = text.find(" · ").map_or(text, |at| &text[..at]);
        if is_notice_title(title) {
            self.add_notice(title, "", day, path);
            return;
        }
        let low = text.to_lowercase();
        let has = |name: &str| low.contains(&format!(" · {name}"));
        let mut status = "open";
        if has("fixed") || has("answered") || has("accepted-tradeoff") {
            status = "approved";
        }
        if has("ignored") {
            status = "ignored";
        }
        if has("rejected-because") {
            status = "rejected";
        }
        self.add(
            &Decision {
                title,
                status,
                item: "",
                by: "",
                day,
                priority: "",
            },
            path,
            root,
        );
    }

    fn lot(&mut self, base: &Path, path: &str, root: &str) {
        let day = DAY.find(path).map_or_default(|m| m.as_str().to_owned());
        let text = fs::read_to_string(base.join(path)).unwrap_or_default();
        let mut entries: Vec<String> = Vec::new();
        let mut on = false;
        for line in text.split_terminator('\n') {
            let line = line.strip_suffix('\r').unwrap_or(line);
            if line.starts_with("---") && line[3..].chars().all(|c| c == ' ') {
                entries.clear();
                on = false;
            } else if line.starts_with("Filed:")
                || line.starts_with("- Filed:")
                || line.trim_start_matches(' ').is_empty()
                || line.starts_with('#')
            {
                on = false;
            } else if LOT_MARKER.is_match(line) {
                // A Default or Rollback line belongs to the bullet before it and adds nothing here.
            } else if let Some(entry) = line.strip_prefix("- ") {
                entries.push(entry.to_owned());
                on = true;
            } else if on {
                if let Some(last) = entries.last_mut() {
                    last.push(' ');
                    last.push_str(line.trim_start_matches(' '));
                }
            }
        }
        for entry in entries {
            self.bullet(&entry, path, root, &day);
        }
    }
}

/// Whether the decision file at `path` carries a priority.
fn has_priority(base: &Path, path: &str) -> bool {
    path.contains("inbox/decisions/")
        && fs::read_to_string(base.join(path))
            .is_ok_and(|text| !record::get(&text, PRIORITY).is_empty())
}

/// The table rows for the records under `base` at `paths`, each priority by its name in
/// `priorities` and the open ones in its order.
#[must_use]
pub fn rows(base: &Path, paths: &[String], page: Page, table: Table, priorities: &Labels) -> Rows {
    let ranked = table == Table::Decisions && paths.iter().any(|p| has_priority(base, p));
    let mut rows = Builder {
        page,
        table,
        priorities,
        ranked,
        ordered: Vec::new(),
        receipts: HashMap::new(),
    };
    let mut others = Vec::new();
    for path in paths {
        if RECEIPT.is_match(path) {
            let root = RECEIPT_TAIL.replace(path, "").into_owned();
            let stem = path.strip_suffix(".md").unwrap_or(path);
            let id = stem.rsplit('-').next().unwrap_or(stem).to_owned();
            let text = fs::read_to_string(base.join(path)).unwrap_or_default();
            let label = match text.split('\n').next().filter(|_| !text.is_empty()) {
                Some(line) => {
                    let line = line.strip_suffix('\r').unwrap_or(line);
                    line.strip_prefix("# ").unwrap_or(line).to_owned()
                }
                None => id.clone(),
            };
            rows.receipts.insert((root, id), (label, path.clone()));
            continue;
        }
        others.push(path.clone());
    }
    for path in others {
        let root = ROOT_TAIL.replace(&path, "").into_owned();
        if path.ends_with("parking-lot.md") {
            rows.lot(base, &path, &root);
        } else {
            rows.decision(base, &path, &root);
        }
    }
    Rows {
        open: rows.ordered.iter().filter_map(|r| r.open.clone()).collect(),
        lines: rows.ordered.into_iter().map(|r| r.line).collect(),
        ranked,
    }
}
