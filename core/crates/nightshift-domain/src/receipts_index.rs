//! The receipts index: item order, each receipt's navigation line, the rows with their Worker,
//! Usage and Time cells, coordination time, and the totals row.

use std::fmt::Write as _;

use crate::receipt_cells::time_cell;
use crate::session_words::{is_count, scale};

/// The sort key of an item name: numbered items by value, then letter-and-number ids by letters
/// and value, then the rest by name; tab-separated and compared bytewise.
#[must_use]
pub fn order_key(n: &str) -> String {
    let digits = n.bytes().take_while(u8::is_ascii_digit).count();
    let letters = n.bytes().take_while(u8::is_ascii_alphabetic).count();
    let after = n[letters..].bytes().take_while(u8::is_ascii_digit).count();
    let (cls, pre, mut num) = if digits > 0 {
        (0, String::new(), &n[..digits])
    } else if letters > 0 && after > 0 {
        (1, n[..letters].to_lowercase(), &n[letters..letters + after])
    } else {
        (2, String::new(), "")
    };
    num = num.trim_start_matches('0');
    let num = if cls < 2 && num.is_empty() { "0" } else { num };
    format!("{cls}\t{pre}\t{:04}{num}\t{n}", num.len())
}

/// Lines sorted by the order key of what `key_of` picks from each, bytewise.
#[must_use]
pub fn ordered<'a>(lines: &[&'a str], key_of: impl Fn(&str) -> &str) -> Vec<&'a str> {
    let mut keyed: Vec<(String, &str)> = lines
        .iter()
        .map(|l| (format!("{}\t{l}", order_key(key_of(l))), *l))
        .collect();
    keyed.sort();
    keyed.into_iter().map(|(_, l)| l).collect()
}

/// The one navigation line: the index, the previous receipt, the next and the morning page.
#[must_use]
pub fn nav_line(previous: &str, next: &str, morning: &str) -> String {
    let mut line = "[Index](./README.md)".to_owned();
    if !previous.is_empty() {
        put!(line, " · [← previous item](./{previous})");
    }
    if !next.is_empty() {
        put!(line, " · [next item →](./{next})");
    }
    if !morning.is_empty() {
        put!(line, " · [Morning page](./{morning})");
    }
    line
}

fn blank(s: &str) -> bool {
    s.chars().all(char::is_whitespace)
}

/// The receipt with `nav` under its first heading, between the navigation markers. A receipt
/// with no heading is returned unchanged.
#[must_use]
pub fn set_nav(text: &str, nav: &str) -> String {
    let raw: Vec<&str> = text.split_terminator('\n').collect();
    let plain: Vec<&str> = raw
        .iter()
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();
    let (open, close) = ("<!-- nightshift:nav -->", "<!-- /nightshift:nav -->");
    let joined = |lines: &[&str]| lines.iter().fold(String::new(), |out, l| out + l + "\n");
    let Some(h) = plain.iter().position(|l| l.starts_with("# ")) else {
        return joined(&raw);
    };
    let start = plain[h + 1..]
        .iter()
        .position(|l| !blank(l))
        .map(|i| h + 1 + i)
        .filter(|&i| plain[i] == open);
    let end = start.and_then(|s| {
        plain[s + 1..]
            .iter()
            .position(|l| *l == close)
            .map(|i| s + 1 + i)
    });
    if let (Some(s), Some(e)) = (start, end) {
        if e == s + 2 && plain[s + 1] == nav {
            return joined(&raw);
        }
        let mut out: Vec<&str> = raw[..=s].to_vec();
        out.push(nav);
        out.extend(&raw[e..]);
        return joined(&out);
    }
    let mut out: Vec<&str> = raw[..=h].to_vec();
    out.extend(["", open, nav, close, ""]);
    let (mut i, mut skipped) = (h + 1, false);
    while i < raw.len() {
        if plain[i] == open {
            if let Some(c) = plain[i + 1..].iter().position(|l| *l == close) {
                i += c + 2;
                continue;
            }
        }
        if !skipped && blank(plain[i]) {
            skipped = true;
            i += 1;
            continue;
        }
        skipped = true;
        out.push(raw[i]);
        i += 1;
    }
    joined(&out)
}

/// One session interval of an index: its item, span, working seconds and whose run it was, then
/// what the timeline draws: how it ended, its host and its token figures.
#[derive(Debug, Clone, Default)]
pub struct Interval {
    pub label: String,
    pub start: String,
    pub end: String,
    pub work: String,
    pub role: String,
    pub ended: String,
    pub host: String,
    pub input: String,
    pub cache_write: String,
    pub cache_read: String,
    pub output: String,
}

