//! A receipt's runtime section in its text: the session data it carries, where the section is
//! drawn, the lines the model wrote around it, and the stacked usage blocks older receipts carried
//! before there was one section.

use std::sync::LazyLock;

use regex::Regex;

use crate::observed;
use crate::session_words::{fields, parse_seconds};
use crate::usage_scan::epoch_of;

static RENAMED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^Renamed from .* on [0-9]{4}-[0-9]{2}-[0-9]{2}\.$").expect("compiles")
});
static SEGMENTS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r" · [0-9]+ segments?\.").expect("compiles"));
static SEGMENTS_TAIL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r" · [0-9]+ segments?\..*$").expect("compiles"));
static RUNTIME_ROW: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\| (input|cache [a-z]+|output|reasoning|working|paused|wall|span) \|")
        .expect("compiles")
});
static TOKENS_NOTE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^<!-- tokens [0-9 ]+-->$").expect("compiles"));
static NIGHTSHIFT_OPEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^<!-- nightshift:[a-z-]+ -->").expect("compiles"));
static NIGHTSHIFT_CLOSE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^<!-- /nightshift:[a-z-]+ -->").expect("compiles"));

fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.split_terminator('\n')
}

fn bare(line: &str) -> &str {
    line.strip_suffix('\r').unwrap_or(line)
}

fn blank(line: &str) -> bool {
    line.chars().all(char::is_whitespace)
}

/// The session lines a receipt's first runtime section carries. An earlier version's receipt has no
/// mark where the section begins.
#[must_use]
pub fn session_data(text: &str) -> String {
    const SECTION: &str = "<!-- usage -->";
    let marked = lines(text).any(|l| l == SECTION);
    lines(text)
        .skip_while(|l| marked && *l != SECTION)
        .skip(usize::from(marked))
        .take_while(|l| *l != "<!-- usage -->" && *l != "<!-- /usage -->")
        .skip_while(|l| *l != "<!-- session-data")
        .skip(1)
        .take_while(|l| *l != "-->")
        .filter(|l| *l != "<!-- session-data" && !blank(l))
        .fold(String::new(), |out, line| out + line + "\n")
}

fn runtime(line: &str) -> bool {
    line.starts_with("**Usage:**")
        || line.starts_with("**Duration:**")
        || line == "**Tokens:** off"
        || line == "**Time:** off"
        || [
            "  Source:",
            "  Cache reads",
            "  The input figure",
            "  Cached input",
            "  Overlap between",
        ]
        .iter()
        .any(|p| line.starts_with(p))
        || line.starts_with("| Tokens |")
        || line.starts_with("| Time |")
        || line.starts_with("| ---")
        || RUNTIME_ROW.is_match(line)
        || line.starts_with("<!-- tokens ")
        || SEGMENTS.is_match(line)
}

/// The receipt with its runtime section replaced by `block`: under the heading, after the
/// navigation block when it has one, never stacked.
#[must_use]
pub fn redraw<'a>(text: &'a str, block: &'a str) -> String {
    let mut draw = Redraw {
        out: Vec::new(),
        section: lines(block).collect(),
        skip: false,
        stage: Stage::Before,
        done: false,
        pend: 0,
    };
    for raw in lines(text) {
        draw.line(raw);
    }
    draw.emit(true);
    draw.out
        .iter()
        .fold(String::new(), |text, line| text + line + "\n")
}

/// Where a redraw stands against the receipt's heading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// Before the heading.
    Before,
    /// Between the heading and the first line the model wrote.
    Top,
    /// Inside the navigation block, in the top.
    Nav,
    /// From the first line the model wrote.
    Body,
}

/// A receipt being redrawn line by line, and where the redraw stands.
struct Redraw<'a> {
    out: Vec<&'a str>,
    section: Vec<&'a str>,
    /// Inside an old runtime section, which is dropped.
    skip: bool,
    stage: Stage,
    /// The section was drawn.
    done: bool,
    /// Blank lines held back until the next written line.
    pend: usize,
}

