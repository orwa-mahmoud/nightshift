//! A `JUnit` XML report: each failed or errored test as a row.

use super::{awk_number, counted, nt, row, Row, Stream};

/// White space as XML has it.
const SPACE: [char; 4] = [' ', '\t', '\r', '\n'];

/// An attribute of one element's text, entities read; empty when it has none. Attributes are read in
/// order, name, equals sign, quoted value, so a quoted value that looks like another attribute is
/// never taken for one.
pub(super) fn attribute(tag: &str, key: &str) -> String {
    let mut rest = tag.find(SPACE).map_or("", |at| &tag[at..]);
    loop {
        rest = rest.trim_start_matches([' ', '\t', '\r', '\n', '/']);
        if rest.is_empty() {
            return String::new();
        }
        let end = rest
            .find([' ', '\t', '\r', '\n', '=', '/'])
            .unwrap_or(rest.len());
        let name = &rest[..end];
        rest = rest[end..].trim_start_matches(SPACE);
        let Some(value) = rest.strip_prefix('=') else {
            continue;
        };
        rest = value.trim_start_matches(SPACE);
        let Some(quote) = rest.chars().next().filter(|c| matches!(c, '"' | '\'')) else {
            continue;
        };
        let Some((value, after)) = rest[1..].split_once(quote) else {
            return String::new();
        };
        if name == key {
            return unescaped(value);
        }
        rest = after;
    }
}

fn unescaped(value: &str) -> String {
    value
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// The text with CDATA sections and comments cut out, scanning left to right; the reason when
/// one never ends.
pub(super) fn decontent(mut s: &str) -> (String, Option<&'static str>) {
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
pub(super) fn tag_text(rec: &str) -> &str {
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
pub(super) struct Reader {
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
                counted(self.leaves, "suite")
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

pub(super) fn junit(text: &str) -> Result<Stream, String> {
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
