//! The clock-out gate's item accounting: the marks that close each item's span, the session row
//! each span becomes in the item's receipt, and following the item being worked.

mod row;
mod stretches;
mod unhooked;

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::fmt::Write as _;
use std::path::Path;

use nightshift_domain::{gate, punch};

use crate::host::usage;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::receipt::receipt_files;
use crate::receipt::receipts_index;
use crate::shift::shift_log;
use crate::shift::shift_records as records;
use crate::system::clock::{local_time, Precision};

pub use row::{
    agents_in_hand, all_in_hand, handoff_log, in_hand, session_end, session_row, InHand,
};
pub use unhooked::{rebuild_through, rebuild_unhooked};

/// The command that settles a stopped shift's figures after Stop has returned.
pub const SETTLE_STOP: &str = "settle-stop";

/// Whether Start has gone on with the shift since `at`: a resume mark at or after that moment.
#[must_use]
pub fn went_on_after(site: &Site, at: i64) -> bool {
    marks_text(site).lines().any(|line| {
        let epoch = line.split('\t').next().and_then(|e| e.parse::<i64>().ok());
        line.split('\t').nth(3) == Some("resume") && epoch.is_some_and(|e| e >= at)
    })
}

/// The record of the conversation a stopped shift let go of, among its usage records: the figures
/// closed after the stop still say which host, model and conversation worked.
const LET_GO: &str = "stopped-session";

/// Start the process that reads the transcripts and closes the stopped item's figures at `at`.
/// Stop itself does not wait; the shift log says when the process could not start. A shift that
/// keeps no marks has none to close.
pub fn start_settle(site: &Site, at: i64) {
    if marks_text(site).is_empty() {
        return;
    }
    if let Err(e) = keep_session(site) {
        shift_log::note(
            site,
            &format!("usage: the stopped conversation was not kept for its figures: {e}"),
        );
    }
    let shift = site.selected_shift().unwrap_or_default();
    let argv = crate::system::env::current_exe().map(|exe| {
        [
            exe.display().to_string(),
            SETTLE_STOP.to_owned(),
            site.workspace().display().to_string(),
            shift,
            at.to_string(),
        ]
    });
    let started =
        argv.and_then(|argv| crate::system::process::detach(site.workspace(), None, &argv, &[]));
    if let Err(e) = started {
        shift_log::note(
            site,
            &format!("usage: the stopped item's figures were not read: {e}"),
        );
    }
}

/// Keep a copy of the session record, which a stop removes at once. One already let go of has its
/// copy from the stop that did.
fn keep_session(site: &Site) -> std::io::Result<()> {
    let (Some(session), Some(dir)) = (site.path("session"), usage::dir(site)) else {
        return Ok(());
    };
    if !is_plain_file(&session) {
        return Ok(());
    }
    crate::system::write::replace(&dir.join(LET_GO), &fs::read_to_string(&session)?)
}

/// `site` read as the conversation it let go of left it; as it is when none was kept.
fn as_let_go(site: &Site) -> Site {
    usage::dir(site)
        .map(|dir| dir.join(LET_GO))
        .filter(|kept| is_plain_file(kept))
        .map_or_else(|| site.clone(), |kept| site.with_moved("session", kept))
}

/// Wait until no `settle-stop` of this workspace is still running. When the item is still open
/// and that process has not appeared yet, wait a moment for it.
pub fn wait_until_settled(site: &Site) {
    let workspace = site.workspace().display().to_string();
    let began = crate::system::clock::instant();
    let appear = std::time::Duration::from_millis(500);
    loop {
        let running = crate::system::process::commands().is_some_and(|rows| {
            rows.iter()
                .any(|(_, cmd)| cmd.contains(SETTLE_STOP) && cmd.contains(&workspace))
        });
        if running {
            crate::system::clock::sleep(std::time::Duration::from_millis(50));
            continue;
        }
        if usage::active(site).is_none() || crate::system::clock::since(began) >= appear {
            return;
        }
        crate::system::clock::sleep(std::time::Duration::from_millis(50));
    }
}

/// Close the item being worked at `at`: ticks the transcripts show, then the open span. The copy of
/// the session record goes once nothing is open any more.
pub fn settle_after_stop(site: &Site, at: i64) {
    if went_on_after(site, at) {
        return;
    }
    let let_go = as_let_go(site);
    settle(&let_go, at);
    if usage::active(site).is_none() {
        if let Some(kept) = usage::dir(site).map(|dir| dir.join(LET_GO)) {
            if let Err(e) = crate::system::write::drop_path(&kept) {
                eprintln!("ns: {} was not removed: {e}", kept.display());
            }
        }
    }
}