impl<'a> Redraw<'a> {
    /// Draws the section unless it was drawn already, after a blank line when `gap`.
    fn emit(&mut self, gap: bool) {
        if self.done {
            return;
        }
        if gap {
            self.out.push("");
        }
        self.out.extend(&self.section);
        self.done = true;
    }

    fn line(&mut self, raw: &'a str) {
        let line = bare(raw);
        if self.old_section(raw) || self.nav_line(raw, line) || self.top_line(raw, line) {
            return;
        }
        if blank(raw) {
            self.pend += 1;
            return;
        }
        self.out.extend(std::iter::repeat_n("", self.pend));
        self.pend = 0;
        self.out.push(raw);
    }

    /// Whether `raw` belongs to an old runtime section.
    fn old_section(&mut self, raw: &str) -> bool {
        if raw.starts_with("<!-- usage -->") || raw.starts_with("<!-- sessions -->") {
            self.skip = true;
            return true;
        }
        if self.skip
            && (raw.starts_with("<!-- /usage -->") || raw.starts_with("<!-- /sessions -->"))
        {
            self.skip = false;
            return true;
        }
        self.skip
    }

    /// Whether the line belongs to the navigation block; the section follows its close.
    fn nav_line(&mut self, raw: &'a str, line: &str) -> bool {
        if self.stage != Stage::Nav {
            return false;
        }
        if line == crate::nav::CLOSE {
            self.out.extend([raw, ""]);
            self.emit(false);
            self.stage = Stage::Top;
        } else {
            self.out.push(raw);
        }
        true
    }

    /// Whether the line is the heading or belongs to the top of the receipt, where the runtime
    /// lines are dropped and the section is drawn before the first line the model wrote.
    fn top_line(&mut self, raw: &'a str, line: &str) -> bool {
        if self.stage == Stage::Before && line.starts_with("# ") {
            self.stage = Stage::Top;
            self.out.push(raw);
            return true;
        }
        if self.stage != Stage::Top {
            return false;
        }
        if line == crate::nav::OPEN {
            self.out.extend(["", raw]);
            self.stage = Stage::Nav;
            return true;
        }
        if blank(line) || runtime(line) {
            return true;
        }
        if RENAMED.is_match(line) {
            self.emit(true);
            self.out.extend(["", raw]);
            return true;
        }
        self.stage = Stage::Body;
        self.emit(true);
        self.pend = 1;
        false
    }
}

/// The lines the model wrote: everything outside the runtime section, the commands section, the
/// generated blocks, the stacked usage blocks of older receipts and the gate-written heading.
#[must_use]
pub fn model_lines(text: &str) -> String {
    let mut scan = ModelScan::default();
    lines(text)
        .filter(|line| !scan.skips(line))
        .fold(String::new(), |out, line| out + line + "\n")
}

/// Whether somebody wrote in the receipt: it holds more than what the runtime writes into it.
#[must_use]
pub fn is_written(text: &str) -> bool {
    let mut scan = ModelScan::default();
    lines(text).any(|line| !scan.skips(line))
}

/// The text without the blocks the runtime writes into it and its line that names the item, and
/// with each run of blank lines as one: what a person or an agent wrote. A block that never closes
/// is text like any other.
#[must_use]
pub fn authored(text: &str) -> String {
    let all: Vec<&str> = lines(text).map(bare).collect();
    let mut out: Vec<&str> = Vec::new();
    let mut at = 0;
    while at < all.len() {
        let line = all[at];
        let end = Written::ALL
            .into_iter()
            .find(|b| b.opens(line))
            .and_then(|b| (at + 1..all.len()).find(|&end| b.closes(all[end])));
        if let Some(end) = end {
            at = end + 1;
            continue;
        }
        at += 1;
        let named = line.starts_with("<!-- item: ") && line.ends_with("-->");
        let extra = blank(line) && out.last().is_none_or(|l| blank(l));
        if !named && !extra {
            out.push(line);
        }
    }
    while out.last().is_some_and(|l| blank(l)) {
        out.pop();
    }
    out.join("\n")
}

