//! A receipt's runtime section, drawn from every session the item was worked in: the Tokens and
//! Time totals, one Sessions row per session with a total row, shared Cursor turns, the handoffs
//! between hosts, a budget's events, and the session data the next redraw reads.

use crate::session_words::{
    decode, duration, extra, fields, host_words, is_count, items_words, ran_on, ran_words, scale,
    session_dim, session_shared, session_total, shift_of, turn_words, turns, BY_FIELD,
};
use crate::shift_records::AgentRole;
use crate::stretch;
use std::fmt::Write as _;

use crate::usage::{add, field};
use crate::usage_turns::{enc, same_turn};

/// What the section needs from outside: local time for an epoch, and a host's overlap sentence.
pub struct Context<'a> {
    pub local_time: &'a dyn Fn(&str) -> Option<String>,
    pub overlap: &'a dyn Fn(&str) -> String,
}

/// Whether a measure was reported by any session, and whether the owner turned it off.
#[derive(Default, Clone, Copy)]
struct Seen {
    have: bool,
    off: bool,
}

#[derive(Default)]
struct Totals {
    tot: [i128; 5],
    have: [bool; 5],
    off: [bool; 5],
    miss: [bool; 5],
    shared: [bool; 5],
}

impl Totals {
    fn cell(&self, j: usize) -> String {
        let sum = session_total(
            self.have[j],
            self.off[j],
            &scale(&self.tot[j].to_string()),
            self.miss[j],
        );
        session_shared(self.shared[j], self.have[j], &sum, self.tot[j])
    }
}

/// The shift of the item's Builder or Reviewer, when one of those worked the item.
fn owner_guess(data: &str) -> (bool, String) {
    let mut out = (false, String::new());
    for line in data.split('\n').filter(|l| !l.is_empty()) {
        let agent = crate::shift_records::agent_name_parts(shift_of(line));
        if let Some((shift, AgentRole::Builder | AgentRole::Review(_), _)) = agent {
            out = (true, shift);
        }
    }
    out
}

fn blank_zero(values: &[&str]) -> bool {
    values
        .iter()
        .all(|v| v.is_empty() || v.starts_with('-') || !is_count(v) || *v == "0")
}

struct Turns {
    own: String,
    shared_union: String,
}

fn read_turns(line: &str, shared_list: &mut Vec<(String, String, String)>) -> Turns {
    let mut t = Turns {
        own: String::new(),
        shared_union: String::new(),
    };
    for turn in turns(line) {
        let parts: Vec<&str> = turn.splitn(3, '/').collect();
        let (key, fields_, items) = if let [k, f, i] = parts[..] {
            (k.to_owned(), f.to_owned(), i.to_owned())
        } else {
            {
                let with = decode(extra(line, "with"));
                let mut items = String::from(";");
                for d in with
                    .replace("; ", "\n")
                    .split('\n')
                    .filter(|d| !d.is_empty())
                {
                    items.push_str(&enc(d));
                    items.push(';');
                }
                items.pop();
                (format!("legacy:{turn}"), turn.to_owned(), items)
            }
        };
        if key.starts_with("legacy:") || format!("{key}:{items}").contains(';') {
            t.shared_union = add(&t.shared_union, &fields_);
            if !shared_list.iter().any(|(k, _, _)| same_turn(k, &key)) {
                shared_list.push((key, fields_, items));
            }
        } else {
            t.own = add(&t.own, &fields_);
        }
    }
    t
}

/// One session line's positional fields.
struct Line<'a> {
    raw: &'a str,
    sid: String,
    start: String,
    end: String,
    work: String,
    ended: String,
    tokens: [String; 5],
}

impl<'a> Line<'a> {
    fn read(raw: &'a str) -> Self {
        let f = fields(raw);
        let pos = |i: usize| f.get(i).copied().unwrap_or("").to_owned();
        let tokens = [
            pos(4),
            pos(5),
            extra(raw, "cw").to_owned(),
            extra(raw, "cr").to_owned(),
            extra(raw, "rea").to_owned(),
        ];
        Self {
            raw,
            sid: pos(0),
            start: pos(1),
            end: pos(2),
            work: pos(3),
            ended: pos(6),
            tokens,
        }
    }
}

