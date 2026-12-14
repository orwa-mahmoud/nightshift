//! One tool's raw output as one compact, comparable summary. Each format's parser reads the raw
//! text into a stream of a headline, the counts worth diffing, a file count and one row per
//! finding; the summary renders that stream the same way for every format. A metric whose total
//! is zero reads `unmeasured`, never 100%.

mod audit;
mod coverage;
mod eslint;
mod junit;
mod lcov;
mod sarif;
mod tsc;

use audit::audit;
use coverage::coverage;
use eslint::eslint;
use junit::junit;
use lcov::lcov;
use sarif::sarif;
use tsc::tsc;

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

/// Tabs and line breaks read as spaces, so a field stays one field.
fn nt(s: &str) -> String {
    s.replace(['\t', '\r', '\n'], " ")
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
    use super::coverage::{band, percent};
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
