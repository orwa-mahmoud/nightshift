//! History retention as rules: the kinds of history it governs, the owner's policies over them,
//! which items those policies expire, and the records an expiry, an export and a restore leave.
//! Pure logic: the caller measures each item on disk and acts on the answer.

use std::fmt::Write as _;

use serde_json::Value;
use sha2::{Digest, Sha256};

/// The kinds of history retention governs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Category {
    /// A shift folder under the archive root.
    FiledShifts,
    /// A log a program writes: the scheduled starts', kept outside any shift until the owner clears
    /// it, and those inside a filed shift.
    RuntimeLogs,
    /// One item's evidence inside a filed shift.
    Evidence,
    /// One receipt inside a filed shift.
    Receipts,
    /// One file of the condensed history beside the history index.
    HistoryDetail,
}

impl Category {
    pub const ALL: [Self; 5] = [
        Self::FiledShifts,
        Self::RuntimeLogs,
        Self::Evidence,
        Self::Receipts,
        Self::HistoryDetail,
    ];

    /// The category as the rules file and the app name it.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::FiledShifts => "filedShifts",
            Self::RuntimeLogs => "runtimeLogs",
            Self::Evidence => "evidence",
            Self::Receipts => "receipts",
            Self::HistoryDetail => "historyDetail",
        }
    }

    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.word() == word)
    }
}

/// The two day settings that stand beside the policies, and the category each governs.
pub const DAY_SETTINGS: [(&str, Category); 2] = [
    ("runtimeLogDays", Category::RuntimeLogs),
    ("archiveDays", Category::FiledShifts),
];

/// The keys the rules file's `retention` block may hold.
pub const BLOCK_KEYS: [&str; 5] = [
    "runtimeLogDays",
    "archiveDays",
    "policies",
    "exclude",
    "pin",
];

/// The fields one policy may hold.
const POLICY_FIELDS: [&str; 5] = ["category", "scope", "maxAgeDays", "maxBytes", "maxCount"];

/// One limit the owner set: by age, total size or count, over one category, within a scope.
/// Zero keeps indefinitely.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Policy {
    /// How a preview names it: `archiveDays`, or `policies[2]` for the third policy.
    pub name: String,
    pub category: Category,
    /// A pattern over paths under the state folder; `None` covers the whole category.
    pub scope: Option<String>,
    pub max_age_days: u64,
    pub max_bytes: u64,
    pub max_count: u64,
}

impl Policy {
    /// The policy one of the day settings is: an age limit over its category.
    #[must_use]
    pub fn day_setting(name: &str, category: Category, days: u64) -> Self {
        Self {
            name: name.to_owned(),
            category,
            scope: None,
            max_age_days: days,
            max_bytes: 0,
            max_count: 0,
        }
    }

    /// One of its limits as a preview names it: `archiveDays=30`, `policies[0].maxCount=3`.
    fn label(&self, field: &str, value: u64) -> String {
        if self.name.contains('[') {
            format!("{}.{field}={value}", self.name)
        } else {
            format!("{}={value}", self.name)
        }
    }
}

/// Why something of the rules file's `retention.policies` list is not applied. `field` is its place
/// there, as `retention.policies[0].maxCount`, and `value` what it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unapplied {
    /// It is not a list, so no policy applies.
    NotAList,
    /// The entry is not an object, so it is no policy.
    NotAPolicy { field: String },
    /// No policy has such a field.
    UnknownField { field: String },
    /// The policy names no category, so it does not apply.
    NotACategory { field: String, value: String },
    /// The policy's scope is no path pattern, so it does not apply.
    NotAPattern { field: String, value: String },
    /// The limit is not a whole number, so it keeps everything.
    NotANumber { field: String, value: String },
}