/// Everything the section gathers across the sessions before it is drawn.
#[derive(Default)]
struct Gathered {
    totals: Totals,
    n: usize,
    twork: i128,
    tpause: i128,
    twall: i128,
    work: Seen,
    pause: Seen,
    first: Option<i128>,
    last: Option<i128>,
    last_why: String,
    budget: String,
    budget_events: String,
    handoffs: String,
    rows: String,
    rows_plain: String,
    hosts_seen: Vec<String>,
    shared_list: Vec<(String, String, String)>,
    prev_host: String,
    prev_end: String,
    prev_commits: String,
    prev_note: String,
    /// The item the work of a session is counted with.
    counted: Option<String>,
    /// Who worked the item, each with the numbers of their sessions.
    people: Vec<(String, Vec<String>)>,
}

impl Gathered {
    fn budget(&mut self, line: &Line<'_>, lt: &dyn Fn(&str) -> String) {
        let limit = extra(line.raw, "limit");
        if !limit.is_empty() {
            self.budget = decode(limit);
        }
        for kind in ["soft", "hard"] {
            let at = extra(line.raw, kind);
            if at.is_empty() {
                continue;
            }
            put!(self.budget_events, "- {kind} limit reached {}", lt(at));
            if kind == "hard" && line.ended == "stopped" {
                self.budget_events.push_str("; closed as stopped");
            }
            self.budget_events.push('\n');
        }
    }

    /// The token cells of one session, adding its figures to the totals.
    fn tokens(&mut self, tokens: &[String; 5], t: &Turns) -> String {
        let mut cells = String::new();
        for (i, raw) in tokens.iter().enumerate() {
            let dim = session_dim(i);
            let v = with_own_turns(raw, field(&t.own, dim));
            let shared = v != "off" && field(&t.shared_union, dim).is_some_and(|d| !d.is_empty());
            let cell = if shared {
                self.totals.add_shared_cell(i, &v)
            } else {
                self.totals.add_cell(i, &v)
            };
            cells.push_str(" | ");
            cells.push_str(&cell);
        }
        cells
    }

    /// The session at hand was worked by `who`, when its line says so.
    fn person(&mut self, who: &str) {
        if who.is_empty() {
            return;
        }
        let number = self.n.to_string();
        match self.people.iter_mut().find(|(name, _)| name == who) {
            Some((_, sessions)) => sessions.push(number),
            None => self.people.push((who.to_owned(), vec![number])),
        }
    }

    fn working(&mut self, work: &str) -> String {
        match work {
            "off" => {
                self.work.off = true;
                "off".to_owned()
            }
            w if !is_count(w) => "unavailable".to_owned(),
            w => {
                self.twork += number(w);
                self.work.have = true;
                duration(w)
            }
        }
    }

    fn paused(&mut self, paused: &str, why: &str) -> String {
        match paused {
            "off" => {
                self.pause.off = true;
                "off".to_owned()
            }
            "" => "—".to_owned(),
            p if !is_count(p) => "unavailable".to_owned(),
            "0" => {
                self.pause.have = true;
                "—".to_owned()
            }
            p => {
                self.tpause += number(p);
                self.pause.have = true;
                if !why.is_empty() {
                    why.clone_into(&mut self.last_why);
                }
                duration(p)
            }
        }
    }

    fn span(&mut self, start: &str, end: &str) {
        if is_count(start) && self.first.is_none_or(|f| f > number(start)) {
            self.first = Some(number(start));
        }
        if is_count(end) {
            if self.last.is_none_or(|l| l < number(end)) {
                self.last = Some(number(end));
            }
            if is_count(start) {
                self.twall += number(end) - number(start);
            }
        }
    }

    fn handoff(&mut self, line: &Line<'_>, host: &str, lt: &dyn Fn(&str) -> String) {
        if !self.prev_host.is_empty() && !host.is_empty() && self.prev_host != host {
            let commits = if self.prev_commits.is_empty() {
                "none".to_owned()
            } else {
                self.prev_commits.replace(',', ", ")
            };
            put!(
                self.handoffs,
                "- {} · {} → {} · outgoing commits: {commits}",
                lt(&self.prev_end),
                host_words(&self.prev_host),
                host_words(host)
            );
            if !self.prev_note.is_empty() {
                put!(self.handoffs, " · last note: {}", self.prev_note);
            }
            self.handoffs.push('\n');
        }
        if !host.is_empty() {
            host.clone_into(&mut self.prev_host);
        }
        self.prev_end.clone_from(&line.end);
        extra(line.raw, "commits").clone_into(&mut self.prev_commits);
        self.prev_note = decode(extra(line.raw, "note"));
    }

