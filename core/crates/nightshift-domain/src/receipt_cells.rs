//! An index row's usage cells, read from a receipt: the five token figures, working and paused
//! seconds, the usage and time cells as a person reads them, input plus output, and which token
//! dimensions were measured. The runtime section is read when there is one; an older receipt's
//! stacked blocks are summed; older wordings still read.

use std::fmt::Write as _;
use std::sync::LazyLock;

use regex::Regex;

use crate::receipt_sessions::legacy_blocks;
use crate::session_words::{duration, is_count, parse_seconds, scale};
use crate::stretch;

static COMMENT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^<!--[ \t]*tokens[ \t]+(.*)-->").expect("compiles"));
static EXACT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"exact:[ \t]*([0-9]+ / [0-9]+ / [0-9]+ / [0-9]+ / [0-9]+)").expect("compiles")
});
static SHARED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^<!-- shared [^ ]+( [0-9-]+)+ -->$").expect("compiles"));
static UNAVAILABLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\| (input|output) \| unavailable \|").expect("compiles"));

const DIMS: [&str; 5] = ["input", "cache_write", "cache_read", "output", "reasoning"];

/// The cells, tab separated, in the shell's order.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Cells {
    pub tokens: [i128; 5],
    pub work: i128,
    pub pause: i128,
    pub usage: String,
    pub time: String,
    pub measured: String,
    /// The item its work is counted with, when the two could not be told apart.
    pub counted_with: Option<String>,
}

impl Cells {
    /// The tab-separated line the shell prints.
    #[must_use]
    pub fn line(&self) -> String {
        let t = &self.tokens;
        format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            t[0],
            t[1],
            t[2],
            t[3],
            t[4],
            self.work,
            self.pause,
            self.usage,
            self.time,
            t[0] + t[3],
            self.measured
        )
    }
}

/// A Time cell: `12m 0s working · 3m 0s paused`, or `—` when both are zero.
#[must_use]
pub fn time_cell(work: i128, pause: i128) -> String {
    match (work, pause) {
        (0, 0) => "—".to_owned(),
        (w, p) if p > 0 => format!(
            "{} working · {} paused",
            duration(&w.to_string()),
            duration(&p.to_string())
        ),
        (w, _) => format!("{} working", duration(&w.to_string())),
    }
}

fn named_usage(t: &[i128; 5]) -> String {
    DIMS.iter()
        .zip(t)
        .map(|(d, v)| format!("{d} {}", scale(&v.to_string())))
        .collect::<Vec<_>>()
        .join(" · ")
}

/// An older receipt's counted blocks, summed; a measure is off only when every block says so.
#[must_use]
pub fn legacy_cells(blocks: &[[String; 7]]) -> Cells {
    let mut c = Cells::default();
    let (mut tokens, mut tokoff, mut times, mut timeoff) = (0, 0, 0, 0);
    for [_, _, w, p, tok, off, _] in blocks {
        if tok == "off" {
            tokoff += 1;
        } else if add_tokens(&mut c, tok) {
            tokens += 1;
        }
        if off == "1" {
            timeoff += 1;
        } else if add_time(&mut c, w, p) {
            times += 1;
        }
    }
    c.usage = summed_cell(tokens, tokoff, || named_usage(&c.tokens));
    c.time = summed_cell(times, timeoff, || time_cell(c.work, c.pause));
    if tokens > 0 { "11111" } else { "00000" }.clone_into(&mut c.measured);
    c
}

/// Whether `v` is a written figure, neither empty nor `-`.
fn written(v: &str) -> bool {
    !v.is_empty() && v != "-"
}

/// Adds a block's token figures to the sums; whether the block had any.
fn add_tokens(c: &mut Cells, tok: &str) -> bool {
    if !written(tok) {
        return false;
    }
    for (sum, v) in c.tokens.iter_mut().zip(tok.split_whitespace()) {
        *sum += v.parse::<i128>().unwrap_or(0);
    }
    true
}

/// Adds a block's working and paused time to the sums; whether the block had a working figure.
fn add_time(c: &mut Cells, w: &str, p: &str) -> bool {
    if !written(w) {
        return false;
    }
    c.work += i128::from(parse_seconds(w));
    if written(p) {
        c.pause += i128::from(parse_seconds(p));
    }
    true
}

