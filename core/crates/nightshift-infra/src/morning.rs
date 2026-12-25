//! The morning page: the compact receipt for one shift, drawn from records only. It measures
//! nothing, reruns nothing, and never renders a check the owner turned off as one that passed.

mod comparison;
mod review;
mod sections;
mod shift;
mod spent;

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::morning_read::{building, log_lines, scrub, LogLines};
use nightshift_domain::policy::ShiftPolicy;
use nightshift_domain::punch;
use nightshift_domain::punch::{count_boxes, item_id_for, ItemState};
use nightshift_domain::session_words::{decode, duration, extra};
use serde_json::Value;

use crate::clock::{local_time, Precision};
use crate::receipt_ledger::session_data;
use crate::site::Site;
use crate::state_dir::{is_plain_file, is_plain_folder};
use crate::{
    architecture, archive, evidence, evidence_compare, policy_view, receipts, records, usage,
    work_target,
};
use sections::configured_view;

pub use sections::VIEWS;

const DASH: &str = "—";
const MIDDOT: &str = "·";
const NONE: &str = "none";
const SOURCE_SEP: &str = ", ";
const NO_POLICY: &str = "no shift policy was written";
const POLICY_MALFORMED: &str = "the policy file is present but unreadable or fails the schema";
const REVIEW_ARTIFACT: &str = "Does not apply: an artifact shift is reviewed through its receipts.";

/// The ledger cells a record is read by.
const FIELDS: [&str; 15] = [
    "id",
    "domain",
    "sourceClass",
    "source",
    "scope",
    "status",
    "ladder",
    "locator",
    "rawDigest",
    "lastChecked",
    "action",
    "fix",
    "verificationLocator",
    "host",
    "digest",
];

fn sorted_json(v: &Value) -> String {
    match v {
        Value::Object(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort();
            let parts: Vec<String> = keys
                .iter()
                .map(|k| {
                    format!(
                        "{}:{}",
                        nightshift_domain::json::string(k),
                        sorted_json(&m[*k])
                    )
                })
                .collect();
            format!("{{{}}}", parts.join(","))
        }
        Value::Array(a) => format!(
            "[{}]",
            a.iter().map(sorted_json).collect::<Vec<_>>().join(",")
        ),
        other => nightshift_domain::json::compact(other),
    }
}

/// A value as one cell: empty for null, a string as itself, anything else as its JSON.
fn cell(v: &Value) -> String {
    let text = match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Bool(_) | Value::Number(_) => nightshift_domain::json::compact(v),
        other => sorted_json(other),
    };
    text.chars()
        .map(|c| {
            if (c as u32) < 0x20 || c == '\u{7f}' {
                ' '
            } else {
                c
            }
        })
        .collect()
}

fn get<'a>(v: &'a Value, k: &str) -> &'a Value {
    v.get(k).unwrap_or(&Value::Null)
}

/// One ledger record's cells, and its details by key.
struct Rec {
    cells: Vec<String>,
    details: Vec<(String, String)>,
}

impl Rec {
    fn f(&self, name: &str) -> &str {
        FIELDS
            .iter()
            .position(|n| *n == name)
            .map_or("", |i| self.cells[i].as_str())
    }

    fn detail(&self, key: &str) -> &str {
        self.details
            .iter()
            .find(|(k, _)| k == key)
            .map_or("", |(_, v)| v.as_str())
    }

    fn lifecycle(&self) -> bool {
        matches!(self.f("domain"), "baseline" | "checkpoint")
    }
}

fn ledger(site: &Site) -> Vec<Rec> {
    let Some(text) = evidence_compare::ledger_path(site)
        .filter(|p| is_plain_file(p))
        .and_then(|p| fs::read_to_string(p).ok())
    else {
        return Vec::new();
    };
    text.split('\n')
        .filter(|l| !l.is_empty())
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(Value::is_object)
        .map(|r| {
            let mut details: Vec<(String, String)> =
                get(&r, "details").as_object().map_or_default(|d| {
                    d.iter()
                        .map(|(k, v)| (scrub(k).concat(), cell(v)))
                        .collect()
                });
            details.sort_by(|a, b| a.0.cmp(&b.0));
            Rec {
                cells: FIELDS.iter().map(|k| cell(get(&r, k))).collect(),
                details,
            }
        })
        .collect()
}