    /// Show the figures nobody measured as such: a nought of a session that measured nothing is a
    /// dash, and one `counted` with another item is empty.
    fn leave_out_unmeasured(line: &mut Line<'_>, owner: &(bool, String), counted: bool) {
        let run = shift_of(line.raw);
        let blank = owner.0 && line.ended == "ticked" && (run.is_empty() || run == owner.1);
        if blank && blank_zero(&line.tokens.iter().map(String::as_str).collect::<Vec<_>>()) {
            for figure in line.tokens.iter_mut().filter(|f| *f == "0") {
                "-".clone_into(figure);
            }
        }
        if counted {
            for figure in line.tokens.iter_mut().filter(|f| *f == "-") {
                figure.clear();
            }
        }
    }

    /// The cell that says what ran the session, whose host is kept among those seen.
    fn ran(&mut self, host: &str, effort: &str) -> String {
        if host.is_empty() {
            return "—".to_owned();
        }
        let pair = format!("{host}\t{effort}");
        let words = ran_words(&format!("{pair}\n"));
        if !self.hosts_seen.contains(&pair) {
            self.hosts_seen.push(pair);
        }
        words
    }

    fn session(&mut self, raw: &str, owner: &(bool, String), lt: &dyn Fn(&str) -> String) {
        let mut line = Line::read(raw);
        self.n += 1;
        self.budget(&line, lt);
        self.person(&decode(extra(raw, BY_FIELD)));
        let turns = read_turns(raw, &mut self.shared_list);
        let counted = stretch::counted_with(raw);
        Self::leave_out_unmeasured(&mut line, owner, counted.is_some());
        let cells = self.tokens(&line.tokens, &turns);
        let working = if counted.is_some() && !is_count(&line.work) {
            "—".to_owned()
        } else {
            self.working(&line.work)
        };
        let pcell = self.paused(extra(raw, "paused"), &decode(extra(raw, "why")));
        self.span(&line.start, &line.end);
        if counted.is_some() {
            self.counted = counted;
        }
        let host = &ran_on(raw);
        let ran = self.ran(host, extra(raw, "effort"));
        let sid: String = if line.sid == "-" {
            "—".to_owned()
        } else {
            line.sid.chars().take(8).collect()
        };
        let lead = format!(
            "| {} | {sid} | {ran} | {} | {} | {working} | {pcell}",
            self.n,
            lt(&line.start),
            lt(&line.end)
        );
        let tail = format!(" | {} |", line.ended.replace('-', " "));
        put!(self.rows, "{lead}{cells}{tail}\n");
        put!(self.rows_plain, "{lead}{tail}\n");
        self.handoff(&line, host, lt);
    }
}

/// A session's figure with its own turns' figure `own` added; `off` stays off.
fn with_own_turns(raw: &str, own: Option<&str>) -> String {
    match own.filter(|d| !d.is_empty()) {
        Some(d) if raw != "off" => {
            if is_count(raw) {
                (number(raw) + number(d)).to_string()
            } else {
                d.to_owned()
            }
        }
        _ => raw.to_owned(),
    }
}

impl Totals {
    /// The cell of dimension `i` when shared turns touch it, adding a count to the totals.
    fn add_shared_cell(&mut self, i: usize, v: &str) -> String {
        self.shared[i] = true;
        if !is_count(v) || v == "0" {
            return "not attributable".to_owned();
        }
        self.tot[i] += number(v);
        self.have[i] = true;
        format!("{} + not attributable", scale(v))
    }

    /// The cell of dimension `i`, adding a count to the totals and noting a missing or turned
    /// off figure.
    fn add_cell(&mut self, i: usize, v: &str) -> String {
        match v {
            "off" => {
                self.off[i] = true;
                "off".to_owned()
            }
            "" => {
                self.miss[i] = true;
                "—".to_owned()
            }
            _ if !is_count(v) => {
                self.miss[i] = true;
                "unavailable".to_owned()
            }
            _ => {
                self.tot[i] += number(v);
                self.have[i] = true;
                scale(v)
            }
        }
    }
}