/// The policies the rules file's `retention.policies` list holds, and one problem for each entry
/// or field that is not applied, saying why. A limit that cannot be read keeps everything.
#[must_use]
pub fn read_policies(text: &str) -> (Vec<Policy>, Vec<Unapplied>) {
    let mut problems = Vec::new();
    let Ok(Value::Array(entries)) = serde_json::from_str::<Value>(text) else {
        return (Vec::new(), vec![Unapplied::NotAList]);
    };
    let mut out = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        let name = format!("policies[{index}]");
        let at = |field: &str| format!("retention.{name}.{field}");
        let Some(fields) = entry.as_object() else {
            problems.push(Unapplied::NotAPolicy {
                field: format!("retention.{name}"),
            });
            continue;
        };
        for key in fields
            .keys()
            .filter(|k| !POLICY_FIELDS.contains(&k.as_str()))
        {
            problems.push(Unapplied::UnknownField { field: at(key) });
        }
        let word = fields.get("category").and_then(Value::as_str).unwrap_or("");
        let Some(category) = Category::parse(word) else {
            problems.push(Unapplied::NotACategory {
                field: at("category"),
                value: format!("{word:?}"),
            });
            continue;
        };
        let scope = match fields.get("scope") {
            None => None,
            Some(Value::String(s)) if s.is_empty() || s == "*" => None,
            Some(Value::String(s)) => Some(s.clone()),
            Some(other) => {
                problems.push(Unapplied::NotAPattern {
                    field: at("scope"),
                    value: other.to_string(),
                });
                continue;
            }
        };
        let mut limit = |field: &str| match fields.get(field) {
            None => 0,
            Some(v) => v.as_u64().unwrap_or_else(|| {
                problems.push(Unapplied::NotANumber {
                    field: at(field),
                    value: v.to_string(),
                });
                0
            }),
        };
        let (max_age_days, max_bytes, max_count) =
            (limit("maxAgeDays"), limit("maxBytes"), limit("maxCount"));
        out.push(Policy {
            name,
            category,
            scope,
            max_age_days,
            max_bytes,
            max_count,
        });
    }
    (out, problems)
}

/// A path pattern as the rules write it, relative to the records folder: a leading `./` or default
/// name of that folder and a trailing `/` say nothing more.
fn pattern_text(pattern: &str) -> &str {
    let mut p = pattern.trim();
    while let Some(rest) = p.strip_prefix("./") {
        p = rest;
    }
    let p = p
        .strip_prefix(crate::layout::STATE_FOLDER)
        .and_then(|r| r.strip_prefix('/'))
        .unwrap_or(p);
    p.trim_end_matches('/')
}

/// Whether `pattern` matches `text` whole, `*` standing for any run of characters.
fn glob(pattern: &[u8], text: &[u8]) -> bool {
    let (mut p, mut t) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while t < text.len() {
        if p < pattern.len() && pattern[p] == b'*' {
            star = Some((p, t));
            p += 1;
        } else if p < pattern.len() && pattern[p] == text[t] {
            p += 1;
            t += 1;
        } else if let Some((sp, st)) = star {
            p = sp + 1;
            t = st + 1;
            star = Some((sp, st + 1));
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|c| *c == b'*')
}

/// Whether `pattern` names `rel`, a path under the state folder, or a folder that holds it.
#[must_use]
pub fn names(pattern: &str, rel: &str) -> bool {
    let p = pattern_text(pattern).as_bytes();
    if p.is_empty() {
        return false;
    }
    glob(p, rel.as_bytes())
        || rel
            .match_indices('/')
            .any(|(i, _)| glob(p, &rel.as_bytes()[..i]))
}

/// One item a category holds, as measured on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item<'a> {
    /// Its path under the state folder.
    pub rel: &'a str,
    pub category: Category,
    pub bytes: u64,
    /// Whole days old; `None` when its age cannot be told, which no age limit expires.
    pub age_days: Option<u64>,
}

/// A limit of the policy named `policy` that an item is past, and what it `keeps`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Past {
    /// It is `days` old.
    Age {
        policy: String,
        days: u64,
        keeps: u64,
    },
    /// It is `number` from the newest.
    Count {
        policy: String,
        number: u64,
        keeps: u64,
    },
    /// It and everything newer take `total` bytes.
    Size {
        policy: String,
        total: u64,
        keeps: u64,
    },
}

/// Why the policies expire an item: each limit that does, by its rule and by what it is past.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Expiry {
    pub rules: Vec<String>,
    pub past: Vec<Past>,
}

