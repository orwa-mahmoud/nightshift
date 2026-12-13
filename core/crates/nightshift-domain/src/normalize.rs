//! One tool's raw output as one compact, comparable summary. Each format's parser reads the raw
//! text into a stream of a headline, the counts worth diffing, a file count and one row per
//! finding; the summary renders that stream the same way for every format. A metric whose total
//! is zero reads `unmeasured`, never 100%.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::iter::Peekable;
use std::str::Chars;

use serde_json::{Map, Value};

/// The formats a summary can be read from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    EslintJson,
    Tsc,
    CoverageSummary,
    Sarif,
    NpmAudit,
    Junit,
    Lcov,
}

impl Format {
    /// The format a name selects; `pytest-junit` reads as `junit`.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "eslint-json" => Self::EslintJson,
            "tsc" => Self::Tsc,
            "coverage-summary" => Self::CoverageSummary,
            "sarif" => Self::Sarif,
            "npm-audit" => Self::NpmAudit,
            "junit" | "pytest-junit" => Self::Junit,
            "lcov" => Self::Lcov,
            _ => return None,
        })
    }

    /// The name a summary reports the format by.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::EslintJson => "eslint-json",
            Self::Tsc => "tsc",
            Self::CoverageSummary => "coverage-summary",
            Self::Sarif => "sarif",
            Self::NpmAudit => "npm-audit",
            Self::Junit => "junit",
            Self::Lcov => "lcov",
        }
    }

    /// Whether the format is read as JSON.
    #[must_use]
    pub fn json(self) -> bool {
        matches!(
            self,
            Self::EslintJson | Self::CoverageSummary | Self::Sarif | Self::NpmAudit
        )
    }
}

/// One finding: severity, file, line (0 for none), code and detail.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub severity: String,
    pub file: String,
    pub line: f64,
    pub code: String,
    pub detail: String,
}

/// What a parser read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stream {
    pub headline: String,
    pub counts: Vec<(String, f64)>,
    pub files: f64,
    pub rows: Vec<Row>,
}

fn plural(n: impl std::fmt::Display + PartialEq<u32> + Copy, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

/// A JSON number as jq prints it: integers whole, others in their shortest form.
fn jq_number(number: &serde_json::Number) -> String {
    if number.is_i64() || number.is_u64() {
        return number.to_string();
    }
    let value = number.as_f64().unwrap_or(0.0);
    if value.fract() == 0.0 && value.abs() < 1e17 {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a whole value below 1e17 fits"
        )]
        return (value as i64).to_string();
    }
    if value.abs() >= 1e17 {
        let text = format!("{value:e}");
        return match text.split_once('e') {
            Some((mantissa, exponent)) if !exponent.starts_with('-') => {
                format!("{mantissa}e+{exponent}")
            }
            _ => text,
        };
    }
    value.to_string()
}

/// jq's `tostring`, controls read as spaces: a string as itself, `-` for null.
fn cl(v: Option<&Value>) -> String {
    let text = match v {
        None | Some(Value::Null) => "-".to_owned(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => jq_number(n),
        Some(other) => other.to_string(),
    };
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// jq's `a // b`: the value unless it is absent, null or false.
fn or<'v>(v: Option<&'v Value>, fallback: &'v Value) -> &'v Value {
    match v {
        None | Some(Value::Null | Value::Bool(false)) => fallback,
        Some(x) => x,
    }
}

/// A field of a value jq can index: an object's member, nothing for null; anything else is an
/// error jq stops on.
fn field<'v>(v: &'v Value, key: &str) -> Result<Option<&'v Value>, String> {
    match v {
        Value::Object(m) => Ok(m.get(key)),
        Value::Null => Ok(None),
        _ => Err(JSON.to_owned()),
    }
}

const JSON: &str = "the input is not readable JSON";
static NULL: Value = Value::Null;

fn number_text(v: &Value) -> String {
    match v {
        Value::Number(n) => jq_number(n),
        Value::Null => "null".to_owned(),
        other => cl(Some(other)),
    }
}

fn as_number(text: &str) -> f64 {
    awk_number(text)
}

/// The leading number of a text, as awk reads one: `0` when there is none.
#[must_use]
pub fn awk_number(text: &str) -> f64 {
    let t = text.trim_start_matches([' ', '\t', '\n', '\r']);
    let b = t.as_bytes();
    let digits_from = usize::from(b.first().is_some_and(|c| matches!(c, b'+' | b'-')));
    let mut end = digits_end(b, digits_from);
    if b.get(end) == Some(&b'.') {
        end = digits_end(b, end + 1);
    }
    if end == digits_from || (end == digits_from + 1 && b[digits_from] == b'.') {
        return 0.0;
    }
    t[..exponent_end(b, end)].parse().unwrap_or(0.0)
}

/// Where the run of digits from `i` ends.
fn digits_end(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    i
}

/// Where a number ending at `end` ends once an exponent with digits is taken in.
fn exponent_end(b: &[u8], end: usize) -> usize {
    if !b.get(end).is_some_and(|c| matches!(c, b'e' | b'E')) {
        return end;
    }
    let mut e = end + 1;
    if b.get(e).is_some_and(|c| matches!(c, b'+' | b'-')) {
        e += 1;
    }
    let last = digits_end(b, e);
    if last > e {
        last
    } else {
        end
    }
}