fn number(v: &str) -> i128 {
    v.parse().unwrap_or(0)
}

/// The section for the session lines in `data`.
#[must_use]
pub fn section(data: &str, ctx: &Context<'_>) -> String {
    let lt = |e: &str| (ctx.local_time)(e).unwrap_or_else(|| "—".to_owned());
    let owner = owner_guess(data);
    let mut g = Gathered::default();
    for raw in data.split('\n').filter(|l| !l.is_empty()) {
        g.session(raw, &owner, &lt);
    }
    let word = if g.n == 1 { "session" } else { "sessions" };
    let (tokens, no_figure) = tokens_block(&g, ctx, word);
    let mut out = format!("<!-- usage -->\n{tokens}\n{}", time_block(&g, ctx));
    out.push_str(&sessions_block(&g, word, no_figure));
    out.push_str(&notes_block(&g));
    put!(out, "\n<!-- session-data\n{data}\n-->\n<!-- /usage -->\n");
    out
}

/// The hosts the item's sessions ran on, in words.
fn hosts_line(g: &Gathered) -> String {
    let hosts = g
        .hosts_seen
        .iter()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| {
            let base = l.split('\t').next().unwrap_or("").replacen('/', " ", 1);
            let base = base.strip_suffix(" -").map_or(base.clone(), str::to_owned);
            (!base.is_empty()).then_some(base)
        })
        .collect::<Vec<_>>()
        .join("; ");
    if hosts.is_empty() {
        "unknown".to_owned()
    } else {
        hosts
    }
}

/// The Tokens part, and whether the item has no figure at all.
fn tokens_block(g: &Gathered, ctx: &Context<'_>, word: &str) -> (String, bool) {
    let t = &g.totals;
    let none = !t.have.iter().any(|h| *h);
    if none && t.off[0] {
        return ("**Tokens:** off\n".to_owned(), false);
    }
    let mut out = String::new();
    if !none {
        out.push_str("| Tokens | Amount |\n| --- | ---: |\n");
    } else if t.shared.iter().any(|s| *s) {
        out.push_str("**Tokens:** not attributable to this item\n");
    } else if let Some(item) = &g.counted {
        put!(out, "**Tokens:** {}\n", stretch::counted_words(item));
    } else {
        out.push_str("**Tokens:** unavailable\n");
    }
    let mut comment: Vec<String> = Vec::new();
    for (dim, j) in [
        ("input", 0),
        ("cache_write", 2),
        ("cache_read", 3),
        ("output", 1),
        ("reasoning", 4),
    ] {
        if !none {
            put!(
                out,
                "| {} | {} |\n",
                crate::session_words::dim_label(dim),
                t.cell(j)
            );
        }
        comment.push(if t.have[j] {
            t.tot[j].to_string()
        } else {
            "-".to_owned()
        });
    }
    put!(out, "\n<!-- tokens {} -->\n", comment.join(" "));
    for (key, fields_, _) in g
        .shared_list
        .iter()
        .filter(|(k, _, _)| !k.is_empty() && !k.starts_with("legacy:"))
    {
        let cells: Vec<&str> = crate::usage::DIMENSIONS
            .iter()
            .map(|dim| field(fields_, dim).filter(|v| !v.is_empty()).unwrap_or("-"))
            .collect();
        put!(out, "<!-- shared {} {} -->\n", enc(key), cells.join(" "));
    }
    let hostline = hosts_line(g);
    let first_host = hostline.split(' ').next().unwrap_or("");
    put!(
        out,
        "{hostline} · {} {word}. {}\n",
        g.n,
        (ctx.overlap)(first_host)
    );
    (out, none)
}

