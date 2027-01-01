//! The session row a closed span becomes in the item's receipt, and the span still running.

use crate::system::fs;
use std::fmt::Write as _;
use std::path::Path;

use nightshift_domain::session_words::{
    decode, encode, extra, host_words, ran_on, BY_FIELD, CONNECTION_FIELD, SESSION_FIELD,
    SHIFT_FIELD,
};
use nightshift_domain::usage::{field, span_hosts};
use nightshift_domain::usage_turns::span_fields;

use super::{accounting, marks_text};
use crate::host::accounts;
use crate::host::usage;
use crate::project::site::Site;
use crate::receipt::receipt_ledger;
use crate::record::shared_text::Shared;
use crate::shift::shift_log;
use crate::shift::shift_records as records;

/// How a session that is not a tick ended: blocked when a parked decision records the item as
/// stalled, switched away otherwise.
#[must_use]
pub fn session_end(site: &Site, label: &str) -> &'static str {
    let lot = crate::shift::shift_page::parking_entries(site)
        .and_then(|l| fs::read_to_string(l).ok())
        .unwrap_or_default();
    let stalled = lot
        .lines()
        .any(|l| l.contains(label) && l.to_lowercase().contains("stalled"));
    if stalled {
        "blocked"
    } else {
        "switched-away"
    }
}

/// The commits made between `start` and `end` where the shift works, joined by commas; in a
/// workspace each with its repository's name before it, as `api:1a2b3c4`.
fn commits(site: &Site, start: i64, end: i64) -> String {
    let artifact = crate::checkout::work_target::work_mode(site)
        == Some(crate::project::work_mode::WorkMode::Artifact);
    // What a Reviewer or a Judge reads was committed by others.
    if artifact || !crate::crew::reading::of(site).is_empty() {
        return String::new();
    }
    let since = format!("--since=@{start}");
    let until = format!("--until=@{end}");
    let mut all = Vec::new();
    for c in crate::checkout::checkouts::worked(site).unwrap_or_default() {
        let commits = ["log", &since, &until, "--format=%h"];
        let said = crate::checkout::git::said(&c.worktree.path, &commits).unwrap_or_default();
        all.extend(said.split_whitespace().map(|commit| {
            if c.repository.is_empty() {
                commit.to_owned()
            } else {
                format!("{}:{commit}", c.repository)
            }
        }));
    }
    all.join(",")
}

/// The first line of what the agent wrote in `receipt`, as far as a session's record keeps it. It is
/// put as shared records are before it is cut, since half a path is no path any more.
fn progress_note(site: &Site, receipt: &Path) -> String {
    let text = fs::read_to_string(receipt).unwrap_or_default();
    let written = nightshift_domain::receipt_sessions::model_lines(&text);
    let Some(line) = written
        .lines()
        .find(|l| !l.starts_with('#') && !l.trim().is_empty())
    else {
        return String::new();
    };
    let line = Shared::at(site, receipt).map_or_else(|| line.to_owned(), |mut s| s.text(line));
    line.chars().take(160).collect()
}

/// The span the last two marks enclose: its figures, the hosts whose readings moved, its clock
/// and the number of the mark that closed it.
struct Span {
    fields: String,
    hosts: String,
    start: i64,
    end: i64,
    nr: usize,
}

/// The host and model of the conversation on record, and the source its readings come from; the
/// source is empty when it has none.
fn bound_hosts(site: &Site) -> (String, String) {
    let host = records::session_host(site);
    let source = bound_source(site, &host);
    if !source.is_empty() {
        return (source.clone(), source);
    }
    let model = crate::shift::shift_records::launch_model(site);
    let model = if model.is_empty() { "-" } else { &model };
    (format!("{host}/{model}"), source)
}

/// The host and model an agent was started on, for one whose conversation no hook recorded; empty
/// for a run that is no agent.
fn started_on(site: &Site) -> String {
    let run = site.selected_shift().unwrap_or_default();
    if !crate::crew::agents::is_agent(site) {
        return String::new();
    }
    let seat = crate::crew::agents::seat(site, &run);
    if seat.host.is_empty() {
        return String::new();
    }
    format!("{}/{}", seat.host, seat.model.as_deref().unwrap_or("-"))
}