fn row(severity: &str, file: String, line: f64, code: String, detail: String) -> Row {
    Row {
        severity: severity.to_owned(),
        file,
        line,
        code,
        detail,
    }
}

// ---------------------------------------------------------------- eslint

/// An eslint message's severity number, `-1` when it names none.
fn eslint_severity(m: &Value) -> Result<f64, String> {
    Ok(match field(m, "severity")? {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(-1.0),
        Some(Value::String(s)) => s.trim().parse::<f64>().unwrap_or(-1.0),
        _ => -1.0,
    })
}

/// An eslint message's line, `0` when it names none.
fn eslint_line(m: &Value) -> Result<f64, String> {
    Ok(match or(field(m, "line")?, &NULL) {
        Value::Null => 0.0,
        v => as_number(&number_text(v)),
    })
}

fn eslint(doc: &Value) -> Result<Stream, String> {
    let Value::Array(files) = doc else {
        return Err("the report is not a JSON array".to_owned());
    };
    let ok = files.iter().all(|f| {
        f.as_object()
            .and_then(|o| o.get("messages"))
            .is_some_and(Value::is_array)
    });
    if !ok {
        return Err("the report is not eslint file results".to_owned());
    }
    let (mut errors, mut warnings, mut paths) = (0u32, 0u32, BTreeSet::new());
    let mut rows = Vec::new();
    for f in files {
        let messages = f["messages"].as_array().map_or(&[][..], Vec::as_slice);
        if !messages.is_empty() {
            paths.insert(cl(f.get("filePath")));
        }
        for m in messages {
            let n = eslint_severity(m)?;
            let severity = if (n - 2.0).abs() < f64::EPSILON {
                errors += 1;
                "error"
            } else if (n - 1.0).abs() < f64::EPSILON {
                warnings += 1;
                "warning"
            } else {
                "note"
            };
            rows.push(row(
                severity,
                cl(f.get("filePath")),
                eslint_line(m)?,
                cl(field(m, "ruleId")?),
                cl(field(m, "message")?),
            ));
        }
    }
    let n = u32::try_from(paths.len()).unwrap_or(u32::MAX);
    Ok(Stream {
        headline: format!(
            "eslint: {}, {} in {}",
            plural(errors, "error"),
            plural(warnings, "warning"),
            plural(n, "file")
        ),
        counts: vec![
            ("errors".into(), f64::from(errors)),
            ("warnings".into(), f64::from(warnings)),
        ],
        files: f64::from(n),
        rows,
    })
}

// ---------------------------------------------------------------- coverage

/// A percentage's basis points, `-1` with nothing to measure.
fn basis(c: f64, t: f64) -> f64 {
    if t <= 0.0 {
        -1.0
    } else {
        ((c * 20000.0 + t) / (2.0 * t)).floor()
    }
}

fn percent(c: f64, t: f64) -> String {
    let b = basis(c, t);
    if b < 0.0 {
        return "unmeasured".to_owned();
    }
    format!("{}.{:02}%", (b / 100.0).floor(), b.rem_euclid(100.0))
}

fn band(c: f64, t: f64) -> &'static str {
    let b = basis(c, t);
    if b < 0.0 {
        "info"
    } else if b < 5000.0 {
        "error"
    } else if b < 8000.0 {
        "warning"
    } else {
        "note"
    }
}

fn whole(o: &Value, key: &str) -> Result<f64, String> {
    Ok(match or(field(o, key)?, &NULL) {
        Value::Number(n) => n.as_f64().unwrap_or(0.0).floor(),
        _ => 0.0,
    })
}

fn coverage(doc: &Value) -> Result<Stream, String> {
    let Value::Object(report) = doc else {
        return Err("the report is not a JSON object".to_owned());
    };
    let total = report.get("total");
    if !total.is_some_and(|totals| totals.as_object().is_some_and(|o| o.contains_key("lines"))) {
        return Err("the report has no total.lines block".to_owned());
    }
    let totals = total.unwrap_or(&NULL);
    let get = |block: &str| field(totals, block).map(|part| part.unwrap_or(&NULL));
    let (lines, statements, functions, branches) = (
        get("lines")?,
        get("statements")?,
        get("functions")?,
        get("branches")?,
    );
    let mut files: Vec<&String> = report.keys().filter(|name| *name != "total").collect();
    files.sort();
    let pct = |part: &Value| -> Result<String, String> {
        Ok(percent(whole(part, "covered")?, whole(part, "total")?))
    };
    let headline = format!(
        "coverage: lines {}, statements {}, functions {}, branches {} across {}",
        pct(lines)?,
        pct(statements)?,
        pct(functions)?,
        pct(branches)?,
        plural(u32::try_from(files.len()).unwrap_or(u32::MAX), "file")
    );
    let counts = vec![
        ("branchesCovered".into(), whole(branches, "covered")?),
        ("branchesTotal".into(), whole(branches, "total")?),
        ("functionsCovered".into(), whole(functions, "covered")?),
        ("functionsTotal".into(), whole(functions, "total")?),
        ("linesCovered".into(), whole(lines, "covered")?),
        ("linesTotal".into(), whole(lines, "total")?),
        ("statementsCovered".into(), whole(statements, "covered")?),
        ("statementsTotal".into(), whole(statements, "total")?),
    ];
    let mut rows = Vec::new();
    for name in &files {
        let entry = &report[*name];
        let empty = Value::Object(Map::new());
        let block = or(field(entry, "lines")?, &empty);
        let (covered, total) = (whole(block, "covered")?, whole(block, "total")?);
        rows.push(row(
            band(covered, total),
            cl(Some(&Value::String((*name).clone()))),
            0.0,
            "lines".to_owned(),
            format!(
                "{covered}/{total} lines covered ({})",
                percent(covered, total)
            ),
        ));
    }
    Ok(Stream {
        headline,
        counts,
        files: f64::from(u32::try_from(files.len()).unwrap_or(u32::MAX)),
        rows,
    })
}

