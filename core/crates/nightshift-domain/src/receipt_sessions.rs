//! A receipt's runtime section in its text: the session data it carries, where the section is
//! drawn, the lines the model wrote around it, and the stacked usage blocks older receipts carried
//! before there was one section.

use std::sync::LazyLock;

use regex::Regex;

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

/// The session lines a receipt's first runtime section carries.
#[must_use]
pub fn session_data(text: &str) -> String {
    let (mut seen, mut usage, mut on) = (false, false, false);
    let mut out = String::new();
    for line in lines(text) {
        if line == "<!-- usage -->" {
            if seen {
                break;
            }
            seen = true;
            usage = true;
            continue;
        }
        if line == "<!-- /usage -->" && usage {
            break;
        }
        if usage && line == "<!-- session-data" {
            on = true;
            continue;
        }
        if on && line == "-->" {
            break;
        }
        if on && !blank(line) {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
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
    let mut out: Vec<&'a str> = Vec::new();
    let (mut skip, mut nav, mut headed, mut top, mut done) = (false, false, false, false, false);
    let mut pend = 0;
    let section: Vec<&str> = lines(block).collect();
    let emit = |out: &mut Vec<&'a str>, done: &mut bool| {
        out.extend(&section);
        *done = true;
    };
    for raw in lines(text) {
        let line = bare(raw);
        if raw.starts_with("<!-- usage -->") || raw.starts_with("<!-- sessions -->") {
            skip = true;
            continue;
        }
        if skip && (raw.starts_with("<!-- /usage -->") || raw.starts_with("<!-- /sessions -->")) {
            skip = false;
            continue;
        }
        if skip {
            continue;
        }
        if nav && line == "<!-- /nightshift:nav -->" {
            out.extend([raw, ""]);
            if !done {
                emit(&mut out, &mut done);
            }
            nav = false;
            continue;
        }
        if nav {
            out.push(raw);
            continue;
        }
        if !headed && line.starts_with("# ") {
            headed = true;
            top = true;
            out.push(raw);
            continue;
        }
        if top && line == "<!-- nightshift:nav -->" {
            out.extend(["", raw]);
            nav = true;
            continue;
        }
        if top && (blank(line) || runtime(line)) {
            continue;
        }
        if top && RENAMED.is_match(line) {
            if !done {
                out.push("");
                emit(&mut out, &mut done);
            }
            out.extend(["", raw]);
            continue;
        }
        if top {
            top = false;
            if !done {
                out.push("");
                emit(&mut out, &mut done);
            }
            pend = 1;
        }
        if blank(raw) {
            pend += 1;
            continue;
        }
        out.extend(std::iter::repeat_n("", pend));
        pend = 0;
        out.push(raw);
    }
    if !done {
        out.push("");
        emit(&mut out, &mut done);
    }
    out.iter()
        .fold(String::new(), |text, line| text + line + "\n")
}

/// The lines the model wrote: everything outside the runtime section, the generated blocks, the
/// stacked usage blocks of older receipts and the gate-written heading.
#[must_use]
pub fn model_lines(text: &str) -> String {
    let (mut usage, mut generated, mut sessions) = (false, false, false);
    let mut out = String::new();
    for line in lines(text) {
        let skip = if line.starts_with("<!-- usage -->") {
            usage = true;
            true
        } else if line.starts_with("<!-- /usage -->") {
            usage = false;
            true
        } else if usage {
            true
        } else if NIGHTSHIFT_OPEN.is_match(line) {
            generated = true;
            true
        } else if NIGHTSHIFT_CLOSE.is_match(line) {
            generated = false;
            true
        } else if generated {
            true
        } else if line.starts_with("<!-- sessions -->") {
            sessions = true;
            true
        } else if line.starts_with("<!-- /sessions -->") {
            sessions = false;
            true
        } else {
            sessions
                || blank(line)
                || line.starts_with("# ")
                || runtime(line)
                || line.starts_with("| cache ")
                || line.starts_with("<!-- item: ")
                || RENAMED.is_match(line)
        };
        if !skip {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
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
        .map(|line| {
            let f = fields(line);
            if !f.iter().skip(7).any(|x| *x == cp) {
                return line.to_owned();
            }
            let mut out = f.first().copied().unwrap_or("").to_owned();
            let mut stamped = false;
            for (i, piece) in f.iter().enumerate().skip(1) {
                if i >= 7 && (piece.starts_with("turn=") || piece.starts_with("with=")) {
                    continue;
                }
                let mut piece = (*piece).to_owned();
                if !model.is_empty() && i >= 7 && piece.starts_with("host=") {
                    piece = stamp_host(&piece, model);
                    stamped = true;
                }
                out.push(' ');
                out.push_str(&piece);
            }
            if !model.is_empty() && !stamped {
                out.push_str(" host=cursor/");
                out.push_str(model);
            }
            for t in &turns {
                out.push_str(" turn=");
                out.push_str(t);
            }
            out
        })
        .collect::<Vec<_>>()
        .join("\n")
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
    let mut blocks: Vec<Block> = Vec::new();
    let mut inside = false;
    for raw in lines(text) {
        if raw.starts_with("<!-- usage -->") || raw.starts_with("<!-- sessions -->") {
            inside = true;
            continue;
        }
        if raw.starts_with("<!-- /usage -->") || raw.starts_with("<!-- /sessions -->") {
            inside = false;
            continue;
        }
        if inside {
            continue;
        }
        let line = bare(raw);
        if line == "| Tokens | Amount |" || line == "**Tokens:** off" {
            blocks.push(Block {
                tok: Some(if line == "**Tokens:** off" {
                    "off".into()
                } else {
                    String::new()
                }),
                ..Block::default()
            });
            continue;
        }
        let Some(b) = blocks.last_mut() else { continue };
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
        } else if let Some(rest) = line.strip_prefix("| working | ") {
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
    let dash = |v: &str| {
        if v.is_empty() {
            "-".to_owned()
        } else {
            v.to_owned()
        }
    };
    let mut out = Vec::new();
    for i in (0..blocks.len()).rev() {
        let b = &blocks[i];
        if b.tok.as_deref().unwrap_or("").is_empty() && !b.timeoff && b.work.is_empty() {
            continue;
        }
        let counted = if b.from.is_empty() {
            i == 0
        } else {
            !blocks[..i]
                .iter()
                .any(|o| !o.from.is_empty() && o.from <= b.from && o.to >= b.to)
        };
        if counted {
            out.push([
                dash(&b.from),
                dash(&b.to),
                dash(&b.work),
                dash(&b.pause),
                dash(b.tok.as_deref().unwrap_or("")),
                if b.timeoff { "1" } else { "0" }.to_owned(),
                dash(&b.host),
            ]);
        }
    }
    out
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
        .map(|[s, e, w, p, tok, off, hosts]| {
            let start = iso_epoch(s).map_or_else(|| "-".to_owned(), |v| v.to_string());
            let end = iso_epoch(e).map_or_else(|| "-".to_owned(), |v| v.to_string());
            let (work, paused) = if off == "1" {
                ("off".to_owned(), "off".to_owned())
            } else {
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
            };
            let figures: Vec<String> = match tok.as_str() {
                "off" => vec!["off".into(); 5],
                "-" => vec!["-".into(); 5],
                t => {
                    let mut v: Vec<String> = t.split_whitespace().map(str::to_owned).collect();
                    v.resize(5, String::new());
                    v
                }
            };
            let or_dash = |v: &str| {
                if v.is_empty() {
                    "-".to_owned()
                } else {
                    v.to_owned()
                }
            };
            let mut extras = format!(
                "cw={} cr={} rea={} paused={paused}",
                or_dash(&figures[1]),
                or_dash(&figures[2]),
                or_dash(&figures[4])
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
                or_dash(&figures[0]),
                or_dash(&figures[3]),
                "ticked".to_owned(),
                extras,
            ];
            parts.join(" ")
        })
        .fold(String::new(), |out, line| out + &line + "\n")
}