/// How the policy record of the shift stands.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PolicyKind {
    Accepted,
    Malformed,
    Absent,
}

struct Policy {
    kind: PolicyKind,
    shift_id: String,
    created: String,
    allowances: Vec<String>,
}

fn ended_field(site: &Site, key: &str) -> String {
    site.path("ended")
        .and_then(|e| records::field(&e, key))
        .unwrap_or_default()
}

/// The snapshot the shift ran under: the live file until clock-out files it, then the copy the
/// ending marker's shift filed. Any other night's snapshot is not this one's record.
fn policy(site: &Site) -> Policy {
    let mut want = None;
    let file = if let Some(live) = site.path("shift-policy").filter(|p| is_plain_file(p)) {
        Some(live)
    } else {
        let id = ended_field(site, "shiftId");
        let ok = !id.is_empty() && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-');
        want = ok.then(|| id.clone());
        ok.then(|| archive::archived_policy(site, &id)).flatten()
    };
    let absent = Policy {
        kind: PolicyKind::Absent,
        shift_id: String::new(),
        created: String::new(),
        allowances: Vec::new(),
    };
    let Some(file) = file else { return absent };
    let text = fs::read_to_string(&file).ok();
    match ShiftPolicy::read(text.as_deref()) {
        ShiftPolicy::Absent => absent,
        ShiftPolicy::Malformed(_) => Policy {
            kind: PolicyKind::Malformed,
            ..absent
        },
        ShiftPolicy::Ok(s) => {
            let doc = Value::Object(s.document.clone());
            let shift_id = cell(get(&doc, "shiftId"));
            if want.as_deref().is_some_and(|w| w != shift_id) {
                return absent;
            }
            let allowances = get(&doc, "allowances").as_array().map_or_default(|a| {
                a.iter()
                    .filter(|x| x.is_object())
                    .map(|x| {
                        format!(
                            "{} ({}, {})",
                            cell(get(x, "category")),
                            cell(get(x, "scope")),
                            cell(get(x, "provenance"))
                        )
                    })
                    .collect()
            });
            Policy {
                kind: PolicyKind::Accepted,
                shift_id,
                created: cell(get(&doc, "createdAt")),
                allowances,
            }
        }
    }
}

fn local(epoch: i64) -> Option<String> {
    local_time(epoch, Precision::Second)
}

fn mtime(path: &Path) -> Option<i64> {
    let m = fs::metadata(path).ok()?.modified().ok()?;
    i64::try_from(m.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs()).ok()
}

/// Everything the sections read, gathered once.
pub struct Page<'a> {
    site: &'a Site,
    view: String,
    recs: Vec<Rec>,
    policy: Policy,
    settings: Vec<nightshift_domain::resolve::Setting>,
    marks: Vec<(i64, String)>,
    started: String,
    since: String,
    day: String,
    ended: String,
    ended_epoch: Option<i64>,
    ending: &'static str,
    punch: Option<String>,
    receipts: PathBuf,
}

fn read(path: Option<PathBuf>) -> Option<String> {
    path.filter(|p| is_plain_file(p))
        .and_then(|p| fs::read_to_string(p).ok())
}

fn marks(site: &Site) -> Vec<(i64, String)> {
    let Some(text) = read(usage::dir(site).map(|d| d.join(nightshift_domain::layout::MARKS_FILE)))
    else {
        return Vec::new();
    };
    text.split_terminator('\n')
        .filter_map(|l| {
            let mut f = l.split('\t');
            let at = f.next()?;
            let label = f.next().unwrap_or("");
            (!at.is_empty() && at.bytes().all(|b| b.is_ascii_digit()))
                .then(|| (at.parse().unwrap_or(0), label.to_owned()))
        })
        .collect()
}

fn ending(site: &Site, punch: Option<&str>) -> &'static str {
    if let Some(stop) = read(site.path("stop")) {
        let first = scrub(&stop).into_iter().next().unwrap_or_default();
        let first = first.trim();
        let reason = first.split(&format!(" {DASH} ")).next().unwrap_or(first);
        return match reason {
            "deadline" => "deadline",
            "stalled" => "stall",
            _ => "stop",
        };
    }
    match punch {
        Some(text) if count_boxes(text, ' ') > 0 => "unknown",
        _ => "done",
    }
}