// ---------------------------------------------------------------- sarif

/// jq's `.[]`: an array's elements, an object's values, nothing for null; anything else stops.
fn each(v: &Value) -> Result<Vec<&Value>, String> {
    match v {
        Value::Array(a) => Ok(a.iter().collect()),
        Value::Object(o) => Ok(o.values().collect()),
        Value::Null => Ok(Vec::new()),
        _ => Err(JSON.to_owned()),
    }
}

fn level(r: &Value) -> Result<&'static str, String> {
    let warning = Value::String("warning".into());
    Ok(match or(field(r, "level")?, &warning).as_str() {
        Some("error") => "error",
        Some("warning") => "warning",
        _ => "note",
    })
}

fn first_location(r: &Value) -> Result<Option<&Value>, String> {
    match field(r, "locations")? {
        None | Some(Value::Null | Value::Bool(false)) => Ok(None),
        Some(Value::Array(a)) => Ok(a.first()),
        Some(_) => Err(JSON.to_owned()),
    }
}

fn path<'v>(v: &'v Value, keys: &[&str]) -> Result<Option<&'v Value>, String> {
    let mut cur = Some(v);
    for k in keys {
        cur = match cur {
            Some(x) => field(x, k)?,
            None => None,
        };
    }
    Ok(cur)
}

fn sarif(doc: &Value) -> Result<Stream, String> {
    let Value::Object(report) = doc else {
        return Err("the report is not a JSON object".to_owned());
    };
    let Some(Value::Array(runs)) = report.get("runs") else {
        return Err("the report has no runs array".to_owned());
    };
    if let Some(version) = report.get("version") {
        if !cl(Some(version)).starts_with("2.1") {
            return Err("the report is not SARIF 2.1".to_owned());
        }
    }
    let empty = Value::Array(Vec::new());
    let mut results = Vec::new();
    for run in runs {
        results.extend(each(or(field(run, "results")?, &empty))?);
    }
    let (mut errors, mut warnings, mut notes, mut uris, mut rows) =
        (0u32, 0u32, 0u32, BTreeSet::new(), Vec::new());
    for res in &results {
        let lvl = level(res)?;
        match lvl {
            "error" => errors += 1,
            "warning" => warnings += 1,
            _ => notes += 1,
        }
        let loc = first_location(res)?;
        let dash = Value::String("-".into());
        let uri = match loc {
            None => dash.clone(),
            Some(loc) => or(
                path(loc, &["physicalLocation", "artifactLocation", "uri"])?,
                &dash,
            )
            .clone(),
        };
        let line = match loc {
            None => Value::from(0),
            Some(loc) => or(
                path(loc, &["physicalLocation", "region", "startLine"])?,
                &Value::from(0),
            )
            .clone(),
        };
        uris.insert(cl(Some(&uri)));
        let message = field(res, "message")?;
        let text = match message {
            Some(msg) => or(
                field(msg, "text")?,
                field(msg, "markdown")?.unwrap_or(&NULL),
            )
            .clone(),
            None => Value::Null,
        };
        rows.push(row(
            lvl,
            cl(Some(&uri)),
            as_number(&number_text(&line)),
            cl(field(res, "ruleId")?),
            cl(Some(&text)),
        ));
    }
    let files = u32::try_from(uris.len()).unwrap_or(u32::MAX);
    Ok(Stream {
        headline: format!(
            "sarif: {}, {}, {} in {}",
            plural(errors, "error"),
            plural(warnings, "warning"),
            plural(notes, "note"),
            plural(files, "file")
        ),
        counts: vec![
            ("errors".into(), f64::from(errors)),
            ("notes".into(), f64::from(notes)),
            ("warnings".into(), f64::from(warnings)),
        ],
        files: f64::from(files),
        rows,
    })
}

// ---------------------------------------------------------------- npm audit

