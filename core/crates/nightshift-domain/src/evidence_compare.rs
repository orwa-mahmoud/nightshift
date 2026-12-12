//! Scoring one baseline against the findings ledger as it stands now: every finding of the
//! baseline's source classed by id and digest against what the baseline recorded, the source's
//! own availability above every row, and the completion mode's verdict.

use std::fmt::Write as _;

use serde_json::Value;

use crate::json::{compact, string as json_string};

/// The class names in byte order: the summary and the verdict read this one list.
pub const CLASSES: [&str; 8] = [
    "cleared",
    "human-only",
    "new",
    "parked",
    "regressed",
    "rejected-duplicate",
    "unavailable",
    "unchanged",
];

/// The order the Markdown summary names the classes in.
const SUMMARY_ORDER: [&str; 8] = [
    "new",
    "cleared",
    "unchanged",
    "regressed",
    "unavailable",
    "rejected-duplicate",
    "parked",
    "human-only",
];

/// The mode that passes on no regression and the owner's selected debt cleared.
pub const SELECTED_DEBT: &str = "no-regression-plus-selected-debt";

/// Control characters and DEL as spaces, so a cell stays on one line.
fn scrub(s: &str) -> String {
    s.chars()
        .map(|c| {
            if (c as u32) < 0x20 || c == '\u{7f}' {
                ' '
            } else {
                c
            }
        })
        .collect()
}

/// A value as display text: a string as itself, anything else as its JSON.
fn text(v: &Value) -> String {
    match v {
        Value::String(s) => scrub(s),
        other => scrub(&compact(other)),
    }
}

fn field<'a>(v: &'a Value, key: &str) -> &'a Value {
    v.get(key).unwrap_or(&Value::Null)
}

/// One entry of a record's `sources[]`.
#[derive(Debug, Clone)]
struct Source {
    is_string: bool,
    json: String,
    text: String,
}

/// One entry of a baseline's `details.seen[]`.
#[derive(Debug, Clone)]
struct Seen {
    id_j: String,
    digest_j: String,
    id_t: String,
    digest_t: String,
}

/// One ledger record, each value as compact JSON and as display text.
#[derive(Debug, Clone)]
pub struct Record {
    line: usize,
    domain: String,
    class_j: String,
    status: String,
    disposition: String,
    duplicate_of: String,
    id_j: String,
    digest_j: String,
    locator_j: String,
    id_t: String,
    digest_t: String,
    locator_t: String,
    class_t: String,
    source_t: String,
    sources: Vec<Source>,
    environment: Option<String>,
    seen: Vec<Seen>,
}