impl Interval {
    /// The interval as the shell writes it, fields joined by the unit separator.
    #[must_use]
    pub fn line(&self) -> String {
        [
            &self.label,
            &self.start,
            &self.end,
            &self.work,
            &self.role,
            &self.ended,
            &self.host,
            &self.input,
            &self.cache_write,
            &self.cache_read,
            &self.output,
        ]
        .iter()
        .map(|s| s.as_str())
        .collect::<Vec<_>>()
        .join("\u{1f}")
    }
}

fn fold_dim(cur: &str, dim: &str, fields: &str) -> String {
    if cur == "off" {
        return cur.to_owned();
    }
    match crate::usage::field(fields, dim).filter(|d| !d.is_empty()) {
        None => cur.to_owned(),
        Some(d) if !is_count(cur) => d.to_owned(),
        Some(d) => (cur.parse::<i128>().unwrap_or(0) + d.parse::<i128>().unwrap_or(0)).to_string(),
    }
}

/// One interval per session of an item, for the coordination total and the timeline. A Cursor
/// turn that covered only this item belongs on its bar.
#[must_use]
pub fn intervals(label: &str, owner: &str, data: &str) -> Vec<Interval> {
    use crate::session_words::{extra, fields, turns};
    data.split('\n')
        .filter(|l| !l.is_empty())
        .filter_map(|line| {
            let f = fields(line);
            let pos = |i: usize| f.get(i).copied().unwrap_or("").to_owned();
            let (start, end) = (pos(1), pos(2));
            if !is_count(&start) || !is_count(&end) {
                return None;
            }
            let work = if is_count(&pos(3)) {
                pos(3)
            } else {
                "0".to_owned()
            };
            let run = extra(line, "run");
            let own = turns(line).into_iter().fold(String::new(), |own, turn| {
                let mut parts = turn.splitn(3, '/');
                match (parts.next(), parts.next(), parts.next()) {
                    (Some(_), Some(fields_), Some(items)) if !items.contains(';') => {
                        crate::usage::add(&own, fields_)
                    }
                    _ => own,
                }
            });
            let (mut input, mut cw, mut cr, mut output) = (
                pos(4),
                extra(line, "cw").to_owned(),
                extra(line, "cr").to_owned(),
                pos(5),
            );
            if !own.is_empty() {
                input = fold_dim(&input, "input", &own);
                cw = fold_dim(&cw, "cache_write", &own);
                cr = fold_dim(&cr, "cache_read", &own);
                output = fold_dim(&output, "output", &own);
            }
            let role = if run.is_empty() || run == owner {
                "owner"
            } else {
                "other"
            };
            Some(Interval {
                label: label.to_owned(),
                start,
                end,
                work,
                role: role.to_owned(),
                ended: pos(6),
                host: extra(line, "host").to_owned(),
                input,
                cache_write: cw,
                cache_read: cr,
                output,
            })
        })
        .collect()
}

/// Time the coordinator spent on each item while a helper or reviewer worked a different one:
/// overlapping helpers count once, never more than the session's own working time.
#[must_use]
pub fn coordination(rows: &[Interval]) -> Vec<(String, i128)> {
    let num = |s: &str| s.parse::<i128>().unwrap_or(0);
    let valid: Vec<&Interval> = rows
        .iter()
        .filter(|r| is_count(&r.start) && is_count(&r.end) && is_count(&r.work))
        .collect();
    let mut out: Vec<(String, i128)> = Vec::new();
    for me in &valid {
        let (s, e, w) = (num(&me.start), num(&me.end), num(&me.work));
        if me.role != "owner" || w <= 0 || e <= s {
            continue;
        }
        let spans: Vec<(i128, i128)> = valid
            .iter()
            .filter(|o| o.role == "other" && o.label != me.label)
            .map(|o| (num(&o.start).max(s), num(&o.end).min(e)))
            .filter(|(a, b)| b > a)
            .collect();
        if spans.is_empty() {
            continue;
        }
        let got = crate::spans::covered(&spans).min(w);
        if got <= 0 {
            continue;
        }
        match out.iter_mut().find(|(l, _)| *l == me.label) {
            Some((_, sum)) => *sum += got,
            None => out.push((me.label.clone(), got)),
        }
    }
    out
}

fn pretty(model: &str) -> String {
    let Some(rest) = model.strip_prefix("claude-") else {
        return model.to_owned();
    };
    let rest = match rest.rsplit_once('-') {
        Some((head, tail)) if tail.len() == 8 && tail.bytes().all(|b| b.is_ascii_digit()) => head,
        _ => rest,
    };
    let parts: Vec<&str> = rest.split('-').collect();
    let mut out = String::new();
    let mut chars = parts[0].chars();
    if let Some(c) = chars.next() {
        out.extend(c.to_uppercase());
        out.push_str(chars.as_str());
    }
    if parts.len() > 1 {
        out.push(' ');
        out.push_str(parts[1]);
        for p in &parts[2..] {
            out.push('.');
            out.push_str(p);
        }
    }
    out
}