fn audit(doc: &Value) -> Result<Stream, String> {
    let Value::Object(report) = doc else {
        return Err("the report is not via JSON object".to_owned());
    };
    if report.contains_key("advisories") && !report.contains_key("auditReportVersion") {
        return Err("the report predates npm audit version 7".to_owned());
    }
    let vulns = match report.get("vulnerabilities") {
        Some(Value::Object(vuln)) if report.contains_key("auditReportVersion") => vuln,
        _ => return Err("the report has no npm audit vulnerabilities object".to_owned()),
    };
    let mut names: Vec<&String> = vulns.keys().collect();
    names.sort();
    let info = Value::String("info".into());
    let sev = |vuln: &Value| -> Result<&'static str, String> {
        Ok(match or(field(vuln, "severity")?, &info).as_str() {
            Some("critical") => "critical",
            Some("high") => "high",
            Some("moderate") => "moderate",
            Some("low") => "low",
            _ => "info",
        })
    };
    let mut tally = [0u32; 5];
    let mut rows = Vec::new();
    for name in &names {
        let vuln = &vulns[*name];
        let severity = sev(vuln)?;
        let slot = ["critical", "high", "moderate", "low", "info"]
            .iter()
            .position(|known| *known == severity)
            .unwrap_or(4);
        tally[slot] += 1;
        let empty = Value::Array(Vec::new());
        let title = match or(field(vuln, "via")?, &empty) {
            Value::Array(via) if via.is_empty() => "-".to_owned(),
            Value::Array(via) => match &via[0] {
                obj @ Value::Object(_) => {
                    cl(Some(or(field(obj, "title")?, &Value::String("-".into()))))
                }
                other => cl(Some(&Value::String(number_text(other)))),
            },
            Value::String(severity) if severity.is_empty() => "-".to_owned(),
            Value::Object(obj) if obj.is_empty() => "-".to_owned(),
            Value::Number(zero) if zero.as_f64() == Some(0.0) => "-".to_owned(),
            _ => return Err(JSON.to_owned()),
        };
        let fix = match or(field(vuln, "fixAvailable")?, &Value::Bool(false)) {
            Value::Bool(false) => "none",
            _ => "available",
        };
        let dash = Value::String("-".into());
        rows.push(row(
            severity,
            cl(Some(&Value::String((*name).clone()))),
            0.0,
            cl(Some(or(field(vuln, "range")?, &dash))),
            format!("{title}; fix: {fix}"),
        ));
    }
    let [critical, high, moderate, low, slot] = tally;
    let total = u32::try_from(names.len()).unwrap_or(u32::MAX);
    Ok(Stream {
        headline: format!(
            "npm-audit: {}: {critical} critical, {high} high, {moderate} moderate, {low} low, {slot} info",
            plural(total, "vulnerable package")
        ),
        counts: vec![
            ("critical".into(), f64::from(critical)),
            ("high".into(), f64::from(high)),
            ("info".into(), f64::from(slot)),
            ("low".into(), f64::from(low)),
            ("moderate".into(), f64::from(moderate)),
            ("total".into(), f64::from(total)),
        ],
        files: f64::from(total),
        rows,
    })
}

// ---------------------------------------------------------------- tsc

/// Tabs and line breaks read as spaces, so a field stays one field.
fn nt(s: &str) -> String {
    s.replace(['\t', '\r', '\n'], " ")
}

fn strip_ansi(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if let Some(rest) = after_csi(&chars) {
                chars = rest;
                continue;
            }
        }
        out.push(c);
    }
    out
}

/// The characters after a whole `[digits;…letter` control sequence that `chars` opens, or
/// `None` when it opens none.
fn after_csi<'a>(chars: &Peekable<Chars<'a>>) -> Option<Peekable<Chars<'a>>> {
    let mut rest = chars.clone();
    if rest.next() != Some('[') {
        return None;
    }
    while let Some(&n) = rest.peek() {
        if n.is_ascii_digit() || n == ';' {
            rest.next();
            continue;
        }
        if !n.is_ascii_alphabetic() {
            return None;
        }
        rest.next();
        return Some(rest);
    }
    None
}

/// Whether `rest` opens with `error TS123: ` or `warning TS123: `.
fn diagnostic(rest: &str) -> bool {
    let Some((sev, after)) = rest.split_once(' ') else {
        return false;
    };
    if sev != "error" && sev != "warning" {
        return false;
    }
    let Some(code) = after.strip_prefix("TS") else {
        return false;
    };
    let digits = code.bytes().take_while(u8::is_ascii_digit).count();
    digits > 0 && code[digits..].starts_with(": ")
}

/// A diagnostic that names its place: `file(line,col): error TS1: …`, or as `--pretty` writes it,
/// `file:line:col - error TS1: …` at the start of a line. `(rest, file, line)`.
fn located(line: &str) -> Option<(String, String, f64)> {
    if let Some(p) = line.find("): ") {
        let (head, rest) = (&line[..=p], &line[p + 3..]);
        let paren = head.rfind('(');
        let loc = paren.map(|q| &head[q + 1..head.len() - 1]);
        let loc_ok = loc.is_some_and(|l| {
            l.split_once(',').is_some_and(|(a, b)| {
                !a.is_empty()
                    && !b.is_empty()
                    && a.bytes().chain(b.bytes()).all(|c| c.is_ascii_digit())
            })
        });
        if loc_ok && diagnostic(rest) {
            let q = paren.unwrap_or(0);
            let ln = awk_number(loc.unwrap_or_default().split(',').next().unwrap_or(""));
            return Some((rest.to_owned(), head[..q].to_owned(), ln));
        }
    }
    let d = line.find(" - ")?;
    if line.starts_with([' ', '\t']) {
        return None;
    }
    let (head, rest) = (&line[..d], &line[d + 3..]);
    let parts: Vec<&str> = head.split(':').collect();
    let n = parts.len();
    let nums = n >= 3
        && [parts[n - 2], parts[n - 1]]
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|c| c.is_ascii_digit()));
    (nums && diagnostic(rest)).then(|| {
        (
            rest.to_owned(),
            parts[..n - 2].join(":"),
            awk_number(parts[n - 2]),
        )
    })
}