fn time_block(g: &Gathered, ctx: &Context<'_>) -> String {
    if !g.work.have && g.work.off {
        return "**Time:** off\n".to_owned();
    }
    if let Some(item) = g.counted.as_ref().filter(|_| !g.work.have) {
        return format!("**Time:** {}\n", stretch::counted_words(item));
    }
    let mut out = format!(
        "| Time | |\n| --- | --- |\n| working | {} |\n",
        duration(&g.twork.to_string())
    );
    if g.tpause > 0 {
        let d = duration(&g.tpause.to_string());
        if g.last_why.is_empty() {
            put!(out, "| paused | {d} |\n");
        } else {
            put!(out, "| paused | {d} ({}) |\n", g.last_why);
        }
    }
    put!(out, "| wall | {} |\n", duration(&g.twall.to_string()));
    if let (Some(first), Some(last)) = (g.first, g.last) {
        let lt = |e: i128| (ctx.local_time)(&e.to_string()).unwrap_or_default();
        put!(out, "| span | {} → {} |\n", lt(first), lt(last));
    }
    out
}

fn sessions_block(g: &Gathered, word: &str, no_figure: bool) -> String {
    let mut out = String::from("\n**Sessions**\n\n");
    let key = ran_words(&g.hosts_seen.iter().fold(String::new(), |s, l| s + l + "\n"));
    if no_figure {
        out.push_str(
            "| # | Shift | Host · model · effort | Start | End | Working | Paused | Ended |\n",
        );
        out.push_str("| --- | --- | --- | --- | --- | --- | --- | --- |\n");
        out.push_str(&g.rows_plain);
    } else {
        out.push_str("| # | Shift | Host · model · effort | Start | End | Working | Paused | Input | Output | Cache write | Cache read | Reasoning | Ended |\n");
        out.push_str("| --- | --- | --- | --- | --- | --- | --- | ---: | ---: | ---: | ---: | ---: | --- |\n");
        out.push_str(&g.rows);
    }
    let nothing = if g.counted.is_some() {
        "—"
    } else {
        "unavailable"
    };
    let paused = if g.tpause > 0 {
        duration(&g.tpause.to_string())
    } else if g.pause.have {
        "—".to_owned()
    } else if g.pause.off {
        "off".to_owned()
    } else {
        nothing.to_owned()
    };
    let worked = session_total(
        g.work.have,
        g.work.off,
        &duration(&g.twork.to_string()),
        false,
    );
    put!(
        out,
        "| **Total** | {} {word} | {} |  |  | **{}** | **{paused}**",
        g.n,
        if key.is_empty() { "—" } else { &key },
        if g.work.have || g.work.off {
            worked.as_str()
        } else {
            nothing
        }
    );
    if !no_figure {
        for j in 0..5 {
            put!(out, " | **{}**", g.totals.cell(j));
        }
    }
    out.push_str(" |  |\n");
    out
}

/// The line of one turn that covers several items.
fn shared_turn(key: &str, fields_: &str, items: &str) -> String {
    let turn = turn_words(fields_);
    if !key.starts_with("legacy:") {
        let words = items_words(items);
        return format!("- {turn} across items {words}, not split by item.\n");
    }
    let words = items_words(items.strip_prefix(';').unwrap_or(items));
    let with = if words.is_empty() {
        String::new()
    } else {
        format!(" and {words}")
    };
    format!("- {turn} across this item{with}, not split by item.\n")
}

fn notes_block(g: &Gathered) -> String {
    let mut out = String::new();
    if let Some(item) = &g.counted {
        put!(
            out,
            "\nNothing recorded tells its work apart from the item it was done with, so it is {}.\n",
            stretch::counted_words(item)
        );
    }
    if !g.people.is_empty() {
        out.push_str("\n**Worked by**\n\n");
        for (who, sessions) in &g.people {
            let word = if sessions.len() == 1 {
                "session"
            } else {
                "sessions"
            };
            put!(out, "- {who}: {word} {}\n", sessions.join(", "));
        }
    }
    if !g.shared_list.is_empty() {
        out.push_str("\n**Shared turn**\n\nCursor reports usage once per agent turn. A turn that covers several items is one reading: it is shown on each of their receipts, not split between them, and counted once in the receipts index.\n\n");
        for (key, fields_, items) in g.shared_list.iter().filter(|(k, _, _)| !k.is_empty()) {
            out.push_str(&shared_turn(key, fields_, items));
        }
    }
    if !g.handoffs.is_empty() {
        put!(out, "\n**Handoffs**\n\n{}", g.handoffs);
    }
    if !g.budget_events.is_empty() {
        put!(out, "\n**Budget** `{}`\n\n{}", g.budget, g.budget_events);
    }
    out
}