/// Which of `items` the `policies` expire. Each policy counts and sizes its own category within
/// its scope, newest first, and an item of unknown age counts as the newest; an item is expired
/// when any limit that applies expires it, so the strictest one decides.
#[must_use]
pub fn expire(items: &[Item<'_>], policies: &[Policy]) -> Vec<Option<Expiry>> {
    let mut out: Vec<Option<Expiry>> = vec![None; items.len()];
    for policy in policies {
        let mut total: u64 = 0;
        for (rank, i) in newest_first(items, policy).into_iter().enumerate() {
            let item = &items[i];
            total = total.saturating_add(item.bytes);
            let number = u64::try_from(rank).unwrap_or(u64::MAX).saturating_add(1);
            for (rule, past) in policy.hits(item.age_days, number, total) {
                let e = out[i].get_or_insert_with(Expiry::default);
                e.rules.push(rule);
                e.past.push(past);
            }
        }
    }
    out
}

/// The items a policy covers, by index, newest first: an item of unknown age counts as the
/// newest, and items of one age go by path.
fn newest_first(items: &[Item<'_>], policy: &Policy) -> Vec<usize> {
    let mut scoped: Vec<usize> = (0..items.len())
        .filter(|&i| {
            items[i].category == policy.category
                && policy
                    .scope
                    .as_deref()
                    .is_none_or(|s| names(s, items[i].rel))
        })
        .collect();
    scoped.sort_by(|&a, &b| {
        items[a]
            .age_days
            .unwrap_or(0)
            .cmp(&items[b].age_days.unwrap_or(0))
            .then_with(|| items[b].rel.cmp(items[a].rel))
    });
    scoped
}

impl Policy {
    /// Each limit of this policy that expires an item `age` days old, `number` from the newest,
    /// with `total` bytes counting everything newer: its rule and what the item is past.
    fn hits(&self, age: Option<u64>, number: u64, total: u64) -> Vec<(String, Past)> {
        let mut hits = Vec::new();
        let policy = || self.name.clone();
        if let Some(days) = age.filter(|a| self.max_age_days > 0 && *a >= self.max_age_days) {
            hits.push((
                self.label("maxAgeDays", self.max_age_days),
                Past::Age {
                    policy: policy(),
                    days,
                    keeps: self.max_age_days,
                },
            ));
        }
        if self.max_count > 0 && number > self.max_count {
            hits.push((
                self.label("maxCount", self.max_count),
                Past::Count {
                    policy: policy(),
                    number,
                    keeps: self.max_count,
                },
            ));
        }
        if self.max_bytes > 0 && total > self.max_bytes {
            hits.push((
                self.label("maxBytes", self.max_bytes),
                Past::Size {
                    policy: policy(),
                    total,
                    keeps: self.max_bytes,
                },
            ));
        }
        hits
    }
}

/// The file inside an export that lists every file it holds with its SHA-256 digest.
pub const MANIFEST_FILE: &str = "MANIFEST.sha256";

/// The lowercase hex SHA-256 of `bytes`.
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(64);
    for b in Sha256::digest(bytes) {
        crate::put!(out, "{b:02x}");
    }
    out
}

/// Whether `rel` may name a file inside an export: relative, every part a plain name, no line
/// break or other control character.
#[must_use]
pub fn safe_member(rel: &str) -> bool {
    !rel.is_empty()
        && !crate::path_text::is_absolute(rel)
        && !rel.chars().any(char::is_control)
        && rel
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
        && rel != MANIFEST_FILE
}

/// A manifest of `(digest, path)` pairs, one `digest  path` line each, by path.
#[must_use]
pub fn manifest(entries: &[(String, String)]) -> String {
    let mut sorted: Vec<&(String, String)> = entries.iter().collect();
    sorted.sort_by(|a, b| a.1.as_bytes().cmp(b.1.as_bytes()));
    let mut out = String::new();
    for (digest, rel) in sorted {
        crate::put!(out, "{digest}  {rel}\n");
    }
    out
}

/// The `(digest, path)` pairs a manifest lists.
///
/// # Errors
/// A line that is not a SHA-256 digest and a safe path, or a path listed twice; the message names
/// the line.
pub fn read_manifest(text: &str) -> Result<Vec<(String, String)>, String> {
    let mut out: Vec<(String, String)> = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let (digest, rel) = line
            .split_once("  ")
            .ok_or_else(|| format!("manifest line {} is not `digest  path`", n + 1))?;
        if digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!("manifest line {} holds no SHA-256 digest", n + 1));
        }
        if !safe_member(rel) {
            return Err(format!(
                "manifest line {} names {rel:?}, a path an export never holds",
                n + 1
            ));
        }
        if out.iter().any(|(_, r)| r == rel) {
            return Err(format!("manifest line {} lists {rel} a second time", n + 1));
        }
        out.push((digest.to_ascii_lowercase(), rel.to_owned()));
    }
    Ok(out)
}