/// The error count a `Found N errors` summary line gives.
fn found_summary(line: &str) -> Option<f64> {
    let rest = line.strip_prefix("Found ")?;
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    (digits > 0 && rest[digits..].starts_with(" error"))
        .then(|| awk_number(line.split_whitespace().nth(1).unwrap_or("")))
}

/// A tsc report being read line by line.
#[derive(Default)]
struct TscRead {
    errors: u32,
    warnings: u32,
    summaries: u32,
    /// The error count the summary line gives.
    counted: f64,
    /// Lines that are neither a diagnostic nor a summary.
    noise: u32,
    rows: Vec<Row>,
    seen: BTreeSet<String>,
}

impl TscRead {
    fn line(&mut self, line: &str) {
        if line.chars().all(|c| c == ' ' || c == '\t') {
            return;
        }
        if let Some((rest, file, ln)) = located(line) {
            self.emit(&rest, &file, ln);
        } else if diagnostic(line) {
            self.emit(line, "-", 0.0);
        } else if let Some(found) = found_summary(line) {
            self.summaries += 1;
            self.counted = found;
        } else {
            self.noise += 1;
        }
    }

    /// One diagnostic, `rest` reading `error TS1: message`, at `file` and `line`.
    fn emit(&mut self, rest: &str, file: &str, line: f64) {
        let (sev, r2) = rest.split_once(' ').unwrap_or((rest, ""));
        let (code, msg) = r2.split_once(' ').unwrap_or((r2, ""));
        let code = code.strip_suffix(':').unwrap_or(code);
        if sev == "error" {
            self.errors += 1;
        } else {
            self.warnings += 1;
        }
        self.rows
            .push(row(sev, nt(file), line.trunc(), nt(code), nt(msg)));
        if file != "-" {
            self.seen.insert(file.to_owned());
        }
    }

    /// Whether the reading holds together: one report at most, some diagnostics when there is
    /// other output, and the summary's count matching the errors read.
    fn agrees(&self) -> Result<(), String> {
        if self.summaries > 1 {
            return Err("the input holds more than one TypeScript report".to_owned());
        }
        if self.rows.is_empty() && self.summaries == 0 && self.noise > 0 {
            return Err("the input holds no TypeScript diagnostics".to_owned());
        }
        let (counted, errors) = (self.counted, self.errors);
        if self.summaries == 1 && (counted - f64::from(errors)).abs() > f64::EPSILON {
            return Err(format!(
                "the report counts {} error{} and this parser read {errors}",
                whole_text(counted),
                if (counted - 1.0).abs() < f64::EPSILON {
                    ""
                } else {
                    "s"
                }
            ));
        }
        Ok(())
    }
}

fn tsc(text: &str) -> Result<Stream, String> {
    let mut read = TscRead::default();
    if !text.is_empty() {
        for raw in text.strip_suffix('\n').unwrap_or(text).split('\n') {
            read.line(&strip_ansi(raw.strip_suffix('\r').unwrap_or(raw)));
        }
    }
    read.agrees()?;
    let TscRead {
        errors,
        warnings,
        rows,
        seen,
        ..
    } = read;
    let files = u32::try_from(seen.len()).unwrap_or(u32::MAX);
    Ok(Stream {
        headline: format!(
            "tsc: {}, {} in {}",
            plural(errors, "error"),
            plural(warnings, "warning"),
            plural(files, "file")
        ),
        counts: vec![
            ("errors".into(), f64::from(errors)),
            ("warnings".into(), f64::from(warnings)),
        ],
        files: f64::from(files),
        rows,
    })
}

// ---------------------------------------------------------------- lcov

fn lcov(text: &str) -> Result<Stream, String> {
    let (mut sf, mut lf, mut lh, mut have) = (String::new(), 0.0, 0.0, false);
    let (mut files, mut tlf, mut tlh) = (0u32, 0.0, 0.0);
    let mut rows = Vec::new();
    let mut record = |sf: &str, lf: f64, lh: f64, rows: &mut Vec<Row>| {
        files += 1;
        tlf += lf;
        tlh += lh;
        rows.push(row(
            band(lh, lf),
            nt(sf),
            0.0,
            "lines".to_owned(),
            format!(
                "{}/{} lines covered ({})",
                lh.trunc(),
                lf.trunc(),
                percent(lh, lf)
            ),
        ));
    };
    for raw in text.lines() {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if line.chars().all(|c| c == ' ' || c == '\t') {
            continue;
        }
        if let Some(v) = line.strip_prefix("SF:") {
            v.clone_into(&mut sf);
            (lf, lh, have) = (0.0, 0.0, true);
        } else if let Some(v) = line.strip_prefix("LF:") {
            lf = awk_number(v);
        } else if let Some(v) = line.strip_prefix("LH:") {
            lh = awk_number(v);
        } else if line == "end_of_record" && have {
            record(&sf, lf, lh, &mut rows);
            have = false;
        }
    }
    if have {
        record(&sf, lf, lh, &mut rows);
    }
    if files == 0 {
        return Err("the input holds no lcov SF records".to_owned());
    }
    Ok(Stream {
        headline: format!(
            "lcov: {} lines covered, {}/{} in {}",
            percent(tlh, tlf),
            tlh.trunc(),
            tlf.trunc(),
            plural(files, "file")
        ),
        counts: vec![("linesCovered".into(), tlh), ("linesTotal".into(), tlf)],
        files: f64::from(files),
        rows,
    })
}