/// Whether the text holds what the runtime measured: a usage or a commands block.
#[must_use]
pub fn is_measured(text: &str) -> bool {
    lines(text).any(|l| Written::Usage.opens(l) || Written::Commands.opens(l))
}

/// A block the runtime writes into a receipt.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Written {
    Usage,
    Commands,
    Generated,
    Sessions,
}

impl Written {
    const ALL: [Self; 4] = [Self::Usage, Self::Commands, Self::Generated, Self::Sessions];

    fn opens(self, line: &str) -> bool {
        match self {
            Self::Usage => line.starts_with("<!-- usage -->"),
            Self::Commands => line.starts_with(observed::OPEN),
            Self::Generated => NIGHTSHIFT_OPEN.is_match(line),
            Self::Sessions => line.starts_with("<!-- sessions -->"),
        }
    }

    fn closes(self, line: &str) -> bool {
        match self {
            Self::Usage => line.starts_with("<!-- /usage -->"),
            Self::Commands => line.starts_with(observed::CLOSE),
            Self::Generated => NIGHTSHIFT_CLOSE.is_match(line),
            Self::Sessions => line.starts_with("<!-- /sessions -->"),
        }
    }
}

/// Which written block a scan for the model's lines is inside.
#[derive(Default)]
struct ModelScan {
    inside: Option<Written>,
}

impl ModelScan {
    /// Whether `line` is not the model's, updating which block the scan is inside.
    fn skips(&mut self, line: &str) -> bool {
        if let Some(block) = self.inside {
            if block.closes(line) {
                self.inside = None;
            }
            return true;
        }
        self.inside = Written::ALL.into_iter().find(|b| b.opens(line));
        self.inside.is_some()
            || Written::ALL.into_iter().any(|b| b.closes(line))
            || written_by_runtime(line)
    }
}

/// Whether a line outside every block is the runtime's or the gate's, not the model's.
fn written_by_runtime(line: &str) -> bool {
    blank(line)
        || line.starts_with("# ")
        || runtime(line)
        || line.starts_with("| cache ")
        || line.starts_with("<!-- item: ")
        || RENAMED.is_match(line)
}

fn stamp_host(field: &str, model: &str) -> String {
    let parts: Vec<String> = field[5..]
        .split('+')
        .map(|one| {
            if matches!(one, "cursor" | "cursor/-" | "cursor/unknown" | "cursor/") {
                format!("cursor/{model}")
            } else {
                one.to_owned()
            }
        })
        .collect();
    format!("host={}", parts.join("+"))
}

/// The session data once the session that closed at `checkpoint` carries `turns`; `model`, when
/// set, fills a Cursor host recorded before the worker's model was known.
#[must_use]
pub fn set_turns(data: &str, checkpoint: &str, turns: &str, model: &str) -> String {
    let cp = format!("checkpoint={checkpoint}");
    let turns: Vec<&str> = turns.split_whitespace().collect();
    lines(data)
        .map(|line| with_turns(line, &cp, &turns, model))
        .collect::<Vec<_>>()
        .join("\n")
}

/// One session line, carrying `turns` when it is the session that closed at `cp`.
fn with_turns(line: &str, cp: &str, turns: &[&str], model: &str) -> String {
    let f = fields(line);
    if !f.iter().skip(7).any(|x| *x == cp) {
        return line.to_owned();
    }
    let mut out = f.first().copied().unwrap_or("").to_owned();
    let mut stamped = false;
    for (i, piece) in f.iter().enumerate().skip(1) {
        let extra = i >= 7;
        if extra && (piece.starts_with("turn=") || piece.starts_with("with=")) {
            continue;
        }
        out.push(' ');
        if extra && !model.is_empty() && piece.starts_with("host=") {
            out.push_str(&stamp_host(piece, model));
            stamped = true;
        } else {
            out.push_str(piece);
        }
    }
    if !model.is_empty() && !stamped {
        out.push_str(" host=cursor/");
        out.push_str(model);
    }
    for t in turns {
        out.push_str(" turn=");
        out.push_str(t);
    }
    out
}