impl Record {
    /// A record from one parsed ledger line, `line` its number in the file.
    #[must_use]
    pub fn read(line: usize, r: &Value) -> Self {
        let j = |k: &str| compact(field(r, k));
        let t = |k: &str| text(field(r, k));
        let details = field(r, "details");
        let sources = field(r, "sources")
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|v| Source {
                        is_string: v.is_string(),
                        json: compact(v),
                        text: text(v),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let seen = field(details, "seen")
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|o| {
                        let o = if o.is_object() { o } else { &Value::Null };
                        Seen {
                            id_j: compact(field(o, "id")),
                            digest_j: compact(field(o, "digest")),
                            id_t: text(field(o, "id")),
                            digest_t: text(field(o, "digest")),
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        Self {
            line,
            domain: j("domain"),
            class_j: j("sourceClass"),
            status: j("status"),
            disposition: j("disposition"),
            duplicate_of: j("duplicateOf"),
            id_j: j("id"),
            digest_j: j("digest"),
            locator_j: j("locator"),
            id_t: t("id"),
            digest_t: t("digest"),
            locator_t: t("locator"),
            class_t: t("sourceClass"),
            source_t: t("source"),
            sources,
            environment: field(details, "environmentDigest")
                .as_str()
                .map(json_string),
            seen,
        }
    }

    fn is_finding(&self) -> bool {
        self.domain != "\"baseline\"" && self.domain != "\"checkpoint\""
    }

    fn is_baseline(&self) -> bool {
        self.domain == "\"baseline\""
    }

    /// Every originating tool of the record, as JSON and text.
    fn tools(&self) -> Vec<(String, String)> {
        if !self.sources.is_empty() {
            return self
                .sources
                .iter()
                .map(|s| (s.json.clone(), s.text.clone()))
                .collect();
        }
        let (src, cls) = (&self.source_t, &self.class_t);
        let one = if !src.is_empty() && !cls.is_empty() && *src == format!("{cls} .") {
            cls
        } else if !src.is_empty() {
            src
        } else if !cls.is_empty() {
            cls
        } else {
            return Vec::new();
        };
        vec![(json_string(one), one.clone())]
    }
}

fn is_str(json: &str) -> bool {
    json.len() >= 2 && json.starts_with('"') && json.ends_with('"')
}

/// Why a comparison could not be made: the exit status and the message.
pub type Refusal = (u8, String);

/// One classed finding.
#[derive(Debug, Clone)]
pub struct Row {
    pub id_j: String,
    pub id_t: String,
    pub class: &'static str,
    pub digest_j: String,
    pub digest_t: String,
    pub locator_j: String,
    pub locator_t: String,
    pub sources_j: String,
    pub sources_t: String,
}

/// A scored baseline.
#[derive(Debug, Clone)]
pub struct Comparison {
    pub baseline_j: String,
    pub baseline_t: String,
    pub class_t: String,
    pub command_t: String,
    pub mode: String,
    pub pass: bool,
    pub available: bool,
    pub rows: Vec<Row>,
    pub outstanding: Vec<String>,
}

struct Scope<'a> {
    recs: &'a [Record],
    b: usize,
    r: usize,
    rechecked: bool,
    class_j: String,
    moved: bool,
    unavailable: bool,
    extra: Vec<Vec<(String, String)>>,
}

impl Scope<'_> {
    fn in_scope(&self, i: usize) -> bool {
        let rec = &self.recs[i];
        rec.class_j == self.class_j || rec.sources.iter().any(|s| s.json == self.class_j)
    }

    fn mine(&self, i: usize) -> bool {
        self.recs[i].is_finding() && self.in_scope(i)
    }

    /// The last entry `rec` saw for the id.
    fn seen(&self, rec: usize, id_j: &str) -> Option<&Seen> {
        self.recs[rec].seen.iter().rev().find(|o| o.id_j == id_j)
    }

    fn sources(&self, cur: Option<usize>) -> (String, String) {
        let b = &self.recs[self.b];
        let mut lines: Vec<String> = match cur {
            Some(i) => self.recs[i]
                .tools()
                .into_iter()
                .chain(self.extra[i].iter().cloned())
                .map(|(j, t)| format!("{j}\t{t}"))
                .collect(),
            None if !b.source_t.is_empty() => {
                vec![format!("{}\t{}", json_string(&b.source_t), b.source_t)]
            }
            None => vec![format!("{}\t{}", b.class_j, b.class_t)],
        };
        lines.sort_by(|x, y| x.as_bytes().cmp(y.as_bytes()));
        lines.dedup();
        let tools: Vec<&str> = lines
            .iter()
            .filter_map(|l| l.split_once('\t').map(|(_, t)| t))
            .filter(|t| !t.is_empty())
            .collect();
        let json = tools
            .iter()
            .map(|t| json_string(t))
            .collect::<Vec<_>>()
            .join(",");
        (format!("[{json}]"), tools.join(", "))
    }

    fn class_of_current(&self, cur: &Record, obs: Option<&Seen>) -> &'static str {
        match cur.status.as_str() {
            "\"human-only\"" => "human-only",
            "\"unavailable\"" | "\"unsupported\"" | "\"unmeasured\"" => "unavailable",
            "\"fixed\"" if self.moved => "unavailable",
            "\"fixed\"" => "cleared",
            "\"rejected\"" => {
                if is_str(&cur.duplicate_of)
                    || cur.disposition == "\"duplicate\""
                    || cur.disposition == "\"rejected-duplicate\""
                {
                    "rejected-duplicate"
                } else {
                    "parked"
                }
            }
            _ if cur.disposition == "\"parked\"" => "parked",
            _ => match obs {
                None => "new",
                Some(o) if cur.digest_j == o.digest_j && is_str(&cur.digest_j) => "unchanged",
                Some(_) => "regressed",
            },
        }
    }

