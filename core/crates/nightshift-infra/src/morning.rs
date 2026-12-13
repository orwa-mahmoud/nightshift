//! The morning page: the compact receipt for one shift, drawn from records only. It measures
//! nothing, reruns nothing, and never renders a check the owner turned off as one that passed.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use nightshift_domain::morning_read::{
    building, collapse_repeats, gate_commands, log_lines, order_review, parked, review, scrub,
    snags, LogLines, Owner, Parked, Signaled,
};
use nightshift_domain::policy::ShiftPolicy;
use nightshift_domain::punch::{self, count_boxes, item_id_for, ItemState};
use nightshift_domain::session_words::{decode, dim_label, duration, extra, scale};
use nightshift_domain::usage::{field as usage_field, DIMENSIONS};
use serde_json::Value;

use crate::clock::{local_time, Precision};
use crate::receipt_ledger::{overlap, session_data};
use crate::run_page::REVIEW_DISPOSITIONS;
use crate::site::Site;
use crate::state_dir::{is_plain_file, is_plain_folder};
use crate::{
    architecture, archive, evidence, evidence_compare, policy_view, prefs, receipts, records,
    shift_records, usage, work_target,
};

const DASH: &str = "—";
const MIDDOT: &str = "·";
const NONE: &str = "none";
const SOURCE_SEP: &str = ", ";
const NO_POLICY: &str = "no shift policy was written";
const POLICY_MALFORMED: &str = "the policy file is present but unreadable or fails the schema";
const REVIEW_ARTIFACT: &str = "Does not apply: an artifact shift is reviewed through its receipts.";

/// The documented readers of the page.
pub const VIEWS: [&str; 4] = ["owner", "reviewer", "release", "artifact"];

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

fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn plural(n: u64, noun: &str) -> String {
    if n == 1 {
        format!("1 {noun}")
    } else {
        format!("{n} {noun}s")
    }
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

/// The reader the owner configured for the handoff, `owner` when it names none known.
fn configured_view(site: &Site) -> String {
    let v = prefs::pref(site, "handoff", "view");
    if VIEWS.contains(&v.as_str()) {
        v
    } else {
        "owner".to_owned()
    }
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
    fn session_host(&self) -> String {
        if self.site.path("session").is_some_and(|p| is_plain_file(&p)) {
            let host: String = shift_records::session_line(self.site, 5)
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect();
            if !host.is_empty() {
                return host;
            }
        }
        let host = ended_field(self.site, "host");
        if !host.is_empty() {
            return host;
        }
        self.recs
            .iter()
            .map(|r| r.f("host"))
            .rfind(|h| !h.is_empty())
            .unwrap_or("")
            .to_owned()
    }

    fn ran_line(&self) -> String {
        if !is_plain_folder(&self.receipts) {
            return String::new();
        }
        let mut files: Vec<PathBuf> = fs::read_dir(&self.receipts)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| is_plain_file(p) && p.extension().is_some_and(|x| x == "md"))
            .filter(|p| {
                let n = p
                    .file_name()
                    .map_or_default(|n| n.to_string_lossy().into_owned());
                !(n == "README.md"
                    || n.starts_with("morning-")
                    || n.starts_with("x-")
                    || n.ends_with(".original.md")
                    || n == "shift-map.md"
                    || n == "architecture.md")
            })
            .collect();
        files.sort();
        let mut seen: Vec<String> = Vec::new();
        for f in files {
            for line in session_data(&f).unwrap_or_default().split('\n') {
                let host = extra(line, "host");
                if line.is_empty() || host.is_empty() {
                    continue;
                }
                let piece = nightshift_domain::session_words::ran_words(&format!(
                    "{host}\t{}\n",
                    extra(line, "effort")
                ));
                if !piece.is_empty() && !seen.contains(&piece) {
                    seen.push(piece);
                }
            }
        }
        seen.join(", ")
    }

    fn worktree_lines(&self, sec: &mut Vec<String>) {
        if work_target::shift_worktree_current(self.site).is_none() {
            return;
        }
        let Some(record) = self.site.path("shift-worktree") else {
            return;
        };
        let f = |k: &str| records::field(&record, k);
        let (Some(branch), Some(checkout)) = (f("branch"), f("checkout")) else {
            return;
        };
        let base = f("base").unwrap_or_default();
        let short_base: String = base.chars().take(7).collect();
        sec.push(format!(
            "- Isolation: worktree, branch {branch} from {short_base}"
        ));
        let stat = git(
            Path::new(&checkout),
            &["diff", "--shortstat", &base, &branch],
        )
        .unwrap_or_default();
        let stat = stat.trim_end_matches('\n').trim_start_matches(' ');
        sec.push(format!(
            "- Branch: {}",
            if stat.is_empty() { "no changes" } else { stat }
        ));
        sec.push(format!(
            "- Merge: git -C \"{checkout}\" merge --ff-only {branch}"
        ));
    }

    fn log(&self) -> String {
        read(self.site.path("shift-log")).unwrap_or_default()
    }

    fn shift(&self) -> Section {
        let mut sec = Vec::new();
        let field = |sec: &mut Vec<String>, k: &str, v: &str| {
            if !v.is_empty() {
                sec.push(format!("- {k}: {v}"));
            }
        };
        field(&mut sec, "Shift", &self.policy.shift_id);
        let ran = self.ran_line();
        let host = if ran.is_empty() {
            self.session_host()
        } else {
            ran
        };
        field(&mut sec, "Host", &host);
        let target = self.target().map_or_default(|t| t.display().to_string());
        field(&mut sec, "Work target", &target);
        self.worktree_lines(&mut sec);
        field(&mut sec, "Started", &self.started);
        field(&mut sec, "Ended", &self.ended);
        field(&mut sec, "Ending", self.ending);
        if let Some(text) = &self.punch {
            let (ticked, open, stopped) = (
                count_boxes(text, 'x'),
                count_boxes(text, ' '),
                count_boxes(text, '-'),
            );
            sec.push(if stopped > 0 {
                format!(
                    "- Items: {ticked} ticked, {open} open, {stopped} stopped at their hard budget"
                )
            } else {
                format!("- Items: {ticked} ticked, {open} open")
            });
        } else {
            sec.push("- Items: 0 ticked, 0 open".to_owned());
        }
        for line in log_lines(&self.log(), LogLines::ListChanges) {
            let shown = line
                .find("punch list changed: ")
                .map_or(line.as_str(), |i| &line[i + "punch list changed: ".len()..]);
            sec.push(format!("- List changed: {shown}"));
        }
        if self.artifact() {
            sec.push(format!("- Receipts: {}", self.receipt_count()));
        } else if let Some(n) = self.commit_count() {
            sec.push(format!("- Commits: {n}"));
        }
        if let Some(files) = read(self.site.path("shift-map"))
            .and_then(|t| nightshift_domain::file_map::summary(&t))
            .filter(|s| !s.is_empty())
        {
            sec.push(format!("- Files: {files} ([shift-map.md](./shift-map.md))"));
        }
        self.policy_lines(&mut sec);
        some(sec)
    }

    fn receipt_count(&self) -> usize {
        if !is_plain_folder(&self.receipts) {
            return 0;
        }
        fs::read_dir(&self.receipts)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter(|e| {
                e.file_type().is_ok_and(|t| t.is_file())
                    && !e.file_name().to_string_lossy().starts_with('.')
            })
            .count()
    }

    fn commit_count(&self) -> Option<String> {
        if self.since.is_empty() {
            return None;
        }
        let target = self.target()?;
        let n = git(
            &target,
            &["rev-list", "--count", "--since", &self.since, "HEAD"],
        )?;
        let n = n.trim_end_matches('\n').to_owned();
        (!n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())).then_some(n)
    }

    fn policy_lines(&self, sec: &mut Vec<String>) {
        let (defaults, bad) = policy_view::defaults(self.site);
        let profile = if bad || defaults.profile.is_empty() {
            "fast".to_owned()
        } else {
            defaults.profile.trim_matches('"').to_owned()
        };
        let (level, chosen) = self.setting("verificationLevel");
        let (tooling, _) = self.setting("toolingPolicy");
        sec.push(format!(
            "- Policy: profile {profile}, verification {level}, tooling {tooling}"
        ));
        let mut allow: Vec<String> = self
            .policy
            .allowances
            .iter()
            .enumerate()
            .map(|(i, a)| format!("{a}\u{1f}{i}"))
            .collect();
        allow.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
        for a in allow {
            sec.push(format!(
                "- Allowance: {}",
                a.split('\u{1f}').next().unwrap_or("")
            ));
        }
        let findings = || self.recs.iter().filter(|r| !r.lifecycle());
        let verified = join_sorted(
            findings()
                .filter(|r| r.f("ladder") == "verified-after-change")
                .map(|r| r.f("source").to_owned())
                .collect(),
        );
        let gates = join_sorted(gate_commands(self.punch_text()));
        let owner = chosen == "one-shift";
        if !owner && !gates.is_empty() {
            sec.push(format!("- Gates: {gates} (punch list)"));
        }
        sec.push(if !verified.is_empty() {
            format!("- Verified: {verified}")
        } else if owner {
            format!("- Verified: none {DASH} verification level {level} (owner)")
        } else if self.policy.kind == PolicyKind::Malformed {
            format!("- Verified: none {DASH} {POLICY_MALFORMED}")
        } else {
            format!("- Verified: none {DASH} {NO_POLICY}")
        });
        sec.push(if level == "none" && owner && !gates.is_empty() {
            format!("- Disabled by owner: {gates}")
        } else {
            format!("- Disabled by owner: {NONE}")
        });
        let unavailable = join_sorted(
            findings()
                .filter(|r| matches!(r.f("status"), "unavailable" | "unsupported" | "unmeasured"))
                .map(|r| r.f("source").to_owned())
                .collect(),
        );
        sec.push(format!(
            "- Unavailable: {}",
            if unavailable.is_empty() {
                NONE
            } else {
                &unavailable
            }
        ));
    }

    fn usage(&self) -> Section {
        let (start, last) = (self.marks.first()?.0, self.marks.last()?.0);
        let end = self.ended_epoch.unwrap_or(last).max(start);
        let mut sec = Vec::new();
        if shift_records::receipts(self.site, "duration") == "off" {
            sec.push("- Time: off".to_owned());
        } else {
            self.time_lines((start, end), &mut sec);
        }
        if shift_records::receipts(self.site, "usage") == "off" {
            sec.push("- Tokens: off".to_owned());
        } else {
            self.token_lines(&mut sec);
        }
        some(sec)
    }

    /// The span, working, paused (by reason) and wall time from `start` to `end`.
    fn time_lines(&self, (start, end): (i64, i64), sec: &mut Vec<String>) {
        let wall = end - start;
        let reasons: Vec<(String, i64)> = usage::pauses_by_reason(self.site, start, end)
            .unwrap_or_default()
            .split('\n')
            .filter_map(|l| {
                let (r, s) = l.split_once('\t')?;
                (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
                    .then(|| (r.to_owned(), s.parse().unwrap_or(0)))
            })
            .collect();
        let paused: i64 = reasons.iter().map(|(_, s)| s).sum();
        let work = (wall - paused).max(0);
        sec.push(format!(
            "- Span: {} → {}",
            local(start).unwrap_or_default(),
            local(end).unwrap_or_default()
        ));
        sec.push(format!("- Working: {}", duration(&work.to_string())));
        if paused > 0 {
            sec.push(format!("- Paused: {}", duration(&paused.to_string())));
            for (reason, secs) in &reasons {
                sec.push(format!("  - {reason}: {}", duration(&secs.to_string())));
            }
        } else {
            sec.push(format!("- Paused: {NONE}"));
        }
        sec.push(format!("- Wall: {}", duration(&wall.to_string())));
    }

    /// The token table, then the hosts and segments the shift ran on.
    fn token_lines(&self, sec: &mut Vec<String>) {
        let fields = usage::total(self.site).unwrap_or_default();
        let host = usage::hosts(self.site)
            .filter(|h| !h.is_empty())
            .unwrap_or_else(|| "unknown".to_owned());
        let segs = usage::segments(self.site);
        sec.push(String::new());
        sec.push("| Tokens | Amount |".to_owned());
        sec.push("| --- | ---: |".to_owned());
        for dim in DIMENSIONS {
            let v = usage_field(&fields, dim)
                .filter(|v| !v.is_empty())
                .map_or_else(|| "unavailable".to_owned(), scale);
            sec.push(format!("| {} | {v} |", dim_label(dim)));
        }
        sec.push(String::new());
        let word = if segs == 1 { "segment" } else { "segments" };
        let first = host.split(' ').next().unwrap_or("");
        sec.push(format!("{host} {MIDDOT} {segs} {word}. {}", overlap(first)));
    }

    fn trouble(&self, label: &str) -> String {
        let s = self.signals(label);
        let mut parts = Vec::new();
        if s.parked > 0 {
            parts.push(format!(
                "{} parked {}",
                s.parked,
                if s.parked == 1 {
                    "decision"
                } else {
                    "decisions"
                }
            ));
        }
        if s.snags > 0 {
            parts.push(plural(s.snags, "snag"));
        }
        if s.sessions > 1 {
            parts.push(format!("{} sessions", s.sessions));
        }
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

    fn items_section(&self) -> Section {
        self.punch.as_ref()?;
        let mut sec = Vec::new();
        for item in self.items() {
            sec.push(format!(
                "- {} {DASH} {}{}",
                self.link(&item.label, &item.id),
                item.state.as_str(),
                self.trouble(&item.label)
            ));
            match evidence::problems(self.site, self.punch_text(), &item.label) {
                Ok(p) if !p.is_empty() => sec.push(format!("  - evidence: {}", p.join(", "))),
                Ok(_) => {}
                Err(e) => sec.push(format!(
                    "  - evidence: could not be checked - {}",
                    e.lines().next().unwrap_or("")
                )),
            }
        }
        some(sec)
    }

    fn review_signals(s: &Signals) -> String {
        let mut parts = Vec::new();
        if s.evidence > 0 {
            parts.push(format!(
                "{} evidence {}",
                s.evidence,
                if s.evidence == 1 {
                    "problem"
                } else {
                    "problems"
                }
            ));
        }
        if s.parked > 0 {
            parts.push(format!(
                "{} parked {}",
                s.parked,
                if s.parked == 1 {
                    "decision"
                } else {
                    "decisions"
                }
            ));
        }
        if s.snags > 0 {
            parts.push(plural(s.snags, "snag"));
        }
        if s.sessions > 1 {
            parts.push(format!("{} sessions", s.sessions));
        }
        parts.join(", ")
    }

    /// Each change group with its item's signals, then each item with no commits that has
    /// evidence problems, parked decisions or snags.
    fn review_rows(&self, history: &nightshift_domain::morning_read::History) -> Vec<Signaled> {
        let mut rows: Vec<Signaled> = Vec::new();
        let mut seen: Vec<String> = Vec::new();
        for g in &history.groups {
            let s = match &g.owner {
                Owner::Item(label) => {
                    seen.push(label.clone());
                    self.signals(label)
                }
                Owner::Commit { .. } => Signals::default(),
            };
            rows.push(Signaled {
                evidence: s.evidence,
                parked: s.parked,
                snags: s.snags,
                sessions: s.sessions,
                group: g.clone(),
            });
        }
        for item in self.items() {
            if seen.contains(&item.label) {
                continue;
            }
            let s = self.signals(&item.label);
            if s.evidence == 0 && s.parked == 0 && s.snags == 0 {
                continue;
            }
            rows.push(Signaled {
                evidence: s.evidence,
                parked: s.parked,
                snags: s.snags,
                sessions: s.sessions,
                group: nightshift_domain::morning_read::Group {
                    lines: 0,
                    files: 0,
                    added: 0,
                    removed: 0,
                    commits: 0,
                    owner: Owner::Item(item.label.clone()),
                },
            });
        }
        rows
    }

    fn review(&self) -> Section {
        if self.artifact() {
            return Some(vec![format!("- {REVIEW_ARTIFACT}")]);
        }
        if self.since.is_empty() {
            return None;
        }
        let target = self.target()?;
        let log = git(
            &target,
            &[
                "log",
                "--no-merges",
                "--reverse",
                "--since",
                &self.since,
                "--format=@@%x09%h%x09%ct%x09%s",
                "--numstat",
                "HEAD",
            ],
        )
        .unwrap_or_default();
        let history = if log.is_empty() {
            nightshift_domain::morning_read::History::default()
        } else {
            review(&self.marks, &log)
        };
        let mut rows = self.review_rows(&history);
        if rows.is_empty() {
            return None;
        }
        order_review(&mut rows);
        let mut sec: Vec<String> = rows
            .iter()
            .take(3)
            .map(|row| self.review_line(row))
            .collect();
        if !history.first.is_empty() {
            let parent = format!("{}^", history.first);
            let range = if git(&target, &["rev-parse", "--verify", "--quiet", &parent]).is_some() {
                format!("{parent}..{}", history.last)
            } else {
                history.last.clone()
            };
            sec.push(format!("- Whole range: `git log --stat {range}`"));
        }
        some(sec)
    }

    /// One review row: who owns the change, its signals, and its files, lines and commits.
    fn review_line(&self, row: &Signaled) -> String {
        let g = &row.group;
        let (display, signals) = match &g.owner {
            Owner::Item(label) => {
                let id = item_id_for(self.punch_text(), label);
                (
                    self.link(label, &id),
                    Self::review_signals(&self.signals(label)),
                )
            }
            Owner::Commit { hash, subject } => (format!("`{hash}` {subject}"), String::new()),
        };
        let ending = if matches!(g.owner, Owner::Item(_)) && g.commits == 0 {
            "no commits".to_owned()
        } else {
            format!(
                "{}, {} (+{}/-{}), {}",
                plural(g.files, "file"),
                plural(g.lines, "line"),
                g.added,
                g.removed,
                plural(g.commits, "commit")
            )
        };
        if signals.is_empty() {
            format!("- {display} {DASH} {ending}")
        } else {
            format!("- {display} {DASH} {signals}, {ending}")
        }
    }

    fn interruptions(&self) -> Section {
        some(
            collapse_repeats(&log_lines(&self.log(), LogLines::Interruptions))
                .into_iter()
                .filter(|l| !l.is_empty())
                .map(|l| format!("- {l}"))
                .collect(),
        )
    }

    fn parked_section(&self) -> Section {
        let mut sec = Vec::new();
        for item in self
            .items()
            .iter()
            .filter(|i| i.state == ItemState::Stopped)
        {
            sec.push(format!(
                "- {} stopped at its hard budget without being done",
                item.label
            ));
            sec.push(
                "  - Default: it stays open work; reopen it with a new budget, narrow it, or drop it"
                    .to_owned(),
            );
        }
        let lot =
            crate::run_page::parking_entries(self.site).or_else(|| self.site.path("parking-lot"));
        for Parked {
            title,
            default,
            rollback,
        } in parked(&read(lot).unwrap_or_default(), REVIEW_DISPOSITIONS)
        {
            sec.push(format!("- {title}"));
            if !default.is_empty() {
                sec.push(format!("  - Default: {default}"));
            }
            if !rollback.is_empty() {
                sec.push(format!("  - Rollback: {rollback}"));
            }
        }
        some(sec)
    }

    fn snags_section(&self) -> Section {
        some(
            snags(
                &read(self.site.path("snag-log")).unwrap_or_default(),
                &self.day,
            )
            .into_iter()
            .filter(|(f, _)| !f.is_empty())
            .map(|(f, d)| format!("- {f} {DASH} {d}"))
            .collect(),
        )
    }

    /// The baseline records, ordered by id then position.
    fn baselines(&self) -> Vec<&Rec> {
        let mut b: Vec<(String, usize)> = self
            .recs
            .iter()
            .enumerate()
            .filter(|(_, r)| r.f("domain") == "baseline")
            .map(|(i, r)| (format!("{}\u{1f}{i}", r.f("id")), i))
            .collect();
        b.sort_by(|x, y| x.0.as_bytes().cmp(y.0.as_bytes()));
        b.into_iter().map(|(_, i)| &self.recs[i]).collect()
    }

    fn baseline(&self) -> Section {
        let or = |a: &str, b: &str| {
            if a.is_empty() {
                b.to_owned()
            } else {
                a.to_owned()
            }
        };
        some(
            self.baselines()
                .into_iter()
                .map(|r| {
                    let class = or(r.detail("sourceClass"), r.f("sourceClass"));
                    let cmd = or(r.detail("command"), r.f("source"));
                    let env = or(&short(r.detail("environmentDigest")), NONE);
                    let raw = or(&short(&or(r.detail("rawDigest"), r.f("rawDigest"))), NONE);
                    let scope = or(&or(r.detail("scope"), r.f("scope")), NONE);
                    format!(
                        "- {}: {class} `{cmd}` {DASH} env {env} raw {raw} ({scope})",
                        r.f("id")
                    )
                })
                .collect(),
        )
    }

    /// Every baseline scored: one row per finding id, first seen first, and the selected debt
    /// each comparison still has outstanding.
    fn compared(&self, baselines: &[&Rec]) -> (Vec<[String; 5]>, Vec<String>) {
        let mut rows: Vec<[String; 5]> = Vec::new();
        let mut debt: Vec<String> = Vec::new();
        for b in baselines {
            let Ok(c) = evidence_compare::run(self.site, b.f("id")) else {
                continue;
            };
            let Ok(doc) = serde_json::from_str::<Value>(&c.json()) else {
                continue;
            };
            for d in get(get(&doc, "summary"), "selectedDebtOutstanding")
                .as_array()
                .into_iter()
                .flatten()
            {
                debt.push(match d {
                    Value::String(s) => s.clone(),
                    other => nightshift_domain::json::compact(other),
                });
            }
            for row in get(&doc, "rows")
                .as_array()
                .into_iter()
                .flatten()
                .filter(|r| r.is_object())
            {
                let id = cell(get(row, "id"));
                if rows.iter().any(|r| r[0] == id) {
                    continue;
                }
                let sources = match get(row, "sources") {
                    Value::Array(a) => a.iter().map(cell).collect::<Vec<_>>().join(", "),
                    other => cell(other),
                };
                rows.push([
                    id,
                    cell(get(row, "class")),
                    cell(get(row, "digest")),
                    sources,
                    cell(get(row, "locator")),
                ]);
            }
        }
        (rows, debt)
    }

    fn changed(&self, regressions_only: bool) -> Section {
        let baselines = self.baselines();
        if baselines.is_empty() {
            return None;
        }
        let (rows, debt) = self.compared(&baselines);
        let shown = |r: &[String; 5]| !regressions_only || r[1] == "regressed";
        let mut sec = vec![
            "| ID | Class | Digest | Sources | Locator |".to_owned(),
            "| --- | --- | --- | --- | --- |".to_owned(),
        ];
        let mut ids: Vec<&String> = rows.iter().filter(|r| shown(r)).map(|r| &r[0]).collect();
        ids.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
        ids.dedup();
        if ids.is_empty() {
            sec.push(format!("| {DASH} | {DASH} | {DASH} | {DASH} | empty |"));
        }
        for id in ids {
            if let Some(r) = rows.iter().find(|r| &r[0] == id) {
                sec.push(format!(
                    "| {} | {} | {} | {} | {} |",
                    md_cell(&r[0]),
                    md_cell(&r[1]),
                    md_cell(&short(&r[2])),
                    md_cell(&r[3]),
                    md_cell(&r[4])
                ));
            }
        }
        sec.push(String::new());
        let counts: Vec<String> = [
            "new",
            "cleared",
            "unchanged",
            "regressed",
            "unavailable",
            "rejected-duplicate",
            "parked",
            "human-only",
        ]
        .iter()
        .map(|c| {
            let n = rows.iter().filter(|r| shown(r) && r[1] == *c).count();
            format!("{c} {n}")
        })
        .collect();
        sec.push(format!("Summary: {}", counts.join(", ")));
        let debt = join_sorted(debt);
        if !debt.is_empty() {
            sec.push(format!("Selected debt outstanding: {debt}"));
        }
        self.fixed_lines(&mut sec);
        some(sec)
    }

    /// One line per finding fixed tonight: its fix, where it was verified and its digest.
    fn fixed_lines(&self, sec: &mut Vec<String>) {
        let mut fixed: Vec<&str> = self
            .recs
            .iter()
            .filter(|r| !r.lifecycle() && r.f("status") == "fixed")
            .map(|r| r.f("id"))
            .collect();
        fixed.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
        fixed.dedup();
        if !fixed.is_empty() {
            sec.push(String::new());
        }
        let joiner = format!(" {DASH} ");
        for id in fixed {
            let Some(r) = self
                .recs
                .iter()
                .rfind(|r| !r.lifecycle() && r.f("id") == id)
            else {
                continue;
            };
            let fix = if r.f("fix").is_empty() {
                NONE
            } else {
                r.f("fix")
            };
            let loc = [r.f("verificationLocator"), r.f("locator"), NONE]
                .into_iter()
                .find(|s| !s.is_empty())
                .unwrap_or(NONE);
            let dig = short(r.f("digest"));
            let dig = if dig.is_empty() { NONE.to_owned() } else { dig };
            sec.push(format!("- {id}: {fix}{joiner}{loc}{joiner}{dig}"));
        }
    }

    fn unsupported(&self) -> Section {
        let mut ids: Vec<&str> = self
            .recs
            .iter()
            .filter(|r| {
                !r.lifecycle()
                    && matches!(r.f("status"), "human-only" | "unsupported" | "unmeasured")
            })
            .map(|r| r.f("id"))
            .collect();
        ids.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
        ids.dedup();
        let joiner = format!(" {DASH} ");
        some(
            ids.into_iter()
                .filter(|id| !id.is_empty())
                .filter_map(|id| {
                    let r = self.recs.iter().rfind(|r| r.f("id") == id)?;
                    let loc = if r.f("locator").is_empty() {
                        NONE
                    } else {
                        r.f("locator")
                    };
                    Some(format!("- {id}: {}{joiner}{loc}", r.f("status")))
                })
                .collect(),
        )
    }

    fn next(&self) -> Section {
        let mut sec: Vec<String> = self
            .items()
            .iter()
            .filter(|i| i.state == ItemState::Open)
            .map(|i| format!("- {}", i.label))
            .collect();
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

    fn sections(&self) -> Vec<String> {
        let chosen = prefs::pref(self.site, "handoff", "sections");
        if !chosen.is_empty() && chosen != "[]" {
            return chosen
                .split(',')
                .map(|s| {
                    s.chars()
                        .filter(|c| !"[]\" ".contains(*c))
                        .collect::<String>()
                })
                .flat_map(|s| s.split('\n').map(str::to_owned).collect::<Vec<_>>())
                .filter(|s| !s.is_empty())
                .collect();
        }
        let names = match self.view.as_str() {
            "reviewer" => "review baseline changed architecture",
            "release" => "shift changed",
            "artifact" => "shift usage items review interruptions parked snags unsupported next",
            _ => "shift usage items review interruptions parked snags baseline changed architecture unsupported next",
        };
        names.split(' ').map(str::to_owned).collect()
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
        for name in self.sections() {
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
    if pages.is_empty() {
        return;
    }
    pages.sort();
    let md = Page::gather(site, "").markdown();
    for page in pages {
        if let Err(e) = crate::write::replace(&page, &md) {
            let line = format!("usage: morning page not redrawn ({e})");
            if let Err(log) = crate::shift_log::append(site, &line) {
                eprintln!("ns: {line}; the shift log was not written either: {log}");
            }
        }
    }
}