fn settle(site: &Site, at: i64) {
    if rebuild_through(site, Some(at)).is_err() {
        shift_log::note(
            site,
            "usage: items worked without hooks could not be read back from the session transcript",
        );
    }
    if went_on_after(site, at) {
        return;
    }
    if records::receipts_enabled(site) && charge(site).is_err() {
        shift_log::note(site, "stopped by owner with item accounting still pending");
    }
    if went_on_after(site, at) {
        return;
    }
    if close_stopped(site, at).is_err() {
        shift_log::note(site, "stopped by owner with item accounting still pending");
    }
}

/// The open item's session closed at `at`, also after clock-out has disarmed the shift.
fn close_stopped(site: &Site, at: i64) -> std::io::Result<()> {
    if !records::receipts_enabled(site) {
        return Ok(());
    }
    let held = site.hold(crate::system::lock::LONG_WAIT);
    if site.path("lock").is_some() && held.is_none() {
        return Err(std::io::Error::other("the item accounting lock is busy"));
    }
    if went_on_after(site, at) {
        return Ok(());
    }
    let Some(owner) = usage::active(site) else {
        return Ok(());
    };
    if item_is_open(site, &owner) {
        usage::mark(site, &owner, "pause", Some(at), None, None)?;
        session_row(site, &owner, "paused");
        if let Err(e) = receipts_index::write_index(site, false) {
            eprintln!("ns: the receipts index was not rewritten: {e}");
        }
        crate::receipt::morning::redraw(site);
    }
    set_active(site, None);
    drop(held);
    Ok(())
}