// ---------------------------------------------------------------- junit

/// An attribute of one element's text, entities read; empty when it has none.
fn attribute(tag: &str, key: &str) -> String {
    let b = tag.as_bytes();
    let pat = format!("{key}=");
    let mut from = 0;
    while let Some(at) = tag[from..].find(&pat) {
        let at = from + at;
        from = at + 1;
        let before_ok = at > 0 && matches!(b[at - 1], b' ' | b'\t' | b'\r' | b'\n');
        let q = b.get(at + pat.len()).copied();
        if !before_ok || !matches!(q, Some(b'"' | b'\'')) {
            continue;
        }
        let q = char::from(q.unwrap_or(b'"'));
        let v = &tag[at + pat.len() + 1..];
        let Some(end) = v.find(q) else {
            return String::new();
        };
        return v[..end]
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&apos;", "'")
            .replace("&amp;", "&");
    }
    String::new()
}

/// The text with CDATA sections and comments cut out, scanning left to right; the reason when
/// one never ends.
fn decontent(mut s: &str) -> (String, Option<&'static str>) {
    let mut out = String::new();
    loop {
        let (ci, mi) = (s.find("<![CDATA["), s.find("<!--"));
        let cdata = match (ci, mi) {
            (None, None) => break,
            (Some(c), Some(m)) => c < m,
            (Some(_), None) => true,
            (None, Some(_)) => false,
        };
        let (start, open, close, torn) = if cdata {
            (ci.unwrap_or(0), 9, "]]>", "an unterminated CDATA section")
        } else {
            (mi.unwrap_or(0), 4, "-->", "an unterminated comment")
        };
        out.push_str(&s[..start]);
        s = &s[start + open..];
        let Some(j) = s.find(close) else {
            return (out, Some(torn));
        };
        s = &s[j + 3..];
    }
    out.push_str(s);
    (out, None)
}

/// An element's text up to the first `>` outside a quoted value.
fn tag_text(rec: &str) -> &str {
    let mut q: Option<char> = None;
    for (i, c) in rec.char_indices() {
        if let Some(open) = q {
            if c == open {
                q = None;
            }
            continue;
        }
        if c == '"' || c == '\'' {
            q = Some(c);
            continue;
        }
        if c == '>' {
            return &rec[..i];
        }
    }
    rec
}

/// A `JUnit` report read element by element: the suite stack, the open test case, and the rows.
#[derive(Default)]
struct Reader {
    depth: usize,
    leaf: Vec<bool>,
    counts: Vec<[f64; 4]>,
    total: [f64; 4],
    leaves: u32,
    bad: Option<&'static str>,
    saw: bool,
    cases: i64,
    class: String,
    case: String,
    rows: Vec<Row>,
}

impl Reader {
    fn new() -> Self {
        Self {
            leaf: vec![false],
            counts: vec![[0.0; 4]],
            class: "-".to_owned(),
            case: "-".to_owned(),
            ..Self::default()
        }
    }

    /// One suite leaves the stack. Only a leaf carries counts: a report that nests its suites
    /// states the same tests on the outer suite and on each inside it.
    fn pop(&mut self) {
        if self.depth == 0 {
            self.bad = Some("a testsuite that closes without opening");
            return;
        }
        let d = self.depth;
        self.depth -= 1;
        if !self.leaf[d] {
            return;
        }
        self.leaves += 1;
        for (t, c) in self.total.iter_mut().zip(self.counts[d]) {
            *t += c;
        }
    }

    fn suite(&mut self, tag: &str, closing: bool) {
        if closing {
            self.pop();
            return;
        }
        self.saw = true;
        self.depth += 1;
        let d = self.depth;
        if self.counts.len() <= d {
            self.counts.resize(d + 1, [0.0; 4]);
            self.leaf.resize(d + 1, false);
        }
        self.counts[d] =
            ["tests", "failures", "errors", "skipped"].map(|k| awk_number(&attribute(tag, k)));
        self.leaf[d] = true;
        if d > 1 {
            self.leaf[d - 1] = false;
        }
        if tag.ends_with('/') {
            self.pop();
        }
    }

    fn case(&mut self, tag: &str, closing: bool) {
        if closing {
            self.cases -= 1;
            if self.cases < 0 {
                self.bad = Some("a testcase that closes without opening");
            }
            return;
        }
        let or_dash = |v: String| if v.is_empty() { "-".to_owned() } else { v };
        self.class = or_dash(attribute(tag, "classname"));
        self.case = or_dash(attribute(tag, "name"));
        if !tag.ends_with('/') {
            self.cases += 1;
        }
    }