    fn row(&self, id_j: &str) -> Row {
        let cur = (0..self.recs.len())
            .rev()
            .find(|&i| self.mine(i) && self.recs[i].id_j == id_j);
        let obs = self.seen(self.b, id_j);
        let now = self.rechecked.then(|| self.seen(self.r, id_j)).flatten();
        let (class, id_t, digest_j, digest_t, locator_j, locator_t) = if let Some(c) = cur {
            let rec = &self.recs[c];
            (
                self.class_of_current(rec, obs),
                rec.id_t.clone(),
                rec.digest_j.clone(),
                rec.digest_t.clone(),
                rec.locator_j.clone(),
                rec.locator_t.clone(),
            )
        } else {
            let class = if self.rechecked {
                match (now, obs) {
                    (None, _) if self.moved => "unavailable",
                    (None, _) => "cleared",
                    (Some(_), None) => "new",
                    (Some(n), Some(o)) if n.digest_j == o.digest_j && is_str(&n.digest_j) => {
                        "unchanged"
                    }
                    (Some(_), Some(_)) => "regressed",
                }
            } else {
                "unavailable"
            };
            let k = now
                .or(obs)
                .expect("an id with no record came from a seen list");
            (
                class,
                k.id_t.clone(),
                k.digest_j.clone(),
                k.digest_t.clone(),
                "\"\"".to_owned(),
                String::new(),
            )
        };
        let (sources_j, sources_t) = self.sources(cur);
        Row {
            id_j: id_j.to_owned(),
            id_t,
            class: if self.unavailable {
                "unavailable"
            } else {
                class
            },
            digest_j,
            digest_t,
            locator_j,
            locator_t,
            sources_j,
            sources_t,
        }
    }
}

fn die<T>(code: u8, message: String) -> Result<T, Refusal> {
    Err((code, message))
}

fn baseline_of(recs: &[Record], baseline: &str) -> Result<usize, Refusal> {
    let seen = recs.iter().any(|r| r.id_t == baseline);
    match recs
        .iter()
        .position(|r| r.id_t == baseline && r.is_baseline())
    {
        Some(b) => Ok(b),
        None if seen => die(2, format!("{baseline} is not a baseline record")),
        None => die(2, format!("no baseline record with id {baseline}")),
    }
}

fn check(s: &Scope) -> Result<(), Refusal> {
    for (i, rec) in s.recs.iter().enumerate() {
        if !s.in_scope(i) {
            continue;
        }
        if rec.sources.iter().any(|x| !x.is_string) {
            return die(
                2,
                format!("line {} records a source that is not a string", rec.line),
            );
        }
        if rec.is_finding() && !is_str(&rec.id_j) {
            return die(2, format!("line {} carries no string id", rec.line));
        }
    }
    for idx in [s.b, s.r] {
        if s.recs[idx].seen.iter().any(|o| !is_str(&o.id_j)) {
            return die(
                2,
                format!(
                    "line {} records an observed entry with no string id",
                    s.recs[idx].line
                ),
            );
        }
    }
    Ok(())
}

/// Score the baseline whose id is `baseline` under `mode`, with the owner's selected debt ids
/// as compact JSON.
///
/// # Errors
/// No baseline with that id, or a record the comparison reads breaks the ledger's contract.
pub fn compare(
    recs: &[Record],
    baseline: &str,
    mode: &str,
    debt: &[String],
) -> Result<Comparison, Refusal> {
    let b = baseline_of(recs, baseline)?;
    let base = &recs[b];
    if !is_str(&base.class_j) {
        return die(2, format!("baseline {baseline} records no sourceClass"));
    }
    let mut s = Scope {
        recs,
        b,
        r: b,
        rechecked: false,
        class_j: base.class_j.clone(),
        moved: false,
        unavailable: false,
        extra: vec![Vec::new(); recs.len()],
    };
    if let Some(r) = (b + 1..recs.len())
        .rev()
        .find(|&i| recs[i].is_baseline() && s.in_scope(i))
    {
        s.r = r;
        s.rechecked = true;
    }
    check(&s)?;
    for i in 0..recs.len() {
        if !(s.mine(i) && is_str(&recs[i].duplicate_of)) {
            continue;
        }
        if let Some(j) =
            (0..recs.len()).find(|&j| s.mine(j) && recs[j].id_j == recs[i].duplicate_of)
        {
            let tools = recs[i].tools();
            s.extra[j].extend(tools);
        }
    }
    s.unavailable = (b..recs.len())
        .any(|i| recs[i].is_baseline() && s.in_scope(i) && recs[i].status == "\"unavailable\"");
    s.moved = base.environment.as_ref().is_some_and(|env| {
        (0..recs.len()).any(|i| {
            i != b
                && recs[i].is_baseline()
                && s.in_scope(i)
                && recs[i].environment.as_ref().is_some_and(|o| o != env)
        })
    });
    let mut ids: Vec<String> = [s.b, s.r]
        .iter()
        .flat_map(|&k| recs[k].seen.iter().map(|o| o.id_j.clone()))
        .chain(
            (0..recs.len())
                .filter(|&i| s.mine(i))
                .map(|i| recs[i].id_j.clone()),
        )
        .collect();
    ids.sort_by(|x, y| x.as_bytes().cmp(y.as_bytes()));
    ids.dedup();
    let rows: Vec<Row> = ids.iter().map(|id| s.row(id)).collect();
    let (pass, outstanding) = verdict(&s, &rows, mode, debt);
    Ok(Comparison {
        baseline_j: base.id_j.clone(),
        baseline_t: base.id_t.clone(),
        class_t: base.class_t.clone(),
        command_t: base.source_t.clone(),
        mode: mode.to_owned(),
        pass,
        available: !(s.unavailable || s.moved),
        rows,
        outstanding,
    })
}