fn span(site: &Site) -> Option<Span> {
    let last = usage::last_item(site)?;
    let mut cells = last.split('\t');
    let fields = cells.next().unwrap_or("").to_owned();
    let seconds: i64 = cells.next().unwrap_or("0").parse().unwrap_or(0);
    let marks = marks_text(site);
    let lines: Vec<&str> = marks.split_terminator('\n').collect();
    let col = |line: &str, n: usize| line.split('\t').nth(n).unwrap_or("").to_owned();
    let (earlier, later) = match lines.len() {
        0 => (String::new(), String::new()),
        1 => (col(lines[0], 4), col(lines[0], 4)),
        n => (col(lines[n - 2], 4), col(lines[n - 1], 4)),
    };
    let (fields, hosts) = span_figures(site, (&earlier, &later), fields);
    let end = lines
        .last()
        .map(|l| col(l, 0))
        .filter(|e| nightshift_domain::words::is_digits(e))?;
    let end: i64 = end.parse().ok()?;
    Some(Span {
        fields,
        hosts,
        start: end - seconds,
        end,
        nr: lines.len(),
    })
}

/// What a span spent and the hosts that spent it, from the host totals at its two ends; `fields` is
/// what all of them spent together.
fn span_figures(
    site: &Site,
    (earlier, later): (&str, &str),
    mut fields: String,
) -> (String, String) {
    let mut hosts = span_hosts(earlier, later);
    let mut source = hosts.clone();
    if hosts.is_empty() {
        if crate::host::ownership::session_present(site) {
            (hosts, source) = bound_hosts(site);
            if source.is_empty() {
                fields.clear();
            }
        } else {
            hosts = started_on(site);
        }
    }
    if !format!("{earlier}{later}").is_empty() && (!source.is_empty() || hosts.is_empty()) {
        fields = span_fields(earlier, later, "cursor", &source);
    }
    (fields, hosts)
}

/// The item a run has in hand, and the line its session would have if it closed now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InHand {
    pub label: String,
    pub line: String,
}

/// How the line of a session in hand says it ended.
const NOT_ENDED: &str = "in-hand";

/// The work a run has in hand since the last mark closed the work before it, up to its last sign of
/// work, or to where a pause that has not ended began. `None` for a run that is not at work or holds
/// no item.
#[must_use]
pub fn in_hand(site: &Site) -> Option<InHand> {
    if !site.is_live() || !accounting(site) {
        return None;
    }
    let label = usage::active(site)?;
    let start = usage::last_mark_at(site)?;
    let end = crate::host::turn::last_work(site)?
        .min(crate::system::clock::epoch_now())
        .min(usage::paused_since(site).unwrap_or(i64::MAX));
    if end <= start {
        return None;
    }
    let marks = marks_text(site);
    let earlier = marks
        .lines()
        .last()
        .and_then(|l| l.split('\t').nth(4))
        .unwrap_or("");
    let later = usage::host_totals(site).unwrap_or_default();
    let spent = usage::since_last_mark(site).0;
    let (fields, hosts) = span_figures(site, (earlier, &later), spent);
    let mut sp = Span {
        fields,
        hosts,
        start,
        end,
        nr: 0,
    };
    let (work, input, output, extras) = figures(site, &mut sp);
    let run = site.selected_shift().unwrap_or_default();
    Some(InHand {
        label,
        line: format!(
            "- {start} {end} {work} {input} {output} {NOT_ENDED} {extras} {SHIFT_FIELD}={run}"
        ),
    })
}

/// What the shift has in hand and each of its agents, the shift's own first.
#[must_use]
pub fn all_in_hand(site: &Site) -> Vec<InHand> {
    in_hand(site)
        .into_iter()
        .chain(agents_in_hand(site))
        .collect()
}

/// What each agent of the shift has in hand.
#[must_use]
pub fn agents_in_hand(site: &Site) -> Vec<InHand> {
    let shift = site.selected_shift().unwrap_or_default();
    crate::crew::agents::of(site, &shift)
        .iter()
        .filter_map(|agent| in_hand(&site.for_shift(agent)))
        .collect()
}