/// A summed measure's cell: the sum when any block measured it, `off` when blocks turned it
/// off, `—` otherwise.
fn summed_cell(measured: usize, off: usize, sum: impl FnOnce() -> String) -> String {
    if measured > 0 {
        sum()
    } else if off > 0 {
        "off".to_owned()
    } else {
        "—".to_owned()
    }
}

/// The shared Cursor turns a runtime section lists, one `identity dims…` line each.
#[must_use]
pub fn shared_readings(text: &str) -> Vec<Vec<String>> {
    let gated = text.lines().any(|l| l.starts_with("<!-- usage -->"));
    let mut on = !gated;
    let mut out = Vec::new();
    for line in text.split_terminator('\n') {
        if line.starts_with("<!-- usage -->") {
            on = true;
            continue;
        }
        if line.starts_with("<!-- /usage -->") {
            on = false;
        }
        let f: Vec<&str> = line.split_whitespace().collect();
        if on && SHARED.is_match(line) && f.len() == 9 {
            out.push(f[2..8].iter().map(|s| (*s).to_owned()).collect());
        }
    }
    out
}

/// An index row's usage cell from a receipt's tokens marker, and which dimensions it measured.
#[must_use]
pub fn usage_words(values: &[&str; 5], flags: &str) -> (String, String) {
    let (mut words, mut measured) = (Vec::new(), String::new());
    for (j, (dim, v)) in DIMS.iter().zip(values).enumerate() {
        let shared = flags.as_bytes().get(j) == Some(&b'1');
        let word = if is_count(v) {
            measured.push('1');
            if shared {
                format!("{} + not attributable", scale(v))
            } else {
                scale(v)
            }
        } else {
            measured.push('0');
            if shared {
                "not attributable".to_owned()
            } else {
                "unavailable".to_owned()
            }
        };
        words.push(format!("{dim} {word}"));
    }
    let out = if measured == "00000" && flags == "00000" {
        "unavailable".to_owned()
    } else {
        words.join(" · ")
    };
    (out, measured)
}

