//! The clock-out gate's item accounting: the marks that close each item's span, the session row
//! each span becomes in the item's receipt, and following the item being worked.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use nightshift_domain::gate;
use nightshift_domain::punch;
use nightshift_domain::session_words::{decode, encode, extra, host_words, SHIFT_FIELD};
use nightshift_domain::usage::{field, span_hosts};
use nightshift_domain::usage_turns::span_fields;

use crate::clock::{local_time, Precision};
use crate::shared_text::Shared;
use crate::site::Site;
use crate::state_dir::is_plain_file;
use crate::{
    receipt_files, receipt_ledger, receipts_index, shift_log, shift_records as records, usage,
};

fn open_labels(text: &str) -> Vec<String> {
    punch::items(text)
        .into_iter()
        .filter(|i| i.state.as_str() == "open")
        .map(|i| i.label)
        .collect()
}

fn marks_text(site: &Site) -> String {
    usage::dir(site)
        .and_then(|d| fs::read_to_string(d.join(nightshift_domain::layout::MARKS_FILE)).ok())
        .unwrap_or_default()
}

/// The shift's own start mark, written before any reading, with each transcript given a baseline
/// at what it already holds so the first item is not billed for the planning before it.
///
/// # Errors
/// The marks or the baseline could not be written.
pub fn mark_arm(site: &Site, transcripts: &[&Path]) -> std::io::Result<()> {
    mark_arm_at(site, transcripts, crate::clock::epoch_now())
}

/// The same for a run whose work began at `at`, before it was recorded.
///
/// # Errors
/// The marks or the baseline could not be written.
pub fn mark_arm_at(site: &Site, transcripts: &[&Path], at: i64) -> std::io::Result<()> {
    let dir = usage::dir(site).ok_or_else(|| std::io::Error::other("no usage folder"))?;
    fs::create_dir_all(&dir)?;
    if fs::metadata(dir.join(nightshift_domain::layout::MARKS_FILE)).is_ok_and(|m| m.len() > 0) {
        return Ok(());
    }
    for t in transcripts.iter().filter(|t| t.is_file()) {
        let bytes = fs::metadata(t)?.len();
        let segments = dir.join(nightshift_domain::layout::SEGMENTS_FILE);
        let id = usage::transcript_id(t);
        let table = fs::read_to_string(&segments).unwrap_or_default();
        if !table.lines().any(|l| l.starts_with(&format!("{id}\t"))) {
            crate::write::append(
                &segments,
                &format!("{id}\tclaude\t\ttranscript-incremental\t{bytes}\t\t\t\n"),
            )?;
        }
    }
    let generation =
        crate::ids::shift_id(site).ok_or_else(|| std::io::Error::other("no shift id"))?;
    crate::write::append(
        &dir.join(nightshift_domain::layout::MARKS_FILE),
        &format!("{at}\tarm\t\t\t\t{generation}\n"),
    )?;
    crate::events::record(
        site,
        &crate::events::writer("runtime"),
        crate::events::note(
            nightshift_domain::events::Kind::Started,
            "",
            "",
            "the shift armed",
        ),
    );
    let mut seen = String::new();
    for kind in ["parking-lot", "snag-log"] {
        for key in records::inbox_keys(site, kind)
            .into_iter()
            .filter(|k| !k.is_empty())
        {
            put!(seen, "{kind}\t{key}\n");
        }
    }
    fs::write(dir.join("inbox-seen"), seen)?;
    receipts_index::write_index(site, false)
}