    /// One record of the document split at `<`.
    fn element(&mut self, rec: &str) {
        let tag = tag_text(rec);
        let (closing, open) = tag.strip_prefix('/').map_or((false, tag), |o| (true, o));
        let name = open
            .find([' ', '\t', '\r', '\n', '/'])
            .map_or(open, |i| &open[..i]);
        match name {
            "testsuite" => self.suite(tag, closing),
            "testcase" => self.case(tag, closing),
            "failure" | "error" if !closing => {
                let t = attribute(tag, "type");
                let detail = if t.is_empty() {
                    nt(&self.case)
                } else {
                    format!("{} ({})", nt(&self.case), nt(&t))
                };
                let class = nt(&self.class);
                self.rows
                    .push(row("error", class, 0.0, name.to_owned(), detail));
            }
            _ => {}
        }
    }

    /// The stream, or why the report cannot be read: torn, malformed, or unfinished.
    fn finish(self, torn: Option<&str>) -> Result<Stream, String> {
        if let Some(t) = torn {
            return Err(format!("the report ends inside {t}"));
        }
        if let Some(b) = self.bad {
            return Err(format!("the report holds {b}"));
        }
        if self.depth > 0 {
            return Err("the report ends with an unclosed testsuite element".to_owned());
        }
        if self.cases > 0 {
            return Err("the report ends with an unclosed testcase element".to_owned());
        }
        if !self.saw {
            return Err("the input holds no JUnit testsuite element".to_owned());
        }
        let [tests, failures, errors, skipped] = self.total.map(f64::trunc);
        let word = |n: f64, one: &str, many: &str| {
            format!(
                "{n} {}",
                if (n - 1.0).abs() < f64::EPSILON {
                    one
                } else {
                    many
                }
            )
        };
        Ok(Stream {
            headline: format!(
                "junit: {}, {}, {}, {skipped} skipped in {}",
                word(tests, "test", "tests"),
                word(failures, "failure", "failures"),
                word(errors, "error", "errors"),
                plural(self.leaves, "suite")
            ),
            counts: vec![
                ("errors".into(), errors),
                ("failures".into(), failures),
                ("skipped".into(), skipped),
                ("tests".into(), tests),
            ],
            files: f64::from(self.leaves),
            rows: self.rows,
        })
    }
}

fn junit(text: &str) -> Result<Stream, String> {
    let mut doc = String::new();
    for line in text.strip_suffix('\n').unwrap_or(text).split('\n') {
        if text.is_empty() {
            break;
        }
        doc.push_str(line);
        doc.push('\n');
    }
    let (body, torn) = decontent(&doc);
    let mut reader = Reader::new();
    if body.rfind('<').is_some_and(|lt| !body[lt..].contains('>')) {
        reader.bad = Some("a tag that never closes");
    }
    for rec in body.split('<').filter(|r| !r.is_empty()) {
        reader.element(rec);
    }
    reader.finish(torn)
}

// ---------------------------------------------------------------- the summary

/// Read one tool's output; `Err` names why nothing could be summarized.
///
/// # Errors
/// The input is not the format's shape.
pub fn parse(format: Format, text: &str) -> Result<Stream, String> {
    if format.json() {
        let doc: Value = serde_json::from_str(text).map_err(|_| JSON.to_owned())?;
        return match format {
            Format::EslintJson => eslint(&doc),
            Format::CoverageSummary => coverage(&doc),
            Format::Sarif => sarif(&doc),
            _ => audit(&doc),
        };
    }
    match format {
        Format::Tsc => tsc(text),
        Format::Lcov => lcov(text),
        _ => junit(text),
    }
}

/// Printable ASCII only, single-spaced, trimmed: each byte outside ` `..`~` reads as a space.
#[must_use]
pub fn safe(text: &str) -> String {
    let spaced: String = text
        .bytes()
        .map(|b| {
            if (b' '..=b'~').contains(&b) {
                char::from(b)
            } else {
                ' '
            }
        })
        .collect();
    spaced
        .split(' ')
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn sanitize(text: &str) -> String {
    let s = safe(text);
    let s = if s.len() > 100 {
        format!("{}...", &s[..97])
    } else {
        s
    };
    if s.is_empty() {
        "-".to_owned()
    } else {
        s
    }
}

fn rank(severity: &str) -> u8 {
    match severity {
        "critical" => 5,
        "error" | "high" => 4,
        "warning" | "moderate" => 3,
        "note" | "low" => 2,
        "info" => 1,
        _ => 0,
    }
}

/// The counts in label order.
fn sorted_counts(s: &Stream) -> Vec<(String, f64)> {
    let mut c = s.counts.clone();
    c.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    c
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a count prints as a whole number, as %d does"
)]
fn whole_text(n: f64) -> String {
    (n.trunc() as i64).to_string()
}

/// The text the result digest covers: the format, the headline and every count in label order.
#[must_use]
pub fn digest_preimage(format: Format, s: &Stream) -> String {
    let mut out = format!("normalize-output\t1\t{}\t{}\n", format.name(), s.headline);
    for (label, value) in sorted_counts(s) {
        put!(out, "{label}\t{}\n", whole_text(value));
    }
    out
}