fn section_only(text: &str) -> String {
    let mut on = false;
    let mut out = String::new();
    for line in text.split_terminator('\n') {
        if line.starts_with("<!-- usage -->") {
            on = true;
            continue;
        }
        if line.starts_with("<!-- /usage -->") {
            on = false;
        }
        if on {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

fn first_cell(text: &str, prefix: &str) -> Option<String> {
    text.lines()
        .find_map(|l| l.strip_prefix(prefix))
        .map(|rest| {
            let rest = rest.trim_start_matches([' ', '\t']);
            rest.find(" |")
                .map_or(rest, |at| &rest[..at])
                .trim_end()
                .to_owned()
        })
}

/// Read the receipt `text` (the chosen file's text, or `None` when there is none) into its cells.
/// `exact` is the working and paused seconds the item's session records add up to, when any
/// session carries a working figure.
#[must_use]
pub fn usage_cells(text: Option<&str>, exact: Option<(i128, i128)>) -> Cells {
    let mut c = Cells {
        usage: "—".into(),
        time: "—".into(),
        measured: "00000".into(),
        ..Cells::default()
    };
    let Some(full) = text else { return c };
    let has_section = full.lines().any(|l| l.starts_with("<!-- usage -->"));
    let f = if has_section {
        section_only(full)
    } else {
        full.to_owned()
    };
    if !has_section {
        let legacy = legacy_blocks(full);
        if legacy.len() > 1 {
            return legacy_cells(&legacy);
        }
    }
    tokens(&f, &mut c);
    time(&f, &mut c);
    settle(&f, exact, &mut c);
    c.counted_with = stretch::counted_with(&crate::receipt_sessions::session_data(full));
    if let Some(item) = &c.counted_with {
        let words = stretch::counted_words(item);
        if c.measured == "00000" && c.usage != "off" {
            c.usage.clone_from(&words);
        }
        if c.time == "—" {
            c.time = words;
        } else if c.time != "off" {
            put!(c.time, " · the rest {words}");
        }
    }
    c
}

/// The cells once the section's own notes have their say: an unavailable reading, the exact
/// session time, and a measure turned off.
fn settle(f: &str, exact: Option<(i128, i128)>, c: &mut Cells) {
    if f.lines().any(|l| UNAVAILABLE.is_match(l)) && c.measured == "11111" {
        "unavailable".clone_into(&mut c.usage);
        "00000".clone_into(&mut c.measured);
    }
    if let Some((work, pause)) = exact.filter(|_| c.time != "—") {
        c.work = work;
        c.pause = pause;
        c.time = time_cell(work, pause);
    }
    if f.lines().any(|l| l == "**Tokens:** off") {
        "off".clone_into(&mut c.usage);
    }
    if f.lines().any(|l| l == "**Time:** off") {
        "off".clone_into(&mut c.time);
    }
    if c.usage == "off" {
        "00000".clone_into(&mut c.measured);
    }
}

fn tokens(f: &str, c: &mut Cells) {
    let comment = f.lines().find_map(|l| {
        COMMENT
            .captures(l)
            .map(|m| format!("{}{}", &m[1], &l[m.get(0).map_or(0, |g| g.end())..]))
    });
    let comment = comment.map_or_default(|s| s.trim_end().to_owned());
    if !comment.is_empty() {
        comment_tokens(f, &comment, c);
        return;
    }
    if let Some(m) = f.lines().find_map(|l| EXACT.captures(l)) {
        for (sum, s) in c.tokens.iter_mut().zip(m[1].split(" / ")) {
            *sum = s.parse().unwrap_or(0);
        }
        "11111".clone_into(&mut c.measured);
        c.usage = named_usage(&c.tokens);
    }
}

/// Fills the token cells from the receipt's usage comment, with each of the five counts marked
/// measured when any shared reading recorded it.
fn comment_tokens(f: &str, comment: &str, c: &mut Cells) {
    let mut v: Vec<&str> = comment.split_whitespace().take(5).collect();
    v.resize(5, "");
    let flags = measured_flags(f);
    let (usage, measured) = usage_words(&[v[0], v[1], v[2], v[3], v[4]], &flags);
    c.usage = usage;
    c.measured = measured;
    for (sum, s) in c.tokens.iter_mut().zip(&v) {
        *sum = if is_count(s) {
            s.parse().unwrap_or(0)
        } else {
            0
        };
    }
}

/// One `1` or `0` per token count: `1` when some shared reading recorded that count.
fn measured_flags(f: &str) -> String {
    let mut flags = [false; 5];
    for reading in shared_readings(f) {
        for (i, d) in reading.iter().skip(1).take(5).enumerate() {
            flags[i] |= is_count(d);
        }
    }
    flags.iter().map(|b| if *b { '1' } else { '0' }).collect()
}

fn time(f: &str, c: &mut Cells) {
    if let Some(work) = first_cell(f, "| working |") {
        c.work = i128::from(parse_seconds(&work));
        if let Some(pause) = f.lines().find_map(|l| l.strip_prefix("| paused |")) {
            let p = pause.trim_start_matches([' ', '\t']);
            let p = p.find(" |").map_or(p, |at| &p[..at]);
            let p = p.find('(').map_or(p, |at| &p[..at]).trim_end();
            c.pause = i128::from(parse_seconds(p));
        }
        c.time = time_cell(c.work, c.pause);
        return;
    }
    let Some(raw) = f.lines().find_map(|l| l.strip_prefix("**Duration:**")) else {
        return;
    };
    let raw = raw.trim_start_matches([' ', '\t']);
    let work = if let Some(at) = raw.find(" working") {
        &raw[..at]
    } else if let Some(at) = raw.find(" (") {
        &raw[..at]
    } else {
        raw
    };
    c.work = i128::from(parse_seconds(work.trim_end()));
    if let Some(at) = raw.find(" paused ") {
        let p = &raw[at + " paused ".len()..];
        let p = p.find(',').map_or(p, |i| &p[..i]);
        let p = p.find(')').map_or(p, |i| &p[..i]);
        c.pause = i128::from(parse_seconds(p.trim_end()));
    }
    c.time = time_cell(c.work, c.pause);
}

/// The working and paused seconds an item's session lines add up to, when any carries a working
/// figure.
#[must_use]
pub fn exact_time(data: &str) -> Option<(i128, i128)> {
    let (mut work, mut pause, mut seen) = (0, 0, false);
    for line in data.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.get(3).is_some_and(|w| is_count(w)) {
            work += f[3].parse::<i128>().unwrap_or(0);
            seen = true;
            for x in f.iter().skip(4) {
                if let Some(p) = x.strip_prefix("paused=").filter(|p| is_count(p)) {
                    pause += p.parse::<i128>().unwrap_or(0);
                }
            }
        }
    }
    seen.then_some((work, pause))
}