/// One session line's facts that name who worked it.
struct Session {
    ended: String,
    host: String,
    run: String,
}

impl Session {
    fn of(f: &[&str]) -> Self {
        let mut one = Self {
            ended: f.get(6).copied().unwrap_or("").to_owned(),
            host: String::new(),
            run: String::new(),
        };
        for x in f.iter().skip(7) {
            if let Some(h) = x.strip_prefix("host=") {
                h.clone_into(&mut one.host);
            } else if let Some(r) = x.strip_prefix("run=") {
                r.clone_into(&mut one.run);
            }
        }
        one
    }
}

/// The earliest start and latest end of the sessions in `data`, as written, and the sessions.
fn spans_of(data: &str) -> (String, String, Vec<Session>) {
    let (mut first, mut last): (Option<i128>, Option<i128>) = (None, None);
    let (mut first_s, mut last_s) = (String::new(), String::new());
    let mut sessions: Vec<Session> = Vec::new();
    for line in data.split('\n') {
        let f: Vec<&str> = line.split_whitespace().collect();
        let (Some(s), Some(e)) = (
            f.get(1).filter(|v| is_count(v)),
            f.get(2).filter(|v| is_count(v)),
        ) else {
            continue;
        };
        let (sv, ev) = (
            s.parse::<i128>().unwrap_or(0),
            e.parse::<i128>().unwrap_or(0),
        );
        if first.is_none_or(|x| sv < x) {
            first = Some(sv);
            (*s).clone_into(&mut first_s);
        }
        if last.is_none_or(|x| ev > x) {
            last = Some(ev);
            (*e).clone_into(&mut last_s);
        }
        sessions.push(Session::of(&f));
    }
    (first_s, last_s, sessions)
}

/// What an item's sessions say about it: first start, last end, the models that did the work and
/// who worked it.
#[must_use]
pub fn span_facts(data: &str, owner: &str) -> [String; 4] {
    let (first_s, last_s, sessions) = spans_of(data);
    let other = sessions
        .iter()
        .any(|one| !one.run.is_empty() && one.run != owner);
    let (mut models, mut workers): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    for s in &sessions {
        let mine = s.run.is_empty() || s.run == owner;
        let booked = other && s.ended == "ticked" && mine;
        if !booked && !s.host.is_empty() {
            add_models(&mut models, &s.host, !mine);
        }
        let w = worker_name(s, mine);
        if !workers.contains(&w) {
            workers.push(w);
        }
    }
    [first_s, last_s, models.join(" + "), workers.join(", ")]
}

/// Adds the models a session's hosts name to `models`, once each; a helper's host stands in for
/// a model it did not record.
fn add_models(models: &mut Vec<String>, host: &str, helper: bool) {
    for part in host.split('+') {
        // The host, then the model: the segment after the first slash, up to the next.
        let mut seg = part.split('/');
        let (h, m) = (seg.next().unwrap_or(""), seg.next().unwrap_or(""));
        let h = known(h);
        if !known(m).is_empty() {
            let m = pretty(m);
            if !models.contains(&m) {
                models.push(m);
            }
        } else if helper && !h.is_empty() && !models.iter().any(|x| x == h) {
            models.push(h.to_owned());
        }
    }
}

/// `v`, or empty when it is `-` or `unknown`.
fn known(v: &str) -> &str {
    if v == "-" || v == "unknown" {
        ""
    } else {
        v
    }
}

/// Who worked a session: the main worker, or a reviewer or helper with its first host.
fn worker_name(s: &Session, mine: bool) -> String {
    if mine {
        return "main worker".to_owned();
    }
    let first_host = s
        .host
        .split('+')
        .next()
        .unwrap_or("")
        .split('/')
        .next()
        .unwrap_or("");
    let h = known(first_host);
    let role = if s.run.contains("-review-") {
        "reviewer"
    } else {
        "helper"
    };
    if h.is_empty() {
        role.to_owned()
    } else {
        format!("{role} · {h}")
    }
}

/// An index row's Worker cell.
#[must_use]
pub fn workers_cell(facts: &[String; 4]) -> String {
    let (models, workers) = (&facts[2], &facts[3]);
    if workers.is_empty() {
        return "—".to_owned();
    }
    if !models.is_empty() && !workers.contains(models.as_str()) {
        format!("{workers} · {models}")
    } else {
        workers.clone()
    }
}