/// The rows as the summary orders them: severity descending, then file, line, code and detail.
fn ordered(s: &Stream) -> Vec<(String, String, i64, String, String)> {
    let mut keyed: Vec<String> = s
        .rows
        .iter()
        .map(|r| {
            let sev = sanitize(&r.severity);
            #[expect(
                clippy::cast_possible_truncation,
                reason = "a line number prints as %d does"
            )]
            let line = r.line.trunc() as i64;
            format!(
                "{}\t{}\t{line:09}\t{}\t{}\t{sev}",
                5 - rank(&sev),
                sanitize(&r.file),
                sanitize(&r.code),
                sanitize(&r.detail)
            )
        })
        .collect();
    keyed.sort_unstable_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
    keyed
        .iter()
        .map(|k| {
            let f: Vec<&str> = k.split('\t').collect();
            (
                f[5].to_owned(),
                f[1].to_owned(),
                f[2].parse().unwrap_or(0),
                f[3].to_owned(),
                f[4].to_owned(),
            )
        })
        .collect()
}

/// Where a summary came from and how it is anchored.
pub struct Source<'a> {
    pub format: Format,
    pub digest: &'a str,
    pub source: &'a str,
    /// The input path as given, printable.
    pub input: &'a str,
    /// The input's file name, printable.
    pub basename: &'a str,
}

/// The summary, as Markdown or JSON, with the first `top` rows.
#[must_use]
pub fn render(s: &Stream, src: &Source<'_>, top: usize, json: bool) -> String {
    let rows = ordered(s);
    let shown: Vec<_> = rows.iter().take(top).collect();
    let counts = sorted_counts(s);
    if json {
        let jesc = |t: &str| t.replace('\\', "\\\\").replace('"', "\\\"");
        let mut out = String::from("{\"counts\":{");
        let pairs: Vec<String> = counts
            .iter()
            .map(|(l, v)| format!("\"{}\":{}", jesc(l), whole_text(*v)))
            .collect();
        out.push_str(&pairs.join(","));
        put!(
            out,
            "}},\"digest\":\"{}\",\"files\":{},\"format\":\"{}\",\"headline\":\"{}\",\"input\":\"{}\",\"items\":[",
            jesc(src.digest),
            whole_text(s.files),
            jesc(src.format.name()),
            jesc(&s.headline),
            jesc(src.basename)
        );
        let items: Vec<String> = shown
            .iter()
            .map(|(sev, file, line, code, msg)| {
                let line = if *line == 0 { "null".to_owned() } else { line.to_string() };
                format!(
                    "{{\"code\":\"{}\",\"file\":\"{}\",\"line\":{line},\"message\":\"{}\",\"severity\":\"{}\"}}",
                    jesc(code),
                    jesc(file),
                    jesc(msg),
                    jesc(sev)
                )
            })
            .collect();
        out.push_str(&items.join(","));
        put!(
            out,
            "],\"shown\":{},\"source\":\"{}\",\"total\":{},\"version\":1}}\n",
            shown.len(),
            jesc(src.source),
            rows.len()
        );
        return out;
    }
    let md = |t: &str| t.replace('|', "\\|");
    let mut out = format!("{}\n\n", s.headline);
    if !shown.is_empty() {
        out.push_str(
            "| severity | file | line | code | detail |\n| --- | --- | --- | --- | --- |\n",
        );
        for (sev, file, line, code, msg) in &shown {
            let line = if *line == 0 {
                "-".to_owned()
            } else {
                line.to_string()
            };
            put!(
                out,
                "| {} | {} | {line} | {} | {} |\n",
                md(sev),
                md(file),
                md(code),
                md(msg)
            );
        }
        out.push('\n');
    }
    put!(out, "showing {} of {} items\n", shown.len(), rows.len());
    put!(out, "result: sha256:{}\n", src.digest);
    put!(out, "source: {} sha256:{}\n", src.input, src.source);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_read_and_print_as_awk_and_jq_do() {
        assert!((awk_number(" 12abc") - 12.0).abs() < f64::EPSILON);
        assert!((awk_number("x") - 0.0).abs() < f64::EPSILON);
        assert!((awk_number("3.5e1z") - 35.0).abs() < f64::EPSILON);
        let n =
            |t: &str| jq_number(&serde_json::from_str::<serde_json::Number>(t).expect("a number"));
        assert_eq!(n("3.0"), "3");
        assert_eq!(n("1.5"), "1.5");
        assert_eq!(n("1e100"), "1e+100");
    }

    #[test]
    fn coverage_percent_is_unmeasured_with_nothing_to_measure() {
        assert_eq!(percent(1.0, 3.0), "33.33%");
        assert_eq!(percent(0.0, 0.0), "unmeasured");
        assert_eq!(band(0.0, 0.0), "info");
    }

    #[test]
    fn rows_sort_by_severity_then_place() {
        let s = Stream {
            rows: vec![
                row("note", "b".into(), 2.0, "x".into(), "d".into()),
                row("error", "z".into(), 9.0, "x".into(), "d".into()),
                row("error", "a".into(), 10.0, "x".into(), "d".into()),
            ],
            ..Stream::default()
        };
        let files: Vec<String> = ordered(&s).into_iter().map(|r| r.1).collect();
        assert_eq!(files, vec!["a", "z", "b"]);
    }
}