fn verdict(s: &Scope, rows: &[Row], mode: &str, debt: &[String]) -> (bool, Vec<String>) {
    let clear_all = mode != SELECTED_DEBT;
    let mut pass = if clear_all {
        !s.unavailable
            && !s.moved
            && !rows
                .iter()
                .any(|r| matches!(r.class, "new" | "unchanged" | "regressed" | "unavailable"))
    } else {
        !rows.iter().any(|r| r.class == "regressed")
    };
    let mut outstanding = Vec::new();
    for id in debt.iter().filter(|d| !d.is_empty()) {
        let mine: Vec<&Row> = rows.iter().filter(|r| r.id_j == *id).collect();
        if !mine.is_empty() && !mine.iter().any(|r| r.class == "cleared") {
            outstanding.push(id.clone());
            if !clear_all {
                pass = false;
            }
        }
    }
    (pass, outstanding)
}

impl Comparison {
    fn count(&self, class: &str) -> usize {
        self.rows.iter().filter(|r| r.class == class).count()
    }

    fn status(&self) -> &'static str {
        if self.available {
            "available"
        } else {
            "unavailable"
        }
    }

    /// The comparison as one compact JSON document with sorted keys and a trailing newline.
    #[must_use]
    pub fn json(&self) -> String {
        let rows: Vec<String> = self
            .rows
            .iter()
            .map(|r| {
                format!(
                    "{{\"class\":\"{}\",\"digest\":{},\"id\":{},\"locator\":{},\"sources\":{}}}",
                    r.class, r.digest_j, r.id_j, r.locator_j, r.sources_j
                )
            })
            .collect();
        let mut summary: Vec<String> = Vec::new();
        for class in CLASSES {
            if class == "unavailable" {
                summary.push(format!(
                    "\"selectedDebtOutstanding\":[{}]",
                    self.outstanding.join(",")
                ));
                summary.push(format!("\"total\":{}", self.rows.len()));
            }
            summary.push(format!("\"{class}\":{}", self.count(class)));
        }
        format!(
            "{{\"baseline\":{},\"mode\":\"{}\",\"pass\":{},\"rows\":[{}],\"schemaVersion\":1,\"sourceStatus\":\"{}\",\"summary\":{{{}}}}}\n",
            self.baseline_j,
            self.mode,
            self.pass,
            rows.join(","),
            self.status(),
            summary.join(",")
        )
    }

    /// The comparison as a Markdown page.
    #[must_use]
    pub fn markdown(&self) -> String {
        let dash = "—";
        let mut md = format!(
            "# Comparison\n\nBaseline: {} {dash} {} {dash} `{}`\nMode: {}\nSource: {}\nResult: {}\n\n| ID | Class | Digest | Sources | Locator |\n| --- | --- | --- | --- | --- |\n",
            self.baseline_t,
            self.class_t,
            self.command_t,
            self.mode,
            self.status(),
            if self.pass { "pass" } else { "fail" }
        );
        for r in &self.rows {
            let short: String = r.digest_t.chars().take(12).collect();
            let short = if short.is_empty() { dash } else { &short };
            let loc = if r.locator_t.is_empty() {
                dash
            } else {
                &r.locator_t
            };
            put!(
                md,
                "| {} | {} | {short} | {} | {loc} |\n",
                r.id_t,
                r.class,
                r.sources_t
            );
        }
        if self.rows.is_empty() {
            let empty = if self.available {
                "empty"
            } else {
                "unavailable"
            };
            put!(md, "| {dash} | {dash} | {dash} | {dash} | {empty} |\n");
        }
        let counts: Vec<String> = SUMMARY_ORDER
            .iter()
            .map(|c| format!("{c} {}", self.count(c)))
            .collect();
        put!(md, "\nSummary: {}\n", counts.join(", "));
        if !self.outstanding.is_empty() {
            let ids: Vec<&str> = self
                .outstanding
                .iter()
                .map(|j| {
                    j.strip_prefix('"')
                        .and_then(|x| x.strip_suffix('"'))
                        .unwrap_or(j)
                })
                .collect();
            put!(md, "Selected debt outstanding: {}\n", ids.join(","));
        }
        md
    }
}