#[derive(Default, Clone)]
struct Block {
    tok: Option<String>,
    timeoff: bool,
    work: String,
    pause: String,
    from: String,
    to: String,
    host: String,
}

/// The stacked usage blocks an older receipt carries, the ones that count, oldest first:
/// `start\tend\tworking\tpaused\ttokens\ttime-off\thosts`, `-` for an empty field.
#[must_use]
pub fn legacy_blocks(text: &str) -> Vec<[String; 7]> {
    let blocks = stacked_blocks(text);
    (0..blocks.len())
        .rev()
        .filter(|&i| counts(&blocks, i))
        .map(|i| block_row(&blocks[i]))
        .collect()
}

/// Every stacked usage block outside the runtime section, in the order the receipt holds them.
fn stacked_blocks(text: &str) -> Vec<Block> {
    let mut blocks: Vec<Block> = Vec::new();
    let mut inside = false;
    for raw in lines(text) {
        if raw.starts_with("<!-- usage -->") || raw.starts_with("<!-- sessions -->") {
            inside = true;
        } else if raw.starts_with("<!-- /usage -->") || raw.starts_with("<!-- /sessions -->") {
            inside = false;
        } else if !inside {
            read_block_line(&mut blocks, bare(raw));
        }
    }
    blocks
}

/// One line of a stacked block: a table head or `**Tokens:** off` starts a block, the rest fill
/// the latest one.
fn read_block_line(blocks: &mut Vec<Block>, line: &str) {
    if line == "| Tokens | Amount |" || line == "**Tokens:** off" {
        let tok = if line == "**Tokens:** off" {
            "off".into()
        } else {
            String::new()
        };
        blocks.push(Block {
            tok: Some(tok),
            ..Block::default()
        });
        return;
    }
    let Some(b) = blocks.last_mut() else { return };
    if TOKENS_NOTE.is_match(line) {
        b.tok = Some(
            line["<!-- tokens ".len()..]
                .trim_end_matches("-->")
                .trim_end_matches(' ')
                .to_owned(),
        );
    } else if SEGMENTS.is_match(line) {
        b.host = SEGMENTS_TAIL.replace(line, "").into_owned();
    } else if line == "**Time:** off" {
        b.timeoff = true;
    } else {
        read_time_row(b, line);
    }
}

/// A block's working, paused or span row.
fn read_time_row(b: &mut Block, line: &str) {
    if let Some(rest) = line.strip_prefix("| working | ") {
        cell_end(rest.trim_start_matches(' ')).clone_into(&mut b.work);
    } else if let Some(rest) = line.strip_prefix("| paused | ") {
        let rest = rest.trim_start_matches(' ');
        let rest = rest
            .find('(')
            .map_or(rest, |at| rest[..at].trim_end_matches(' '));
        cell_end(rest).clone_into(&mut b.pause);
    } else if line.starts_with("| span | ") && line.contains(" → ") && line.ends_with(" |") {
        let s = cell_end(line["| span | ".len()..].trim_start_matches(' '));
        let mut ends = s.split(" → ");
        ends.next().unwrap_or("").clone_into(&mut b.from);
        ends.next().unwrap_or("").clone_into(&mut b.to);
    }
}

/// Whether block `i` counts: it holds a reading, and no earlier block covers its span (a block
/// without a span counts only when it is the first).
fn counts(blocks: &[Block], i: usize) -> bool {
    let b = &blocks[i];
    if b.tok.as_deref().unwrap_or("").is_empty() && !b.timeoff && b.work.is_empty() {
        return false;
    }
    if b.from.is_empty() {
        return i == 0;
    }
    !blocks[..i]
        .iter()
        .any(|o| !o.from.is_empty() && o.from <= b.from && o.to >= b.to)
}