/// What tells one state of an item from another: each file's path, size and modification time.
#[must_use]
pub fn fingerprint(files: &[(String, u64, u128)]) -> String {
    let mut text = String::new();
    let mut sorted: Vec<&(String, u64, u128)> = files.iter().collect();
    sorted.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    for (rel, size, modified) in sorted {
        crate::put!(text, "{rel}\t{size}\t{modified}\n");
    }
    sha256_hex(text.as_bytes())[..16].to_owned()
}

/// The file at the top of the archive root that records every expiry, skip, export and restore.
pub const LOG_FILE: &str = "retention-log.md";
/// The heading a new retention log opens with.
pub const LOG_HEADING: &str = "# Retention log";
/// What separates the fields of one log line.
const LOG_SEPARATOR: &str = " · ";

/// What one line of the retention log records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Logged {
    /// Removed by the owner's approval, because a policy expired it.
    Expired,
    /// Approved, and already gone before the apply: missing, not expired.
    Missing,
    /// Approved, and left: it changed, became unsafe or could not be removed.
    Skipped,
    /// Written to a verified export.
    Exported,
    /// Put back from a verified export.
    Restored,
}

impl Logged {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Expired => "expired",
            Self::Missing => "missing",
            Self::Skipped => "skipped",
            Self::Exported => "exported",
            Self::Restored => "restored",
        }
    }

    fn parse(word: &str) -> Option<Self> {
        [
            Self::Expired,
            Self::Missing,
            Self::Skipped,
            Self::Exported,
            Self::Restored,
        ]
        .into_iter()
        .find(|l| l.word() == word)
    }
}

/// One line of the retention log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogLine {
    pub at: String,
    pub what: Logged,
    /// The path under the state folder it is about.
    pub path: String,
    pub detail: String,
}

/// The log line for `line`.
#[must_use]
pub fn log_line(line: &LogLine) -> String {
    format!(
        "- {}{LOG_SEPARATOR}{}{LOG_SEPARATOR}{}{LOG_SEPARATOR}{}\n",
        line.at,
        line.what.word(),
        line.path,
        line.detail
    )
}

/// Every line a retention log's text records, in order; any other line is the owner's own.
#[must_use]
pub fn read_log(text: &str) -> Vec<LogLine> {
    text.lines()
        .filter_map(|l| {
            let mut parts = l.strip_prefix("- ")?.splitn(4, LOG_SEPARATOR);
            let at = parts.next()?.to_owned();
            let what = Logged::parse(parts.next()?)?;
            let path = parts.next()?.to_owned();
            let detail = parts.next().unwrap_or("").to_owned();
            Some(LogLine {
                at,
                what,
                path,
                detail,
            })
        })
        .collect()
}

/// An export's detail on a log line: the item's fingerprint, the archive's size and digest, and
/// its path.
#[must_use]
pub fn export_detail(fingerprint: &str, bytes: u64, digest: &str, archive: &str) -> String {
    format!("{fingerprint}{LOG_SEPARATOR}{bytes}{LOG_SEPARATOR}{digest}{LOG_SEPARATOR}{archive}")
}