/// The session line's figures: working time, input, output, and the named fields that say what was
/// measured.
fn figures(site: &Site, sp: &mut Span) -> (String, String, String, String) {
    let paused = usage::paused_between(site, sp.start, sp.end).unwrap_or_else(|| "0".to_owned());
    let (paused_sec, why) = paused
        .split_once('\t')
        .map_or((paused.clone(), String::new()), |(s, w)| {
            (s.to_owned(), w.to_owned())
        });
    let mut work = (sp.end - sp.start - paused_sec.parse::<i64>().unwrap_or(0))
        .max(0)
        .to_string();
    let mut paused_out = paused_sec;
    if records::receipts(site, "duration") == "off" {
        work = "off".into();
        paused_out = "off".into();
    }
    let (input, output, mut extras) = token_figures(site, &sp.fields);
    put!(extras, " paused={paused_out}");
    if !why.is_empty() {
        put!(extras, " why={}", encode(&why));
    }
    if sp.hosts.is_empty() {
        // Of several models the shift ran on, nothing says which one worked this span.
        sp.hosts = usage::hosts(site)
            .filter(|all| !all.contains("; "))
            .unwrap_or_default()
            .replace(' ', "/");
    }
    if !sp.hosts.is_empty() {
        put!(extras, " host={}", sp.hosts);
    }
    (work, input, output, extras)
}

/// Input, output and the cache and reasoning fields of a span's `fields`, `-` for each that is
/// missing, or `off` for each when the receipts leave usage out.
fn token_figures(site: &Site, fields: &str) -> (String, String, String) {
    if records::receipts(site, "usage") == "off" {
        return (
            "off".to_owned(),
            "off".to_owned(),
            "cw=off cr=off rea=off".to_owned(),
        );
    }
    let get = |d: &str| {
        field(fields, d)
            .filter(|v| !v.is_empty())
            .map_or_else(|| "-".to_owned(), str::to_owned)
    };
    (
        get("input"),
        get("output"),
        format!(
            "cw={} cr={} rea={}",
            get("cache_write"),
            get("cache_read"),
            get("reasoning")
        ),
    )
}

/// The effort, commits, progress note and budgets reached for `label`'s span, each added to
/// `extras` when there is one.
fn context_extras(
    site: &Site,
    (label, start, end): (&str, i64, i64),
    receipt: &Path,
    extras: &mut String,
) {
    let effort = records::launch_effort(site);
    if !effort.is_empty() {
        put!(extras, " effort={effort}");
    }
    let host = records::session_host(site);
    if let Some(connection) = accounts::told_of_shift(site, &host) {
        put!(extras, " {CONNECTION_FIELD}={connection}");
    }
    let commits = commits(site, start, end);
    if !commits.is_empty() {
        put!(extras, " commits={commits}");
    }
    let note = progress_note(site, receipt);
    if !note.is_empty() {
        put!(extras, " note={}", encode(&note));
    }
    for kind in ["soft", "hard"] {
        let Some(at) = records::budget_reached(site, label, kind) else {
            continue;
        };
        put!(extras, " {kind}={at}");
        if !extras.contains(" limit=") {
            put!(
                extras,
                " limit={}",
                encode(&records::budget_text(site, label))
            );
        }
    }
}

/// What the checkpoints of the shift's sessions open with.
pub(super) fn generation(site: &Site) -> String {
    let sid = crate::checkout::work_target::policy_shift_id(site).unwrap_or_default();
    usage::generation(
        site,
        Some(&sid).filter(|s| !s.is_empty()).map(String::as_str),
    )
}