fn block_row(b: &Block) -> [String; 7] {
    [
        dash(&b.from),
        dash(&b.to),
        dash(&b.work),
        dash(&b.pause),
        dash(b.tok.as_deref().unwrap_or("")),
        if b.timeoff { "1" } else { "0" }.to_owned(),
        dash(&b.host),
    ]
}

/// `v`, or `-` when it is empty.
fn dash(v: &str) -> String {
    if v.is_empty() {
        "-".to_owned()
    } else {
        v.to_owned()
    }
}

/// A table cell's text without its closing ` |`.
fn cell_end(s: &str) -> &str {
    s.strip_suffix('|').map_or(s, |x| x.trim_end_matches(' '))
}

fn iso_epoch(iso: &str) -> Option<i64> {
    let shaped = iso.len() == 17 && iso.ends_with('Z') && iso.as_bytes()[10] == b'T';
    shaped
        .then(|| epoch_of(&format!("{}:00", &iso[..16])))
        .flatten()
}

/// An older receipt's counted blocks as session lines, so its readings survive its first redraw.
#[must_use]
pub fn legacy_sessions(text: &str) -> String {
    legacy_blocks(text)
        .iter()
        .map(legacy_session)
        .fold(String::new(), |out, line| out + &line + "\n")
}

/// One counted block as a session line.
fn legacy_session([s, e, w, p, tok, off, hosts]: &[String; 7]) -> String {
    let start = iso_epoch(s).map_or_else(|| "-".to_owned(), |v| v.to_string());
    let end = iso_epoch(e).map_or_else(|| "-".to_owned(), |v| v.to_string());
    let (work, paused) = legacy_times(off, w, p);
    let figures = token_figures(tok);
    let mut extras = format!(
        "cw={} cr={} rea={} paused={paused}",
        dash(&figures[1]),
        dash(&figures[2]),
        dash(&figures[4])
    );
    if !hosts.is_empty() && hosts != "-" {
        extras.push_str(" host=");
        extras.push_str(&hosts.replace("; ", "+").replace(' ', "/"));
    }
    let parts = [
        "-".to_owned(),
        start,
        end,
        work,
        dash(&figures[0]),
        dash(&figures[3]),
        "ticked".to_owned(),
        extras,
    ];
    parts.join(" ")
}

/// A block's working and paused seconds, `off` for both when its time was off.
fn legacy_times(off: &str, w: &str, p: &str) -> (String, String) {
    if off == "1" {
        return ("off".to_owned(), "off".to_owned());
    }
    let work = if w == "-" {
        "-".to_owned()
    } else {
        parse_seconds(w).to_string()
    };
    let paused = if p == "-" {
        "0".to_owned()
    } else {
        parse_seconds(p).to_string()
    };
    (work, paused)
}

/// A block's five token figures, `off` or `-` for each when the block has none.
fn token_figures(tok: &str) -> Vec<String> {
    match tok {
        "off" => vec!["off".into(); 5],
        "-" => vec!["-".into(); 5],
        t => {
            let mut v: Vec<String> = t.split_whitespace().map(str::to_owned).collect();
            v.resize(5, String::new());
            v
        }
    }
}

#[cfg(test)]
mod tests {
    use super::session_data;

    #[test]
    fn the_sessions_of_a_receipt_older_than_its_marks_are_read() {
        let old = "# One\n\n**Usage:** input 5\n\n<!-- session-data\na 1 2 1 5 6 ticked\n-->\n";
        assert_eq!(session_data(old), "a 1 2 1 5 6 ticked\n");
        let marked = format!(
            "<!-- usage -->\n<!-- session-data\nb 1 2 1 5 6 ticked\n-->\n<!-- /usage -->\n{old}"
        );
        assert_eq!(session_data(&marked), "b 1 2 1 5 6 ticked\n");
    }
}