/// Whether the checkout `dir` and `branch` each have commits the other has not, so that only a merge
/// commit brings them together.
fn has_diverged(dir: &Path, branch: &str) -> bool {
    let lacks = |into: &str, of: &str| crate::git::contains(dir, into, of) == Ok(false);
    lacks(branch, "HEAD") && lacks("HEAD", branch)
}

fn plural(n: u64, noun: &str) -> String {
    if n == 1 {
        format!("1 {noun}")
    } else {
        format!("{n} {noun}s")
    }
}

/// What an item left for the owner: parked decisions, snags, and more sessions than one.
fn left_behind(s: &Signals) -> Vec<String> {
    let mut parts = Vec::new();
    if s.parked > 0 {
        parts.push(plural(s.parked, "parked decision"));
    }
    if s.snags > 0 {
        parts.push(plural(s.snags, "snag"));
    }
    if s.sessions > 1 {
        parts.push(plural(s.sessions, "session"));
    }
    parts
}

fn join_sorted(mut items: Vec<String>) -> String {
    items.retain(|s| !s.is_empty());
    items.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
    items.dedup();
    items.join(SOURCE_SEP)
}

fn short(d: &str) -> String {
    d.chars().take(12).collect()
}

fn md_cell(s: &str) -> String {
    if s.is_empty() {
        DASH.to_owned()
    } else {
        s.replace('|', "\\|")
    }
}

/// What the item's sessions and evidence check recorded.
#[derive(Default)]
struct Signals {
    parked: u64,
    snags: u64,
    sessions: u64,
    paused: u64,
    why: String,
    evidence: u64,
}

/// When the shift started, in local time, and the `git log --since` it reads from: the first
/// usage mark, else the policy's creation time.
fn shift_start(created: &str, marks: &[(i64, String)]) -> (String, String) {
    if let Some(at) = marks
        .first()
        .and_then(|(first, _)| local(*first).map(|at| (*first, at)))
    {
        return (at.1, format!("@{}", at.0));
    }
    let started = chrono::NaiveDateTime::parse_from_str(created, "%Y-%m-%dT%H:%M:%SZ")
        .ok()
        .and_then(|t| local(t.and_utc().timestamp()))
        .unwrap_or_else(|| created.to_owned());
    (started, created.to_owned())
}

/// The `YYYY-MM-DD` a local time starts with, empty when it starts with none.
fn date_of(started: &str) -> String {
    let dated = started.len() >= 10
        && started.as_bytes()[..10].iter().enumerate().all(|(i, b)| {
            if i == 4 || i == 7 {
                *b == b'-'
            } else {
                b.is_ascii_digit()
            }
        });
    if dated {
        started[..10].to_owned()
    } else {
        String::new()
    }
}

/// When the shift ended, in local time and as an epoch second, from the end marker's `endedAt`
/// or else its modification time; empty while it has not ended.
fn ended_at(site: &Site) -> (String, Option<i64>) {
    let Some(marker) = site.path("ended").filter(|p| is_plain_file(p)) else {
        return (String::new(), None);
    };
    let at = records::field(&marker, "endedAt")
        .filter(|v| v.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|v| v.parse().ok())
        .or_else(|| mtime(&marker));
    at.and_then(|a| local(a).map(|stamp| (stamp, Some(a))))
        .unwrap_or_default()
}