/// The span the last mark just closed, recorded as one session in the item's receipt.
pub fn session_row(site: &Site, label: &str, ended: &str) {
    let Some(mut sp) = span(site) else { return };
    let receipt = crate::receipt::receipts::path(site, label, None);
    let (work, input, output, mut extras) = figures(site, &mut sp);
    context_extras(site, (label, sp.start, sp.end), &receipt, &mut extras);
    let prev = receipt_ledger::session_data(&receipt)
        .ok()
        .and_then(|d| d.lines().last().map(str::to_owned))
        .unwrap_or_default();
    let sid = crate::checkout::work_target::policy_shift_id(site).unwrap_or_default();
    let generation = generation(site);
    put!(extras, " checkpoint={generation}:{}", sp.nr);
    if records::receipts(site, "usage") != "off" {
        if let Err(e) = usage::turn_resolve(site, label, &sp.nr.to_string()) {
            eprintln!("ns: Cursor turns were not resolved: {e}");
        }
        for turn in usage::turns_for(site, label, &sp.nr.to_string())
            .lines()
            .filter(|t| !t.is_empty())
        {
            put!(extras, " turn={turn}");
        }
    }
    if let Some(who) = crate::checkout::shared_shift::worker(site) {
        put!(extras, " {BY_FIELD}={}", encode(&who.to_string()));
    }
    let conversation = conversation_kept(site, &prev);
    if !conversation.is_empty() {
        put!(extras, " {SESSION_FIELD}={}", encode(&conversation));
    }
    let (park_keys, snag_keys) = (
        records::unseen_keys(site, "parking-lot"),
        records::unseen_keys(site, "snag-log"),
    );
    if !park_keys.is_empty() {
        put!(extras, " parked={}", park_keys.len());
    }
    if !snag_keys.is_empty() {
        put!(extras, " snags={}", snag_keys.len());
    }
    let sid_cell = if sid.is_empty() { "-".to_owned() } else { sid };
    let row = format!(
        "{sid_cell} {} {} {work} {input} {output} {ended} {extras}",
        sp.start, sp.end
    );
    match receipt_ledger::add_session(&receipt, label, &row, site.selected_shift().as_deref()) {
        Ok(()) => {
            let remembered = records::remember(site, "parking-lot", &park_keys)
                .and_then(|()| records::remember(site, "snag-log", &snag_keys));
            if let Err(e) = remembered {
                eprintln!("ns: the counted inbox entries were not recorded: {e}");
            }
        }
        Err(e) => eprintln!(
            "ns: the session was not recorded in {}: {e}",
            receipt.display()
        ),
    }
    if let Err(e) = crate::host::observed::redraw(site, &receipt, label) {
        eprintln!(
            "ns: the commands that ran were not listed beside {}: {e}",
            receipt.display()
        );
    }
    handoff_log(site, label, &prev, &row);
}

/// The conversation a session line still names: the live one, else the one the line before it
/// kept, else the lease's.
fn conversation_kept(site: &Site, prev: &str) -> String {
    let live = records::session_line(site, 1);
    if !live.is_empty() {
        return live;
    }
    let named = decode(extra(prev, SESSION_FIELD));
    if !named.is_empty() {
        return named;
    }
    crate::shift::lease::load(site)
        .map(|lease| lease.session)
        .filter(|session| !session.is_empty())
        .unwrap_or_default()
}

fn bound_source(site: &Site, host: &str) -> String {
    let Some(table) = usage::dir(site)
        .and_then(|d| fs::read_to_string(d.join(nightshift_domain::layout::SEGMENTS_FILE)).ok())
    else {
        return String::new();
    };
    let payload = crate::host::hosts::field(host, "USAGE_SOURCE").as_deref() == Some("payload");
    let id = if payload {
        format!("{host}:{}", records::session_line(site, 1))
    } else {
        records::session_line(site, 2)
    };
    if id.is_empty() || id == format!("{host}:") {
        return String::new();
    }
    let kind = crate::host::hosts::field(host, "USAGE_SOURCE").unwrap_or_default();
    nightshift_domain::usage_turns::bound_source(&table, host, &kind, &id)
}

/// When the session that just closed ran on another host or model than the one before it, the
/// shift log records the handoff and what the outgoing session left.
pub fn handoff_log(site: &Site, label: &str, prev: &str, row: &str) {
    let (was, now) = (ran_on(prev), ran_on(row));
    if was.is_empty() || now.is_empty() || was == now {
        return;
    }
    let commits = extra(prev, "commits");
    let note = decode(extra(prev, "note"));
    let commits = if commits.is_empty() {
        "none".to_owned()
    } else {
        commits.replace(',', ", ")
    };
    let mut line = format!(
        "handoff · {label} · {} → {} · outgoing commits: {commits}",
        host_words(&was),
        host_words(&now)
    );
    if !note.is_empty() {
        put!(line, " · last note: {note}");
    }
    shift_log::note(site, &line);
}