/// How a session that is not a tick ended: blocked when a parked decision records the item as
/// stalled, switched away otherwise.
#[must_use]
pub fn session_end(site: &Site, label: &str) -> &'static str {
    let lot = crate::shift_page::parking_entries(site)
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
    let artifact =
        crate::work_target::work_mode(site) == Some(crate::work_mode::WorkMode::Artifact);
    // What a Reviewer or a Judge reads was committed by others.
    if artifact || !crate::reading::of(site).is_empty() {
        return String::new();
    }
    let since = format!("--since=@{start}");
    let until = format!("--until=@{end}");
    let mut all = Vec::new();
    for c in crate::checkouts::worked(site).unwrap_or_default() {
        let said = Command::new("git")
            .arg("-C")
            .arg(&c.worktree.path)
            .args(crate::git::PLAIN)
            .args(["log", &since, &until, "--format=%h"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map_or_default(|o| String::from_utf8_lossy(&o.stdout).into_owned());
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
    let model = crate::shift_records::launch_model(site);
    let model = if model.is_empty() { "-" } else { &model };
    (format!("{host}/{model}"), source)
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
        .filter(|e| !e.is_empty() && e.bytes().all(|b| b.is_ascii_digit()))?;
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
    if hosts.is_empty() && records::session_present(site) {
        (hosts, source) = bound_hosts(site);
        if source.is_empty() {
            fields.clear();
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
    let end = crate::turn::last_work(site)?
        .min(crate::clock::epoch_now())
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
    let shift = site.selected_shift().unwrap_or_default();
    let agents = crate::agents::of(site, &shift);
    std::iter::once(in_hand(site))
        .chain(agents.iter().map(|agent| in_hand(&site.for_shift(agent))))
        .flatten()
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
        sp.hosts = usage::hosts(site)
            .unwrap_or_default()
            .replace("; ", "+")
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

/// The span the last mark just closed, recorded as one session in the item's receipt.
pub fn session_row(site: &Site, label: &str, ended: &str) {
    let Some(mut sp) = span(site) else { return };
    let receipt = crate::receipts::path(site, label, None);
    let (work, input, output, mut extras) = figures(site, &mut sp);
    context_extras(site, (label, sp.start, sp.end), &receipt, &mut extras);
    let prev = receipt_ledger::session_data(&receipt)
        .ok()
        .and_then(|d| d.lines().last().map(str::to_owned))
        .unwrap_or_default();
    let sid = crate::work_target::policy_shift_id(site).unwrap_or_default();
    let generation = usage::generation(
        site,
        Some(&sid).filter(|s| !s.is_empty()).map(String::as_str),
    );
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
    if let Err(e) = crate::observed::redraw(site, &receipt, label) {
        eprintln!(
            "ns: the commands that ran were not listed beside {}: {e}",
            receipt.display()
        );
    }
    handoff_log(site, label, &prev, &sp.hosts);
}

fn bound_source(site: &Site, host: &str) -> String {
    let Some(table) = usage::dir(site)
        .and_then(|d| fs::read_to_string(d.join(nightshift_domain::layout::SEGMENTS_FILE)).ok())
    else {
        return String::new();
    };
    let payload = crate::hosts::field(host, "USAGE_SOURCE").as_deref() == Some("payload");
    let id = if payload {
        format!("{host}:{}", records::session_line(site, 1))
    } else {
        records::session_line(site, 2)
    };
    if id.is_empty() || id == format!("{host}:") {
        return String::new();
    }
    let kind = crate::hosts::field(host, "USAGE_SOURCE").unwrap_or_default();
    nightshift_domain::usage_turns::bound_source(&table, host, &kind, &id)
}

/// When the session that just closed ran on another host or model than the one before it, the
/// shift log records the handoff and what the outgoing session left.
pub fn handoff_log(site: &Site, label: &str, prev: &str, hosts: &str) {
    if prev.is_empty() || hosts.is_empty() {
        return;
    }
    let was = extra(prev, "host");
    if was.is_empty() || was == hosts {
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
        host_words(was),
        host_words(hosts)
    );
    if !note.is_empty() {
        put!(line, " · last note: {note}");
    }
    shift_log::note(site, &line);
}

/// Whether the item is still an open box.
#[must_use]
pub fn item_is_open(site: &Site, label: &str) -> bool {
    open_labels(&crate::punch_file::text(site))
        .iter()
        .any(|l| l == label)
}

/// Whether an armed shift with receipts on is keeping marks.
#[must_use]
pub fn accounting(site: &Site) -> bool {
    site.path("armed").is_some_and(|a| a.is_file())
        && records::receipts_enabled(site)
        && usage::dir(site).is_some_and(|d| {
            fs::metadata(d.join(nightshift_domain::layout::MARKS_FILE)).is_ok_and(|m| m.len() > 0)
        })
}

/// The marks the tick of `label` writes, its session row and the records each tick draws.
pub fn usage_tick(site: &Site, label: &str) {
    if !site.state().root().is_dir() || !records::receipts_enabled(site) {
        return;
    }
    let marks = marks_text(site);
    let since: i64 = marks
        .lines()
        .last()
        .and_then(|l| l.split('\t').next())
        .and_then(|e| e.parse().ok())
        .unwrap_or(0);
    let (at, total, hosts) = late_tick(site, label, since);
    if usage::mark(site, label, "tick", at, total.as_deref(), hosts.as_deref()).is_err() {
        return;
    }
    let receipt = crate::receipts::path(site, label, None);
    let stopped = punch::items(&crate::punch_file::text(site))
        .iter()
        .any(|i| i.state.as_str() == "stopped" && i.label == label);
    session_row(site, label, if stopped { "stopped" } else { "ticked" });
    let day = crate::clock::today();
    let steps: [(&str, std::io::Result<()>); 7] = [
        ("budget", records::budget_forget(site, label)),
        ("label", receipt_files::track_label(&receipt, label, &day)),
        ("file map", crate::file_map::tick(site, label)),
        ("commits", crate::commit_credit::tick(site, label)),
        ("repository", crate::checkouts::tick(site)),
        ("architecture", crate::architecture::tick(site, label)),
        ("evidence", crate::evidence::record(site, label)),
    ];
    for (what, result) in steps {
        if let Err(e) = result {
            eprintln!("ns: the {what} record of {label} was not updated: {e}");
        }
    }
    clear_due(site);
    if let Err(e) = receipts_index::write_index(site, false) {
        eprintln!("ns: the receipts index was not rewritten: {e}");
    }
    crate::shared_records::settle(site);
}

/// When a tick of `label` after `since` was recorded late, its time, token total and hosts from
/// the session transcript, logged; all `None` when it was not.
fn late_tick(
    site: &Site,
    label: &str,
    since: i64,
) -> (Option<i64>, Option<String>, Option<String>) {
    let Some(late) = usage::late_tick(site, label, since) else {
        return (None, None, None);
    };
    let mut c = late.trim_end_matches('\n').split('\t');
    let at: Option<i64> = c.next().and_then(|v| v.parse().ok());
    let total = c.next().map(str::to_owned);
    let hosts = c.next().map(str::to_owned);
    let when = at
        .and_then(|a| local_time(a, Precision::Second))
        .unwrap_or_default();
    shift_log::note(site, &format!("gate: \"{label}\" was ticked at {when} and recorded late; its time and tokens come from the session transcript"));
    (at, total, hosts)
}

/// The receipt-due and report-due markers removed; a failure other than absence is told.
fn clear_due(site: &Site) {
    for f in ["receipt-due", "report-due"]
        .into_iter()
        .filter_map(|k| site.path(k))
    {
        if let Err(e) = fs::remove_file(&f) {
            if e.kind() != std::io::ErrorKind::NotFound {
                eprintln!("ns: could not remove {}: {e}", f.display());
            }
        }
    }
}

/// Follow the item being worked: when it changes, the span so far closes on the item that was
/// being worked, and the running span is charged to the new one.
pub fn switch(site: &Site, active: &str) {
    if active.is_empty() {
        return;
    }
    let owner = usage::active(site).unwrap_or_default();
    if owner == active || !accounting(site) {
        return;
    }
    if !owner.is_empty() && item_is_open(site, &owner) {
        if usage::mark(site, &owner, "switch", None, None, None).is_err() {
            return;
        }
        session_row(site, &owner, session_end(site, &owner));
    }
    set_active(site, Some(active));
}

fn set_active(site: &Site, label: Option<&str>) {
    if let Err(e) = usage::set_active(site, label) {
        eprintln!("ns: the item being worked was not recorded: {e}");
    }
}

/// An agent clocking out closes the session of the item it worked.
///
/// # Errors
/// The mark could not be written.
pub fn handback(site: &Site) -> std::io::Result<()> {
    handback_at(site, None)
}

/// The same for an agent whose work ended at `at`; now when it is `None`.
///
/// # Errors
/// The mark could not be written.
pub fn handback_at(site: &Site, at: Option<i64>) -> std::io::Result<()> {
    if !accounting(site) {
        return Ok(());
    }
    let Some(owner) = usage::active(site) else {
        return Ok(());
    };
    usage::mark(site, &owner, "switch", at, None, None)?;
    session_row(site, &owner, "switched-away");
    set_active(site, None);
    receipts_index::write_index(site, false)
}

/// A shift ending with an item open closes that item's session as paused.
///
/// # Errors
/// The mark could not be written.
pub fn flush(site: &Site, at: Option<i64>) -> std::io::Result<()> {
    if !accounting(site) {
        return Ok(());
    }
    let Some(owner) = usage::active(site) else {
        return Ok(());
    };
    if item_is_open(site, &owner) {
        usage::mark(site, &owner, "pause", at, None, None)?;
        session_row(site, &owner, "paused");
    }
    set_active(site, None);
    Ok(())
}

/// The closed items that still need a mark; observing records the open boxes' earlier marks.
///
/// # Errors
/// The reopened record is a link, or could not be written.
pub fn uncharged_labels(site: &Site, observe: bool) -> std::io::Result<Vec<String>> {
    let dir = usage::dir(site).ok_or_else(|| std::io::Error::other("no usage folder"))?;
    let reopened = dir.join("reopened.tsv");
    if observe && fs::symlink_metadata(&reopened).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(std::io::Error::other("the reopened record is a link"));
    }
    let marks = if is_plain_file(&dir.join(nightshift_domain::layout::MARKS_FILE)) {
        fs::read_to_string(dir.join(nightshift_domain::layout::MARKS_FILE))?
    } else {
        String::new()
    };
    let known = if is_plain_file(&reopened) {
        fs::read_to_string(&reopened)?
    } else {
        String::new()
    };
    let text = crate::punch_file::text(site);
    let (labels, added) = gate::uncharged(
        &marks,
        &known,
        &open_labels(&text),
        &gate::ticked_labels(&text),
        observe,
    );
    if !added.is_empty() {
        crate::write::append(&reopened, &format!("{}\n", added.join("\n")))?;
    }
    Ok(labels)
}

/// Each Start gives the new work its own baseline and selects the first open box; a span an older
/// Stop left open closes at `prior_end`.
///
/// # Errors
/// A mark or the start record could not be written.
pub fn start(site: &Site, prior_end: Option<i64>) -> std::io::Result<()> {
    if !records::receipts_enabled(site) {
        return Ok(());
    }
    let Some(first) = open_labels(&crate::punch_file::text(site))
        .into_iter()
        .next()
    else {
        return Ok(());
    };
    let reference =
        usage::start_ref(site).ok_or_else(|| std::io::Error::other("no usage folder"))?;
    if let Some(parent) = reference.parent() {
        fs::create_dir_all(parent)?;
    }
    let marks = marks_text(site);
    if !marks.is_empty() {
        let last: i64 = marks
            .lines()
            .last()
            .and_then(|l| l.split('\t').next())
            .and_then(|e| e.parse().ok())
            .unwrap_or(0);
        if let Some(end) = prior_end.filter(|e| last < *e) {
            flush(site, Some(end))?;
        }
        uncharged_labels(site, true)?;
        usage::mark(site, "", "resume", None, None, None)?;
    }
    fs::write(&reference, "")?;
    usage::set_active(site, Some(&first))
}

/// Catch the marks up to the boxes: each newly closed item gets its tick, the item being worked
/// first; `transcripts` arm the shift when no mark exists yet.
///
/// # Errors
/// The reopened record could not be read or written.
pub fn sync(site: &Site, transcripts: &[&Path]) -> std::io::Result<()> {
    if !site.state().root().is_dir() || !site.path("punch-list").is_some_and(|p| p.is_file()) {
        return Ok(());
    }
    if !site.path("armed").is_some_and(|a| a.is_file()) || !records::receipts_enabled(site) {
        return Ok(());
    }
    if usage::mark_count(site) == 0 {
        mark_arm(site, transcripts)?;
    }
    if site.parent_shift().is_some() {
        return Ok(());
    }
    let mut labels = uncharged_labels(site, true)?;
    if labels.is_empty() {
        return Ok(());
    }
    let owner = usage::active(site).unwrap_or_default();
    if !owner.is_empty() {
        owner_first(site, &owner, &mut labels);
    }
    for label in labels {
        usage_tick(site, &label);
    }
    set_active(site, None);
    Ok(())
}

/// The active item `owner` charged first when it is among `labels`; else, when it is still open,
/// its span closed as a switch.
fn owner_first(site: &Site, owner: &str, labels: &mut Vec<String>) {
    if labels.iter().any(|l| l == owner) {
        let mut seen = false;
        labels.retain(|l| l != owner || std::mem::replace(&mut seen, true));
        labels.insert(0, owner.to_owned());
    } else if item_is_open(site, owner)
        && usage::mark(site, owner, "switch", None, None, None).is_ok()
    {
        session_row(site, owner, session_end(site, owner));
    }
}

/// The running totals the last mark at or before `end` holds: `(total, host totals)`.
fn totals_at(marks: &str, end: i64) -> (String, String) {
    let mut out = (String::new(), String::new());
    for line in marks.split_terminator('\n') {
        let c: Vec<&str> = line.split('\t').collect();
        let at = c.first().copied().unwrap_or("");
        if !at.is_empty()
            && at.bytes().all(|b| b.is_ascii_digit())
            && at.parse::<i64>().is_ok_and(|a| a <= end)
        {
            out = (
                c.get(2).copied().unwrap_or("").to_owned(),
                c.get(4).copied().unwrap_or("").to_owned(),
            );
        }
    }
    out
}

fn readable_rows(site: &Site) -> Vec<PathBuf> {
    let Some(table) = usage::dir(site)
        .and_then(|d| fs::read_to_string(d.join(nightshift_domain::layout::SEGMENTS_FILE)).ok())
    else {
        return Vec::new();
    };
    let complete = table.rfind('\n').map_or("", |at| &table[..at]);
    complete
        .split('\n')
        .filter_map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            let (path, source) = (
                c.first().copied().unwrap_or(""),
                c.get(3).copied().unwrap_or(""),
            );
            (usage::read_kind(source).is_some() && is_plain_file(Path::new(path)))
                .then(|| PathBuf::from(path))
        })
        .collect()
}

/// Close one span the transcripts account for with a mark at `end` charged to `label`, and record
/// it as a session ending `ended`. Returns the new running totals, or `None` when the transcripts
/// show no spend in it.
fn close_from_transcript(
    site: &Site,
    label: &str,
    kind: &str,
    ended: &str,
    (start, end): (i64, i64),
    last: &(String, String),
) -> Option<(String, String)> {
    if let Err(e) = usage::apply_limits(site, start, end) {
        eprintln!("ns: usage-limit pauses were not recorded: {e}");
    }
    let window = usage::window(site, start, end)?;
    let mut cells = window.trim_end_matches('\n').splitn(2, '\t');
    let (spent, hosts) = (
        cells.next().unwrap_or("").to_owned(),
        cells.next().unwrap_or("").to_owned(),
    );
    if spent.is_empty() {
        return None;
    }
    let total = nightshift_domain::usage::add(&last.0, &spent);
    let host_totals = nightshift_domain::usage::merge_hosts(&last.1, &hosts);
    usage::mark(
        site,
        label,
        kind,
        Some(end),
        Some(&total),
        Some(&host_totals),
    )
    .ok()?;
    shift_log::note(site, &format!("usage: \"{label}\" had no hook mark in its span; its time and tokens come from the session transcript"));
    session_row(site, label, ended);
    Some((total, host_totals))
}

/// Read time and tokens from the host transcripts for every item worked after the last hook mark:
/// a tick a transcript shows closes that item, and an item still open runs to the transcript's
/// last line. A span that already holds a hook mark is left as recorded, and nothing is
/// estimated. Returns whether any span was written.
///
/// # Errors
/// A mark could not be written.
pub fn rebuild_unhooked(site: &Site) -> std::io::Result<bool> {
    let dir = usage::dir(site).ok_or_else(|| std::io::Error::other("no usage folder"))?;
    let marks_file = dir.join(nightshift_domain::layout::MARKS_FILE);
    if !records::receipts_enabled(site)
        || !is_plain_file(&marks_file)
        || fs::metadata(&marks_file)?.len() == 0
        || !dir.join(nightshift_domain::layout::SEGMENTS_FILE).is_file()
    {
        return Ok(false);
    }
    let text = crate::punch_file::text(site);
    if text.is_empty() {
        return Ok(false);
    }
    let marks = fs::read_to_string(&marks_file)?;
    let last = marks.lines().last().unwrap_or("");
    let col = |n: usize| last.split('\t').nth(n).unwrap_or("").to_owned();
    let Ok(mut start) = col(0).parse::<i64>() else {
        return Ok(false);
    };
    let mut totals = (col(2), col(4));
    let paths = readable_rows(site);
    let mut events: Vec<(i64, String)> = punch::items(&text)
        .into_iter()
        .filter_map(|item| {
            paths
                .iter()
                .filter_map(|p| usage::earliest_tick(p, &item.label, start))
                .min()
                .map(|at| (at, item.label))
        })
        .collect();
    events.sort();
    let mut wrote = false;
    for (end, label) in events {
        if end <= start {
            continue;
        }
        wrote |= tick_span(site, &marks_file, &label, (start, end), &mut totals)?;
        start = end;
    }
    wrote |= pause_active(site, &marks_file, &paths, start, &totals)?;
    if wrote {
        if let Err(e) = receipts_index::write_index(site, false) {
            eprintln!("ns: the receipts index was not rewritten: {e}");
        }
        crate::morning::redraw(site);
    }
    Ok(wrote)
}

/// The span of a tick of `label` closed from the transcript unless the marks already hold it;
/// `totals` move to its end either way. Returns whether a span was written.
///
/// # Errors
/// The marks could not be read.
fn tick_span(
    site: &Site,
    marks_file: &Path,
    label: &str,
    (start, end): (i64, i64),
    totals: &mut (String, String),
) -> std::io::Result<bool> {
    let marks = fs::read_to_string(marks_file)?;
    if nightshift_domain::usage::span_marked(&marks, start, end) {
        *totals = totals_at(&marks, end);
        return Ok(false);
    }
    let Some(next) = close_from_transcript(site, label, "tick", "ticked", (start, end), totals)
    else {
        return Ok(false);
    };
    if usage::active(site).as_deref() == Some(label) {
        set_active(site, None);
    }
    *totals = next;
    Ok(true)
}

/// The open active item's span from `start` to the transcripts' last entry closed as a pause,
/// unless the marks already hold it. Returns whether a span was written.
///
/// # Errors
/// The marks could not be read.
fn pause_active(
    site: &Site,
    marks_file: &Path,
    paths: &[PathBuf],
    start: i64,
    totals: &(String, String),
) -> std::io::Result<bool> {
    let Some(active) = usage::active(site).filter(|a| item_is_open(site, a)) else {
        return Ok(false);
    };
    let end = paths.iter().filter_map(|p| usage::last_epoch(p)).max();
    let marks = fs::read_to_string(marks_file)?;
    let Some(end) =
        end.filter(|e| *e > start && !nightshift_domain::usage::span_marked(&marks, start, *e))
    else {
        return Ok(false);
    };
    if close_from_transcript(site, &active, "pause", "paused", (start, end), totals).is_none() {
        return Ok(false);
    }
    set_active(site, None);
    Ok(true)
}