/// A Markdown page's lines from the first that is neither its title nor blank, line ends
/// dropped.
fn page_body(page: &str) -> Vec<String> {
    page.split_terminator('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .skip_while(|line| line.starts_with("# ") || line.is_empty())
        .map(str::to_owned)
        .collect()
}

impl<'a> Page<'a> {
    /// Gather the records of the site's shift for `view` (empty: the owner's configured reader).
    #[must_use]
    pub fn gather(site: &'a Site, view: &str) -> Self {
        let recs = ledger(site);
        let policy = policy(site);
        let settings = policy_view::settings(site).0;
        let marks = marks(site);
        let (started, since) = shift_start(&policy.created, &marks);
        let day = date_of(&started);
        let (ended, ended_epoch) = ended_at(site);
        let punch = read(site.path("punch-list"));
        let ending = ending(site, punch.as_deref());
        let view = if view.is_empty() {
            configured_view(site)
        } else {
            view.to_owned()
        };
        Self {
            site,
            view,
            recs,
            policy,
            settings,
            marks,
            started,
            since,
            day,
            ended,
            ended_epoch,
            ending,
            punch,
            receipts: receipts::dir(site),
        }
    }

    fn setting(&self, name: &str) -> (String, String) {
        self.settings.iter().find(|s| s.name == name).map_or_else(
            || (String::new(), String::new()),
            |s| (crate::rules_loader::json_text(&s.value), s.source.clone()),
        )
    }

    fn punch_text(&self) -> &str {
        self.punch.as_deref().unwrap_or("")
    }

    fn items(&self) -> Vec<punch::Item> {
        punch::items(self.punch_text())
            .into_iter()
            .filter(|i| !i.label.is_empty())
            .collect()
    }

    fn link(&self, label: &str, id: &str) -> String {
        let base = receipts::base(self.site, label, (!id.is_empty()).then_some(id));
        if !base.is_empty() && is_plain_file(&self.receipts.join(format!("{base}.md"))) {
            format!("[{label}](./{base}.md)")
        } else {
            label.to_owned()
        }
    }

    fn artifact(&self) -> bool {
        self.view == "artifact"
            || work_target::work_mode(self.site)
                .is_some_and(|m| m == crate::work_mode::WorkMode::Artifact)
    }

    fn target(&self) -> Option<PathBuf> {
        work_target::work_target(self.site).ok()
    }

    fn signals(&self, label: &str) -> Signals {
        let text = self.punch_text();
        let id = item_id_for(text, label);
        let receipt = receipts::path(self.site, label, (!id.is_empty()).then_some(id.as_str()));
        let mut s = Signals::default();
        for row in session_data(&receipt)
            .unwrap_or_default()
            .split('\n')
            .filter(|r| !r.is_empty())
        {
            s.sessions += 1;
            let n = |k: &str| extra(row, k).parse::<u64>().unwrap_or(0);
            s.parked += n("parked");
            s.snags += n("snags");
            s.paused += n("paused");
            let why = extra(row, "why");
            if !why.is_empty() {
                s.why = decode(why);
            }
        }
        s.evidence = evidence::problems(self.site, text, label)
            .map_or(0, |p| p.iter().filter(|l| !l.is_empty()).count() as u64);
        s
    }
}

/// One section's lines, `None` when it has nothing to say.
type Section = Option<Vec<String>>;

fn some(lines: Vec<String>) -> Section {
    (!lines.is_empty()).then_some(lines)
}

impl Page<'_> {
    fn trouble(&self, label: &str) -> String {
        let s = self.signals(label);
        let mut parts = left_behind(&s);
        if s.paused > 0 {
            let d = duration(&s.paused.to_string());
            parts.push(if s.why.is_empty() {
                format!("paused {d}")
            } else {
                format!("paused {d} ({})", s.why)
            });
        }
        if parts.is_empty() {
            String::new()
        } else {
            format!(" {MIDDOT} {}", parts.join(&format!(" {MIDDOT} ")))
        }
    }

    fn next(&self) -> Section {
        let mut sec: Vec<String> = self
            .items()
            .iter()
            .filter(|i| i.state == ItemState::Open)
            .map(|i| format!("- {}", i.label))
            .collect();
        sec.extend(self.left_to_merge());
        if let Some((title, _, next)) = read(self.site.path("opportunity-map"))
            .as_deref()
            .and_then(building)
        {
            if !title.is_empty() && !next.is_empty() {
                sec.push(format!("- Building: {title} {DASH} next: {next}"));
            }
        }
        if let Some(h) = log_lines(&self.log(), LogLines::Handover).pop() {
            sec.push(format!("- Handover: {h}"));
        }
        some(sec)
    }

    /// What the shift's agents built and nobody merged, after each checkout of the shift where a Git
    /// command was begun and not finished.
    fn left_to_merge(&self) -> Vec<String> {
        let shift = self.site.selected_shift().unwrap_or_default();
        let agents = crate::agents::of(self.site, &shift);
        let begun = self.checkouts().into_iter().filter_map(|dir| {
            let command = crate::git::unfinished(&dir).ok().flatten()?;
            Some(format!("- git {command} not finished in {}", dir.display()))
        });
        let waits = agents.iter().flat_map(|agent| {
            let lines = crate::integration::waiting(self.site, agent);
            lines.into_iter().map(|line| format!("- {line}"))
        });
        begun.chain(waits).collect()
    }

    fn architecture(&self) -> Section {
        if !architecture::enabled(self.site) {
            return None;
        }
        let page = read(self.site.path("architecture"))?;
        let mut sec = vec![
            "[architecture.md](./architecture.md), as the shift left it:".to_owned(),
            String::new(),
        ];
        sec.extend(page_body(&page));
        while sec.last().is_some_and(String::is_empty) {
            sec.pop();
        }
        sec.push(String::new());
        let changes = architecture::changes(self.site);
        if changes.is_empty() {
            sec.push("Changed by: no item this shift.".to_owned());
        } else {
            sec.push("Changed by:".to_owned());
            sec.extend(
                changes
                    .into_iter()
                    .filter(|(label, _)| !label.is_empty())
                    .map(|(label, what)| format!("- {label} {DASH} {what}")),
            );
        }
        some(sec)
    }

    fn section(&self, name: &str) -> Option<(&'static str, Vec<String>)> {
        let regressions_only = self.view == "release";
        match name {
            "shift" => self.shift().map(|s| ("## How it ended", s)),
            "usage" => self.usage().map(|s| ("## Time and tokens", s)),
            "items" => self.items_section().map(|s| ("## Items", s)),
            "review" => self.review().map(|s| ("## Review first", s)),
            "interruptions" => self.interruptions().map(|s| ("## Interruptions", s)),
            "parked" => self.parked_section().map(|s| ("## Decisions for you", s)),
            "snags" => self.snags_section().map(|s| ("## Found but not fixed", s)),
            "baseline" => self.baseline().map(|s| ("## Baseline", s)),
            "changed" => self
                .changed(regressions_only)
                .map(|s| ("## What changed", s)),
            "architecture" => self.architecture().map(|s| ("## Architecture", s)),
            "unsupported" => self
                .unsupported()
                .map(|s| ("## Unsupported / unmeasured", s)),
            "next" => self.next().map(|s| ("## Next step", s)),
            _ => None,
        }
    }

    /// The page as Markdown, ending in one newline.
    #[must_use]
    pub fn markdown(&self) -> String {
        let mut md = String::from("# Morning receipt\nReceipts:\n- [index](./README.md)\n");
        md.push_str(match self.policy.kind {
            PolicyKind::Accepted => "- Policy record: accepted\n",
            PolicyKind::Malformed => {
                "- Policy record: malformed — the policy file is present but unreadable or fails the schema\n"
            }
            PolicyKind::Absent => "- Policy record: absent — the shift wrote no policy\n",
        });
        let (sections, unheld) = self.sections();
        if let Some(key) = unheld {
            nightshift_domain::put!(
                md,
                "- Morning report: the profile names {key}, which the morning-reports catalog does not hold, so the usual sections are shown\n"
            );
        }
        for name in sections {
            if let Some((title, lines)) = self.section(&name) {
                md.push('\n');
                md.push_str(title);
                md.push_str("\n\n");
                for l in lines {
                    md.push_str(&l);
                    md.push('\n');
                }
            }
        }
        while md.ends_with("\n\n") {
            md.pop();
        }
        md
    }
}

/// Redraw every morning page in the live receipts folder from the records as they stand now; a
/// page that cannot be written is named in the shift log.
pub fn redraw(site: &Site) {
    let dir = receipts::dir(site);
    if !is_plain_folder(&dir) {
        return;
    }
    let mut pages: Vec<PathBuf> = fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            is_plain_file(p)
                && p.file_name().is_some_and(|n| {
                    let n = n.to_string_lossy();
                    n.starts_with("morning-") && n.ends_with(".md")
                })
        })
        .collect();
    pages.sort();
    redraw_pages(site, &pages);
}

/// Redraw these morning pages from the records as they stand now; a page that cannot be written is
/// named in the shift log.
pub fn redraw_pages(site: &Site, pages: &[PathBuf]) {
    if pages.is_empty() {
        return;
    }
    let md = Page::gather(site, "").markdown();
    for page in pages {
        let text = crate::shared_text::kept(site, page, &md);
        if let Err(e) = crate::write::replace(page, &text) {
            let line = format!("usage: morning page not redrawn ({e})");
            if let Err(log) = crate::shift_log::append(site, &line) {
                eprintln!("ns: {line}; the shift log was not written either: {log}");
            }
        }
    }
}