/// One index row's facts before coordination time is taken out.
#[derive(Debug, Clone, Default)]
pub struct Row {
    pub label: String,
    pub state: String,
    pub worker: String,
    pub usage: String,
    pub work: String,
    pub pause: String,
    pub link: String,
    pub time: String,
}

/// The table rows, with a Coordination row for time the coordinator spent while helpers worked.
#[must_use]
pub fn rows(rows: &[Row], coord: &[(String, i128)]) -> String {
    let mut out = String::new();
    let mut total = 0;
    for r in rows.iter().filter(|r| !r.label.is_empty()) {
        let mut time = r.time.clone();
        if time != "off" {
            let work = if is_count(&r.work) {
                r.work.parse::<i128>().unwrap_or(0)
            } else {
                0
            };
            let pause = if is_count(&r.pause) {
                r.pause.parse::<i128>().unwrap_or(0)
            } else {
                0
            };
            let c = coord
                .iter()
                .find(|(l, _)| *l == r.label)
                .map_or(0, |(_, c)| *c)
                .min(work);
            total += c;
            time = time_cell(work - c, pause);
        }
        put!(
            out,
            "| {} | {} | {} | **{}** | **{time}** | {} |\n",
            r.label,
            r.state,
            r.worker,
            r.usage,
            r.link
        );
    }
    if total > 0 {
        put!(
            out,
            "| Coordination |  |  | **—** | **{}** |  |\n",
            time_cell(total, 0)
        );
    }
    out
}

/// `1` wherever either measured-dimension string has one.
#[must_use]
pub fn flags_or(a: &str, b: &str) -> String {
    (0..5)
        .map(|j| {
            if a.as_bytes().get(j) == Some(&b'1') || b.as_bytes().get(j) == Some(&b'1') {
                '1'
            } else {
                '0'
            }
        })
        .collect()
}

/// The totals Usage cell: every item's own reading, and each shared Cursor turn once.
#[must_use]
pub fn usage_total(tokens: [i128; 5], measured: &str, any_usage: bool, turns: &str) -> String {
    let mut tot = tokens;
    let mut measured: Vec<u8> = measured.bytes().collect();
    measured.resize(5, b'0');
    let mut seen: Vec<&str> = Vec::new();
    for line in turns.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let Some(key) = words.first() else { continue };
        if seen.contains(key) {
            continue;
        }
        seen.push(key);
        for (j, v) in words.iter().skip(1).enumerate().take(5) {
            if is_count(v) {
                tot[j] += v.parse::<i128>().unwrap_or(0);
                measured[j] = b'1';
            }
        }
    }
    let none = measured.iter().all(|b| *b == b'0');
    if !any_usage && none {
        return "—".to_owned();
    }
    if none {
        return "unavailable".to_owned();
    }
    ["input", "cache_write", "cache_read", "output", "reasoning"]
        .iter()
        .enumerate()
        .map(|(j, k)| {
            format!(
                "{k} {}",
                if measured[j] == b'1' {
                    scale(&tot[j].to_string())
                } else {
                    "unavailable".to_owned()
                }
            )
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

/// A totals cell: off when nothing was measured because a row's measurement was turned off.
#[must_use]
pub fn total_cell(cell: &str, any_off: bool) -> String {
    if cell == "—" && any_off {
        "off".to_owned()
    } else {
        cell.to_owned()
    }
}

/// The page's head: the title, and a link to each shift summary and the shift's file map.
#[must_use]
pub fn head(date: &str, mornings: &[String], shift_map: bool) -> String {
    let mut out = format!("# Receipts — {date}\n\n");
    for name in mornings.iter().filter(|n| !n.is_empty()) {
        put!(out, "Shift summary: [{name}](./{name})\n\n");
    }
    if shift_map {
        out.push_str("Shift file map: [shift-map.md](./shift-map.md)\n\n");
    }
    out
}

/// The closing totals row.
#[must_use]
pub fn totals_row(usage: &str, time: &str) -> String {
    let or_dash = |s: &str| {
        if s.is_empty() {
            "—".to_owned()
        } else {
            s.to_owned()
        }
    };
    format!(
        "| **Totals** |  |  | **{}** | **{}** |  |\n",
        or_dash(usage),
        or_dash(time)
    )
}

#[cfg(test)]
mod tests {
    use super::span_facts;

    #[test]
    fn a_model_is_the_segment_after_the_first_slash() {
        let row = "s 10 20 10 0 0 ticked host=claude/claude-opus-5-5;cursor/grok-4.7\n";
        assert_eq!(span_facts(row, "night")[2], "Opus 5.5;cursor");
    }
}