/// The fingerprint, archive size, archive digest and archive path an export's detail holds.
#[must_use]
pub fn read_export_detail(detail: &str) -> Option<(&str, u64, &str, &str)> {
    let mut parts = detail.splitn(4, LOG_SEPARATOR);
    let fingerprint = parts.next()?;
    let bytes = parts.next()?.parse().ok()?;
    let digest = parts.next()?;
    let archive = parts.next()?;
    Some((fingerprint, bytes, digest, archive))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(rel: &str, category: Category, bytes: u64, age: Option<u64>) -> Item<'_> {
        Item {
            rel,
            category,
            bytes,
            age_days: age,
        }
    }

    #[test]
    fn a_pattern_names_the_path_and_everything_under_it() {
        assert!(names("archive/2024-*", "archive/2024-01-01"));
        assert!(names(
            ".nightshift/archive/2024-01-01/",
            "archive/2024-01-01/receipts/a.md"
        ));
        assert!(names("*/receipts/*.md", "archive/x/receipts/a.md"));
        assert!(!names("archive/2024", "archive/2024-01-01"));
        assert!(!names("", "archive/2024-01-01"));
    }

    #[test]
    fn the_strictest_limit_decides_and_zero_keeps_everything() {
        let items = [
            item("archive/a", Category::FiledShifts, 10, Some(40)),
            item("archive/b", Category::FiledShifts, 10, Some(20)),
            item("archive/c", Category::FiledShifts, 10, Some(5)),
            item("archive/d", Category::FiledShifts, 10, None),
            item(
                "runtime/scheduled.log",
                Category::RuntimeLogs,
                10,
                Some(400),
            ),
        ];
        let off = [Policy::day_setting("archiveDays", Category::FiledShifts, 0)];
        assert!(expire(&items, &off).iter().all(Option::is_none));
        let mut count = Policy::day_setting("policies[0]", Category::FiledShifts, 0);
        count.max_count = 2;
        let both = [
            Policy::day_setting("archiveDays", Category::FiledShifts, 30),
            count,
        ];
        let out = expire(&items, &both);
        let rules = |i: usize| out[i].as_ref().map_or_default(|e| e.rules.clone());
        assert_eq!(
            rules(0),
            vec!["archiveDays=30", "policies[0].maxCount=2"],
            "both limits expire the oldest"
        );
        assert_eq!(rules(1), vec!["policies[0].maxCount=2"]);
        assert!(out[2].is_none() && out[3].is_none(), "the newest two stay");
        assert!(
            out[4].is_none(),
            "another category's limit does not reach it"
        );
    }

    #[test]
    fn a_size_limit_keeps_the_newest_bytes() {
        let items = [
            item("archive/a", Category::FiledShifts, 60, Some(3)),
            item("archive/b", Category::FiledShifts, 60, Some(2)),
            item("archive/c", Category::FiledShifts, 60, Some(1)),
        ];
        let mut p = Policy::day_setting("policies[0]", Category::FiledShifts, 0);
        p.max_bytes = 130;
        let out = expire(&items, &[p]);
        assert!(out[0].is_some() && out[1].is_none() && out[2].is_none());
    }

    #[test]
    fn policies_that_cannot_be_read_are_named_and_keep_everything() {
        let (p, problems) = read_policies(
            r#"[{"category":"receipts","scope":"archive/2024-*","maxAgeDays":30},{"category":"logs"},{"category":"evidence","maxCount":"3","extra":"x"}]"#,
        );
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].scope.as_deref(), Some("archive/2024-*"));
        assert_eq!(p[1].max_count, 0);
        assert_eq!(problems.len(), 3, "{problems:?}");
    }

    #[test]
    fn a_manifest_reads_back_and_refuses_an_unsafe_path() {
        let text = manifest(&[
            (sha256_hex(b"b"), "archive/b.md".to_owned()),
            (sha256_hex(b"a"), "archive/a.md".to_owned()),
        ]);
        let read = read_manifest(&text).expect("reads");
        assert_eq!(read[0].1, "archive/a.md");
        assert!(read_manifest(&format!("{}  ../x\n", sha256_hex(b"x"))).is_err());
        assert!(read_manifest("abc  archive/a.md\n").is_err());
    }

    #[test]
    fn a_log_line_reads_back() {
        let line = LogLine {
            at: "2026-12-13 10:00:00".into(),
            what: Logged::Exported,
            path: "archive/2024-01-01".into(),
            detail: export_detail("abcd", 12, "ff", "/x/a.tar.gz"),
        };
        let text = format!("{LOG_HEADING}\n\n{}", log_line(&line));
        let read = read_log(&text);
        assert_eq!(read, vec![line]);
        assert_eq!(
            read_export_detail(&read[0].detail),
            Some(("abcd", 12, "ff", "/x/a.tar.gz"))
        );
    }
}
