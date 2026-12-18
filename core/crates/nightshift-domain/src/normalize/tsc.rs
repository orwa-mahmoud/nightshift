//! The TypeScript compiler's text output: each diagnostic as a row, read past colour codes.

use super::{awk_number, nt, plural, row, whole_text, BTreeSet, Chars, Peekable, Row, Stream};

pub(super) fn strip_ansi(line: &str) -> String {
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
pub(super) fn after_csi<'a>(chars: &Peekable<Chars<'a>>) -> Option<Peekable<Chars<'a>>> {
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
pub(super) fn diagnostic(rest: &str) -> bool {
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
pub(super) fn located(line: &str) -> Option<(String, String, f64)> {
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
pub(super) fn found_summary(line: &str) -> Option<f64> {
    let rest = line.strip_prefix("Found ")?;
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    (digits > 0 && rest[digits..].starts_with(" error"))
        .then(|| awk_number(line.split_whitespace().nth(1).unwrap_or("")))
}

/// A tsc report being read line by line.
#[derive(Default)]
pub(super) struct TscRead {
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

pub(super) fn tsc(text: &str) -> Result<Stream, String> {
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