fn open_labels(text: &str) -> Vec<String> {
    punch::items(text)
        .into_iter()
        .enumerate()
        .filter(|(nth, i)| punch::item_is_open_work(text, *nth, i))
        .map(|(_, i)| i.label)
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
    mark_arm_at(site, transcripts, crate::system::clock::epoch_now())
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
    for t in transcripts.iter().filter(|t| t.holds_file()) {
        let bytes = fs::metadata(t)?.len();
        let segments = dir.join(nightshift_domain::layout::SEGMENTS_FILE);
        let id = usage::transcript_id(t);
        let table = fs::read_to_string(&segments).unwrap_or_default();
        if !table.lines().any(|l| l.starts_with(&format!("{id}\t"))) {
            crate::system::write::append(
                &segments,
                &format!("{id}\tclaude\t\ttranscript-incremental\t{bytes}\t\t\t\n"),
            )?;
        }
    }
    let generation =
        crate::record::ids::shift_id(site).ok_or_else(|| std::io::Error::other("no shift id"))?;
    crate::system::write::append(
        &dir.join(nightshift_domain::layout::MARKS_FILE),
        &format!("{at}\tarm\t\t\t\t{generation}\n"),
    )?;
    crate::shift::events::record(
        site,
        &crate::shift::events::writer("runtime"),
        crate::shift::events::note(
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

/// Whether the item is still an open box.
#[must_use]
pub fn item_is_open(site: &Site, label: &str) -> bool {
    open_labels(&crate::shift::punch_file::text(site))
        .iter()
        .any(|l| l == label)
}

/// Whether an armed shift with receipts on is keeping marks.
#[must_use]
pub fn accounting(site: &Site) -> bool {
    site.path("armed").is_some_and(|a| a.holds_file())
        && records::receipts_enabled(site)
        && usage::dir(site).is_some_and(|d| {
            fs::metadata(d.join(nightshift_domain::layout::MARKS_FILE)).is_ok_and(|m| m.len() > 0)
        })
}

/// The marks the tick of `label` at `now` writes, its session row and the records that tell of this
/// item.
fn usage_tick(site: &Site, label: &str, now: i64) {
    if !site.state().root().holds_folder() || !records::receipts_enabled(site) {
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
    let at = Some(at.unwrap_or(now).max(since));
    if usage::mark(site, label, "tick", at, total.as_deref(), hosts.as_deref()).is_err() {
        return;
    }
    session_row(site, label, closed_word(site, label));
    let settled =
        stretches::settle(site, label).and_then(|()| stretches::never_nought(site, label));
    if let Err(e) = settled {
        eprintln!("ns: whose the work before {label} was is not settled: {e}");
    }
    record_tick(site, label);
}

/// How the session that closed the item `label` ended: stopped at its hard budget, or ticked.
fn closed_word(site: &Site, label: &str) -> &'static str {
    let stopped = punch::items(&crate::shift::punch_file::text(site))
        .iter()
        .any(|i| i.state.as_str() == "stopped" && i.label == label);
    if stopped {
        "stopped"
    } else {
        "ticked"
    }
}

/// The records beside the marks that tell of an item once it is closed.
fn record_tick(site: &Site, label: &str) {
    let receipt = crate::receipt::receipts::path(site, label, None);
    let day = crate::system::clock::today();
    let steps: [(&str, std::io::Result<()>); 7] = [
        ("budget", records::budget_forget(site, label)),
        ("label", receipt_files::track_label(&receipt, label, &day)),
        ("file map", crate::receipt::file_map::tick(site, label)),
        ("commits", crate::receipt::commit_credit::tick(site, label)),
        ("repository", crate::checkout::checkouts::tick(site)),
        (
            "architecture",
            crate::receipt::architecture::tick(site, label),
        ),
        ("evidence", crate::receipt::evidence::record(site, label)),
    ];
    for (what, result) in steps {
        if let Err(e) = result {
            eprintln!("ns: the {what} record of {label} was not updated: {e}");
        }
    }
}

/// What follows the ticks booked by [`usage_tick`], once for all of them: the index of the receipts
/// and the shared records, which each take in the whole shift.
fn after_ticks(site: &Site) {
    clear_due(site);
    if let Err(e) = receipts_index::write_index(site, false) {
        eprintln!("ns: the receipts index was not rewritten: {e}");
    }
    crate::record::shared_records::settle(site);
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
    if !owner.is_empty() && item_is_open(site, &owner) && stretches::taken_up(site, &owner) {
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
    if observe && reopened.is_link() {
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
    let text = crate::shift::punch_file::text(site);
    // What was done before the shift came here is on another computer's account.
    let before = crate::checkout::shared_shift::done_before(site);
    let mut done = gate::ticked_labels(&text);
    done.retain(|label| !before.contains(label));
    let (labels, added) = gate::uncharged(&marks, &known, &open_labels(&text), &done, observe);
    if observe {
        crate::checkout::shared_shift::reopened(site, &open_labels(&text))?;
    }
    if !added.is_empty() {
        crate::system::write::append(&reopened, &format!("{}\n", added.join("\n")))?;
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
    let Some(first) = open_labels(&crate::shift::punch_file::text(site))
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
        leave_out_pause(site)?;
        usage::mark(site, "", "resume", None, None, None)?;
    }
    fs::write(&reference, "")?;
    usage::set_active(site, Some(&first))
}

/// Leaves out of the shift what its conversations spent since the last reading, on the way to this
/// Start: they went on with other work while it was paused.
fn leave_out_pause(site: &Site) -> std::io::Result<()> {
    let before = usage::readings(site);
    for (host, transcript) in usage::conversations(site) {
        if let Some(adapter) = crate::host::host_adapter::for_host(&host) {
            adapter.read_usage(site, "", &transcript)?;
        }
    }
    usage::leave_out_since(site, &before)
}

/// Catch the marks up to the boxes: each newly closed item gets its tick, the item being worked
/// first; `transcripts` arm the shift when no mark exists yet.
///
/// # Errors
/// The reopened record could not be read or written.
pub fn sync(site: &Site, transcripts: &[&Path]) -> std::io::Result<()> {
    if !site.state().root().holds_folder()
        || !site.path("punch-list").is_some_and(|p| p.holds_file())
    {
        return Ok(());
    }
    if !site.path("armed").is_some_and(|a| a.holds_file()) || !records::receipts_enabled(site) {
        return Ok(());
    }
    if usage::mark_count(site) == 0 {
        mark_arm(site, transcripts)?;
    }
    charge(site)
}

/// Record every item that was ticked and has no mark yet. The item of an agent is its shift's.
fn charge(site: &Site) -> std::io::Result<()> {
    if site.parent_shift().is_some() {
        return Ok(());
    }
    let mut labels = uncharged_labels(site, true)?;
    stretches::note(site, &labels)?;
    if labels.is_empty() {
        return Ok(());
    }
    let owner = usage::active(site).unwrap_or_default();
    if !owner.is_empty() {
        owner_first(site, &owner, &mut labels);
    }
    // Items ticked in one step end at one moment: what recording them takes is nobody's work.
    let now = crate::system::clock::epoch_now();
    for label in labels {
        usage_tick(site, &label, now);
    }
    after_ticks(site);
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
        && stretches::taken_up(site, owner)
        && usage::mark(site, owner, "switch", None, None, None).is_ok()
    {
        session_row(site, owner, session_end(site, owner));
    }
}
