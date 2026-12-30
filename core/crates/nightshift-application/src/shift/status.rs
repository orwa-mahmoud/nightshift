//! The status report: a compact summary of a site's shift, then its facts one per line with a
//! stable label first, the resolved policy and the preflight gaps. Liveness, the last checkpoint
//! and a stall are separate lines. Nothing here writes the owner's pages.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::fmt::Write as _;
use std::path::Path;

use nightshift_domain::inbox;
use nightshift_domain::punch::{count_boxes, open_boxes_anywhere};
use nightshift_domain::shift_records::ShiftState;
use nightshift_domain::status::{
    building, deadline_remaining, entry_titles, open_title, opportunity_counts, parked_line,
    transitions,
};
use nightshift_domain::watch_reason;

use crate::checkout::work_target;
use crate::crew::agents;
use crate::crew::helpers;
use crate::crew::worker;
use crate::host::accounts;
use crate::installed::installs;
use crate::installed::plugin;
use crate::project::site::Site;
use crate::project::state_dir::{is_plain_file, is_plain_folder, version_text};
use crate::project::work_mode::WorkMode;
use crate::project::workspace::{choice, explained, in_use, Explained, WorkspaceError};
use crate::receipt::computer_use;
use crate::receipt::evidence::Lacking;
use crate::receipt::evidence_compare;
use crate::receipt::receipts;
use crate::record::said::{said, Said};
use crate::rules::policy_view::{settings, table_line};
use crate::rules::prefs;
use crate::rules::rules_check;
use crate::shift::closing;
use crate::shift::lease;
use crate::shift::punch_file;
use crate::shift::recovery;
use crate::shift::shift_history;
use crate::shift::shift_page::{parking_entries, EVIDENCE_MISSING, REVIEW_DISPOSITIONS};
use crate::shift::shift_records;
use crate::shift::watchman_start::{self, Watching};
use crate::system::clock::{epoch_now, seconds_since};
use crate::system::process;

/// The text of a plain file.
fn plain_text(path: Option<std::path::PathBuf>) -> Option<String> {
    path.filter(|p| is_plain_file(p))
        .and_then(|p| fs::read_to_string(p).ok())
}

fn line_of(path: Option<std::path::PathBuf>, n: usize) -> String {
    path.and_then(|p| fs::read_to_string(p).ok())
        .and_then(|t| t.lines().nth(n).map(|l| l.replace('\r', "")))
        .unwrap_or_default()
}

/// A labelled fact; an empty value reads `none`.
fn fact(out: &mut String, label: &str, value: &str) {
    let value = if value.is_empty() { "none" } else { value };
    put!(out, "{label} {value}\n");
}

/// The report for a project whose records folder cannot be told: what is wrong, and the way to put
/// it right.
#[must_use]
pub fn unusable(project: &Path, why: &WorkspaceError) -> String {
    let Explained { wrong, fix, .. } = explained(why);
    format!(
        "Nightshift Status\nNightshift: not usable at {}\n{}\n{}\n",
        project.display(),
        wrong.text,
        fix.text
    )
}

/// The records folder in use, when something chose it.
fn records_folder(out: &mut String, site: &Site) {
    if let Some(said) = choice(site.workspace()).ok().and_then(|c| in_use(&c)) {
        put!(out, "{}\n", said.text);
    }
}

/// The report for a workspace with no state folder.
#[must_use]
pub fn missing(workspace: &Path) -> String {
    format!(
        "Nightshift Status\nNightshift: missing at {}\n",
        workspace.display()
    )
}

/// The one-line summary of a shift: its state, open item and deadline.
fn shift_summary(site: &Site, run: &str) -> String {
    let r = site.for_shift(run);
    let state = crate::shift::shift_page::shift_state(&r);
    let title = open_title(
        &r.path("punch-list")
            .map_or_default(|p| punch_file::shown(&p)),
    );
    let deadline = deadline(&r).unwrap_or_else(|| "none (finite list)".to_owned());
    format!(
        "{state}, open item {}, deadline {deadline}",
        if title.is_empty() { "none" } else { &title }
    )
}

pub(crate) fn plain_or_read(path: Option<std::path::PathBuf>) -> String {
    path.and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default()
}

fn deadline(site: &Site) -> Option<String> {
    let at = crate::shift::deadline::in_force(site)?;
    deadline_remaining(&at.to_string(), epoch_now())
}

/// One fact per shift, when the workspace has more than one.
fn shift_lines(out: &mut String, site: &Site, all: &[String]) {
    if all.len() > 1 {
        for run in all {
            fact(out, &format!("shift {run}"), &shift_summary(site, run));
        }
    }
}

/// The report of a workspace with no shift, or with several and none named: what they share, and
/// the shifts.
#[must_use]
pub fn shifts_only(site: &Site) -> String {
    let all = site.planned_shifts();
    let mut out = format!(
        "Nightshift Status\nWorkspace:   {}\nShifts:      {}\n\nfacts\n",
        site.workspace().display(),
        all.len()
    );
    fact(&mut out, "schema", &version_text(site).unwrap_or_default());
    records_folder(&mut out, site);
    if work_target::work_mode(site).is_some() {
        work_place(&mut out, site);
    }
    shift_lines(&mut out, site, &all);
    let none = if all.is_empty() {
        "none yet (it gets its folder when a plan starts)"
    } else {
        "none named (name one with --shift for its facts)"
    };
    fact(&mut out, "shift", none);
    out
}

/// `findings=N open=N baseline=N checkpoint=N` from the findings ledger.
#[must_use]
pub fn evidence_counts(site: &Site) -> String {
    let (mut f, mut o, mut b, mut c) = (0, 0, 0, 0);
    if let Some(text) = plain_text(evidence_compare::ledger_path(site)) {
        for line in text.lines().filter(|l| !l.is_empty()) {
            f += 1;
            let has = |k: &str, v: &str| {
                line.contains(&format!("\"{k}\":\"{v}\""))
                    || line.contains(&format!("\"{k}\": \"{v}\""))
            };
            if has("domain", "baseline") {
                b += 1;
            } else if has("domain", "checkpoint") {
                c += 1;
            }
            if has("status", "open") {
                o += 1;
            }
        }
    }
    format!("findings={f} open={o} baseline={b} checkpoint={c}")
}

/// `worker alive but idle for N min — evidence` while an idle worker is on record.
#[must_use]
pub fn idle_sentence(site: &Site) -> Option<String> {
    idle_said(site).map(|said| said.text)
}

/// What `idle_sentence` says, with the words a page puts it in.
#[must_use]
pub fn idle_said(site: &Site) -> Option<Said> {
    let text = plain_text(site.path("idle-watch"))?;
    let field = |key: &str| {
        text.lines()
            .filter_map(|l| l.split_once('='))
            .filter(|(k, _)| *k == key)
            .map(|(_, v)| v.to_owned())
            .next_back()
            .unwrap_or_default()
    };
    if field("stuck") == "1" {
        return None;
    }
    let (since, evidence) = (field("since"), field("evidence"));
    if since.is_empty() || evidence.is_empty() {
        return None;
    }
    let alive = field("pids")
        .split_whitespace()
        .filter(|p| p.bytes().all(|b| b.is_ascii_digit()))
        .any(|p| process::pid_alive(p) == process::Alive::Yes);
    if !alive || !since.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mins = (epoch_now() - since.parse::<i64>().ok()?) / 60;
    (mins >= 0).then(|| {
        said!(
            "workerIdle",
            "worker alive but idle for {count} min — {evidence}",
            count = mins,
            evidence = evidence
        )
    })
}

/// The watchman's script, from its pid file or the process's own command line.
fn watchman_script(file: &Path, pid: &str) -> String {
    let script = crate::shift::control::pidfile(file).map_or_default(|[_, _, s, _]| s);
    if !script.is_empty() || pid.is_empty() {
        return script;
    }
    let args = crate::system::process::command_line(pid).unwrap_or_default();
    args.lines()
        .find_map(|l| {
            let words: Vec<&str> = l.split_whitespace().collect();
            words
                .iter()
                .enumerate()
                .find(|(i, t)| {
                    t.starts_with('/')
                        && (t.ends_with("watchman.sh")
                            || (t.ends_with("/ns") && words.get(i + 1) == Some(&"watchman")))
                })
                .map(|(_, t)| (*t).to_owned())
        })
        .unwrap_or_default()
}

/// The warning for a live watchman whose script was removed with its install.
#[must_use]
pub fn removed_install(site: &Site, file: &Path, pid: &str) -> Option<Said> {
    let script = watchman_script(file, pid);
    if script.is_empty() || Path::new(&script).is_named() {
        return None;
    }
    let version = crate::shift::control::pidfile(file)
        .map(|[_, _, _, v]| v)
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "unknown".to_owned());
    let mut host = shift_records::session_host(site);
    if !crate::host::hosts::known(&host) {
        crate::host::hosts::legacy_default().clone_into(&mut host);
    }
    let Some(current) = installs::current_in(&host, accounts::of_shift(site, &host).as_deref())
    else {
        return Some(said!(
            "watchmanFromRemovedNone",
            "watchman running from a removed install (version {version}); current install is none. Replace it: kill {pid}; {command}",
            version = version,
            pid = pid,
            command = installs::watchman_start_command(&host, site, None)
        ));
    };
    Some(said!(
        "watchmanFromRemoved",
        "watchman running from a removed install (version {version}); current install is {installed} ({path}). Replace it: kill {pid}; {command}",
        version = version,
        installed = plugin::version(&current, Some(&host)),
        path = current.display(),
        pid = pid,
        command = installs::watchman_start_command(&host, site, Some(&current))
    ))
}

/// The watch-reason fact: the code and what it means, noting a watchman no longer running.
fn watch_reason_fact(site: &Site, watching: bool) -> String {
    let file = site.path("watch-reason");
    if !file.as_ref().is_some_and(|f| f.holds_file()) {
        return "none".to_owned();
    }
    let code: String = line_of(file, 0)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if code.is_empty() {
        return "none".to_owned();
    }
    let note = if watching {
        ""
    } else {
        "; the watchman that recorded it is not running"
    };
    format!("{code} ({}{note})", watch_reason::label(&code))
}

/// The recovery-stuck warning, when the watchman recorded one.
#[must_use]
pub fn stuck_sentence(site: &Site) -> Option<String> {
    stuck_said(site).map(|said| said.text)
}

/// What `stuck_sentence` says, with the words a page puts it in.
#[must_use]
pub fn stuck_said(site: &Site) -> Option<Said> {
    let file = site.path("watch-reason");
    let code: String = line_of(file.clone(), 0)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if code != "recovery-stuck" {
        return None;
    }
    let why = recovery::refusal_said(&line_of(file, 1))?;
    Some(said!(
        "recoveryStuck",
        "unattended revival and watchman clock-out are stuck: {why}",
        why = why
    ))
}

/// The receipt folder when it is a folder and not a link.
fn receipts_folder(site: &Site) -> Option<std::path::PathBuf> {
    let dir = receipts::dir(site);
    is_plain_folder(&dir).then_some(dir)
}

/// The receipt files: plain files not starting with a dot.
fn receipt_files(dir: &Path) -> Vec<std::path::PathBuf> {
    fs::read_dir(dir).map_or_default(|e| {
        e.filter_map(Result::ok)
            .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
            .filter(|e| {
                e.file_type()
                    .is_ok_and(nightshift_domain::ports::files::Kind::is_file)
            })
            .map(|e| e.path())
            .collect()
    })
}

/// The receipt written last, by modification time, then by name with `x.md` before `x-…`.
#[must_use]
pub fn latest_receipt_path(dir: &Path) -> Option<String> {
    receipt_files(dir)
        .into_iter()
        .filter_map(|p| {
            let m = fs::written_at(&p)?;
            let shown = p.display().to_string();
            let key = shown
                .strip_suffix(".md")
                .map_or_else(|| shown.clone(), |s| format!("{s}-0.md"));
            Some((format!("{m:020}\t{key}\t{shown}"), shown))
        })
        .max_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()))
        .map(|(_, p)| p)
}

/// The labels of the ticked items whose receipt has no text the model wrote, in list order: the
/// receipt half of the closing check.
#[must_use]
pub fn missing_model_text_labels(site: &Site) -> Vec<String> {
    closing::ticked_missing(site)
        .into_iter()
        .filter(|(_, lacks)| lacks.iter().any(closing::Missing::is_receipt))
        .map(|(item, _)| item.label)
        .collect()
}

/// How many ticked items have a receipt with no text the model wrote.
#[must_use]
pub fn missing_model_text(site: &Site) -> usize {
    missing_model_text_labels(site).len()
}

/// How many artifact receipts the receipts folder holds; 0 when it is not a usable folder.
#[must_use]
pub fn receipt_count(site: &Site) -> usize {
    receipts_folder(site).map_or(0, |d| receipt_files(&d).len())
}

/// The plans waiting to start.
#[must_use]
pub fn plan_count(site: &Site) -> usize {
    crate::planning::plans::waiting(site).len()
}

/// The minutes between watchman checks, `NIGHTSHIFT_WATCH` first, as the rules state them.
fn watch_minutes_raw(site: &Site) -> String {
    rules_check::rule(
        site,
        "watchMinutes",
        crate::system::env::var("NIGHTSHIFT_WATCH").ok().as_deref(),
    )
}

/// `fresh`, `stale` or `absent`: the pulse within two watch intervals, older, or none.
#[must_use]
pub fn liveness(site: &Site) -> &'static str {
    let raw = watch_minutes_raw(site);
    let watch: i64 = if nightshift_domain::words::is_digits(&raw) {
        raw.parse().unwrap_or(0)
    } else {
        0
    };
    match shift_records::pulse_epoch(site) {
        Some(at) if seconds_since(at) < watch * 120 => "fresh",
        Some(_) => "stale",
        None => "absent",
    }
}

/// How many entries the tooling cache holds; `None` when there is no cache.
#[must_use]
pub fn tooling_items(site: &Site) -> Option<usize> {
    let cache = site.path("capabilities").filter(|p| is_plain_file(p))?;
    let items = fs::read_to_string(cache)
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|cache| cache.get("items").cloned());
    Some(match items {
        Some(serde_json::Value::Array(a)) => a.len(),
        Some(serde_json::Value::Object(o)) => o.len(),
        Some(serde_json::Value::String(s)) => s.chars().count(),
        _ => 0,
    })
}

/// The stall attempts the gate has counted; 0 without a usable record.
#[must_use]
pub fn stall_attempts(site: &Site) -> String {
    let stall = line_of(site.path("stall").filter(|p| is_plain_file(p)), 1);
    let stall: String = stall.chars().filter(|c| !c.is_whitespace()).collect();
    if nightshift_domain::words::is_digits(&stall) {
        stall
    } else {
        "0".to_owned()
    }
}

/// The full report of the site's shift.
#[must_use]
pub fn report(site: &Site) -> String {
    let all = site.planned_shifts();
    let punch = site.path("punch-list");
    let punch_text = punch.as_deref().map_or_default(punch_file::shown);
    let punch_there = punch.as_ref().is_some_and(|p| p.holds_file());
    let (open, ticked, stopped) = if punch_there {
        (
            count_boxes(&punch_text, ' '),
            count_boxes(&punch_text, 'x'),
            count_boxes(&punch_text, '-'),
        )
    } else {
        (0, 0, 0)
    };
    let armed = site.path("armed").is_some_and(|p| p.holds_file());
    let mut out = String::new();
    put!(
        out,
        "Nightshift Status\nWorkspace:   {}\n",
        site.workspace().display()
    );
    let lacking = shift_history::lacking_evidence(site);
    let stands = if armed {
        "armed"
    } else if !lacking.is_empty() {
        EVIDENCE_MISSING
    } else if shift_history::finished(site) {
        "finished"
    } else {
        "not armed"
    };
    put!(out, "Shift:       {stands}\n");
    if stopped > 0 {
        put!(
            out,
            "Items:       open={open} ticked={ticked} stopped={stopped}\n"
        );
    } else {
        put!(out, "Items:       open={open} ticked={ticked}\n");
    }
    if let Some(damage) = punch.as_deref().and_then(punch_file::unread) {
        put!(out, "Punch list:  cannot be read: {}\n", damage.why);
    }
    put!(out, "evidence:    {}\n", evidence_counts(site));
    for conversation in crate::planning::plan_room::conversations(site) {
        put!(
            out,
            "Plan room:   open, bound to conversation {conversation}\n"
        );
    }
    if crate::planning::plan_room::is_waiting(site) {
        out.push_str("Plan room:   open, waiting for its conversation\n");
    }
    put!(out, "liveness:    {}\n", liveness(site));
    if let Some(idle) = idle_sentence(site) {
        put!(out, "{idle}\n");
    }
    put!(out, "last activity: {}\n", last_activity(site));
    let checkpoint = worker::checkpoint_token(site);
    put!(out, "last checkpoint: {checkpoint}\n");
    put!(out, "stall attempts: {}\n\nfacts\n", stall_attempts(site));
    facts(&mut out, site, &all, (armed, &lacking), open, &punch_text);
    out
}

/// When the shift last showed a sign of life, as local time; `none` before any.
#[must_use]
pub fn last_activity(site: &Site) -> String {
    shift_records::pulse_epoch(site)
        .and_then(|at| {
            crate::system::clock::local_time(at, crate::system::clock::Precision::Second)
        })
        .unwrap_or_else(|| "none".to_owned())
}

/// Whether the shift is armed, and for one that is not, what its list and its evidence say it waits
/// for.
fn armed_fact(site: &Site, (armed, lacking): (bool, &[Lacking]), open: usize) -> &'static str {
    if armed {
        return "yes";
    }
    if open > 0 {
        return "no (the punch list is a to-do file, not a shift; Start begins one)";
    }
    match shift_history::state(site) {
        ShiftState::NotArmed if !lacking.is_empty() => "no (every item is done and evidence is missing; Start goes on with the shift to add it, or Stop ends it, then Archive files it as it is)",
        ShiftState::Stopped if !lacking.is_empty() => "no (every item is done and evidence is missing; Start goes on with the shift to add it, or Archive files it as it is)",
        ShiftState::NotArmed if shift_history::finished(site) => "no (every item is done and nobody ended the shift; Stop ends it, then Archive files it)",
        _ => "no",
    }
}

fn facts(
    out: &mut String,
    site: &Site,
    all: &[String],
    (armed, lacking): (bool, &[Lacking]),
    open: usize,
    punch_text: &str,
) {
    fact(out, "schema", &version_text(site).unwrap_or_default());
    records_folder(out, site);
    shift_lines(out, site, all);
    if all.len() > 1 {
        fact(out, "shift", &site.selected_shift().unwrap_or_default());
    }
    fact(out, "armed", armed_fact(site, (armed, lacking), open));
    for item in lacking {
        fact(
            out,
            "evidence missing",
            &format!("{} ({})", item.label, item.problems.join(", ")),
        );
    }
    fact(out, "open item", &open_title(punch_text));
    parked(out, site);
    staged(out, site, open);
    for snag in entry_titles(
        &site
            .path("snag-log")
            .map_or_default(|log| crate::record::snags::shown(&log)),
        3,
    ) {
        fact(out, "snag", &snag);
    }
    let map = plain_text(site.path("opportunity-map"));
    fact(out, "opportunities", &opportunity_counts(map.as_deref()));
    for (key, value) in building(map.as_deref().unwrap_or_default()) {
        fact(out, &format!("building {key}"), &value);
    }
    fact(
        out,
        "deadline",
        &deadline(site).unwrap_or_else(|| "none (finite list)".to_owned()),
    );
    shift_control(out, site);
    work(out, site);
    computer(out, site);
    receipt_facts(out, site);
    for line in transitions(&crate::shift::shift_log::text(site), 3) {
        fact(out, "transition", &line);
    }
    out.push_str("\nresolved policy\n");
    for setting in settings(site).0 {
        put!(out, "{}\n", table_line(site, &setting));
    }
    put!(
        out,
        "\npreflight gaps\n{}",
        crate::rules::preflight_needs::read(site, false)
    );
}

fn parked(out: &mut String, site: &Site) {
    let lot = parking_entries(site).or_else(|| site.path("parking-lot"));
    let text = plain_text(lot).unwrap_or_default();
    let lines: Vec<String> = inbox::read(&text)
        .open(REVIEW_DISPOSITIONS)
        .iter()
        .filter_map(|(_, first)| parked_line(&first.replace('\r', "")))
        .collect();
    fact(out, "parked", &lines.len().to_string());
    for line in lines {
        fact(out, "parked entry", &line);
    }
}

fn staged(out: &mut String, site: &Site, open: usize) {
    let orders = plain_or_read(site.path("work-orders"));
    let plans = plan_count(site);
    let counts = format!(
        "drafts={} orders={} plans={plans}",
        crate::planning::drafts::waiting(site).drafts,
        open_boxes_anywhere(&orders)
    );
    if open > 0 {
        fact(
            out,
            "staged",
            &format!("{counts} (informational while items are open)"),
        );
    } else {
        fact(out, "staged", &counts);
    }
}

/// Whether a stop-work order stands, with its reason.
fn stop_fact(site: &Site) -> String {
    if !site.path("stop").is_some_and(|p| p.holds_file()) {
        return "absent".to_owned();
    }
    let reason = line_of(site.path("stop").filter(|p| is_plain_file(p)), 0);
    if reason.is_empty() {
        "present".to_owned()
    } else {
        format!("present ({reason})")
    }
}

/// What to know of the shift's watchman: what is wrong with it, and that none keeps a shift that
/// wants one.
fn watchman_warnings(site: &Site, watching: Watching) -> Vec<String> {
    let uncovered = matches!(watching, Watching::Stale(_) | Watching::None);
    let penned = matches!(watching, Watching::Penned(..));
    let mut warnings = match watching {
        Watching::Removed(_, sentence)
        | Watching::Unseen(_, sentence)
        | Watching::Penned(_, sentence) => vec![sentence.text],
        _ => Vec::new(),
    };
    warnings.extend(stuck_sentence(site));
    if uncovered && watchman_start::wanted(site) {
        warnings.push(format!("the shift is armed with open items and nothing is watching it; a crash or usage limit will not be revived until a watchman is back. Run {}", watchman_start::command(site, None)));
    }
    if penned && watchman_start::wanted(site) {
        warnings.push(format!("a watchman started outside the sandbox takes its place and brings the shift back. Run this in a terminal of your own: {}", watchman_start::command(site, None)));
    }
    warnings
}

fn shift_control(out: &mut String, site: &Site) {
    fact(out, "stop", &stop_fact(site));
    let session = site.path("session").is_some_and(|p| p.holds_file());
    fact(out, "session", if session { "bound" } else { "none" });
    let held = lease::load(site).is_some();
    fact(
        out,
        "lease",
        if held { "held" } else { "absent or unowned" },
    );
    let watching = watchman_start::watching(site);
    let alive = matches!(
        watching,
        Watching::Alive(_) | Watching::Unseen(..) | Watching::Penned(..)
    );
    fact(out, "watch reason", &watch_reason_fact(site, alive));
    let state = match &watching {
        Watching::Alive(pid) => format!("alive (pid {pid})"),
        Watching::Unseen(pid, _) => format!("recorded, out of this command's sight (pid {pid})"),
        Watching::Penned(pid, _) => format!("inside the agent's sandbox (pid {pid})"),
        Watching::Removed(pid, _) => format!("running from a removed install (pid {pid})"),
        Watching::Stale(pid) => format!("stale (pid {pid})"),
        Watching::Unusable => "not a usable file".to_owned(),
        Watching::None => "none".to_owned(),
    };
    fact(out, "watchman", &state);
    for warning in watchman_warnings(site, watching) {
        fact(out, "watchman warning", &warning);
    }
}

/// Where the project's work is done: its mode, its target and the repositories it chose.
fn work_place(out: &mut String, site: &Site) -> Option<WorkMode> {
    let mode = work_target::work_mode(site);
    fact(out, "work mode", mode.map_or_default(WorkMode::as_str));
    let target = mode
        .and_then(|_| work_target::work_target(site).ok())
        .map_or_default(|p| p.display().to_string());
    fact(out, "work target", &target);
    if mode == Some(WorkMode::Workspace) {
        let chosen = match crate::checkout::repositories::selected(site) {
            Ok(all) => nightshift_domain::repositories::names(&all),
            Err(wrong) => format!("unusable: {}", wrong.join("; ")),
        };
        fact(out, "repositories", &chosen);
    }
    mode
}

fn work(out: &mut String, site: &Site) {
    let mode = work_place(out, site);
    let worktrees = crate::checkout::checkouts::recorded(site).unwrap_or_default();
    isolation(out, site, mode, &worktrees);
    let shift = site.selected_shift().unwrap_or_default();
    for line in crate::crew::resources::lines(site, &shift) {
        fact(out, "resources", &line);
    }
    for agent in agents::of(site, &shift) {
        fact(out, "agent", &agents::status_line(site, &agent));
        for line in crate::crew::integration::lines(site, &agent) {
            fact(out, "integration", &line);
        }
        for line in crate::crew::resources::lines(site, &agent) {
            fact(out, "resources", &line);
        }
        for line in crate::checkout::worktree_cleanup::lines(site, &agent) {
            fact(out, "worktree of", &line);
        }
    }
    match helpers::at_work(site) {
        Ok(noticed) => {
            for helper in noticed {
                fact(out, "helper", &helper.line());
            }
        }
        Err(why) => fact(out, "helper", &format!("not read: {why}")),
    }
    let untold = if computer_use::at_work(site) {
        computer_use::beside_coordinator(site).untold()
    } else {
        0
    };
    if untold > 0 {
        fact(
            out,
            "subagents",
            &format!("{untold} more at work inside the shift's sessions"),
        );
    }
}

/// What the shift uses of the computer, while it is at work and once a sample of it was taken.
fn computer(out: &mut String, site: &Site) {
    let Some(folder) = site
        .path(computer_use::RECORD)
        .filter(|_| computer_use::at_work(site))
    else {
        return;
    };
    match computer_use::kept(&folder) {
        Ok(kept) => {
            if let Some(newest) = kept.samples.last() {
                fact(out, "computer use", &computer_use::words(newest));
            }
        }
        Err(e) => fact(out, "computer use", &format!("could not be read: {e}")),
    }
}

/// How the shift's work is isolated: artifact, workspace worktrees, one worktree, or the preference.
fn isolation(
    out: &mut String,
    site: &Site,
    mode: Option<WorkMode>,
    worktrees: &[crate::checkout::checkouts::Checkout],
) {
    if mode == Some(WorkMode::Artifact) {
        fact(out, "isolation", "not-applicable (artifact mode)");
        return;
    }
    if mode == Some(WorkMode::Workspace) && !worktrees.is_empty() {
        let mut branches: Vec<&str> = worktrees
            .iter()
            .map(|c| c.worktree.branch.as_str())
            .collect();
        branches.dedup();
        fact(
            out,
            "isolation",
            &format!("worktrees, branch {}", branches.join(", ")),
        );
        for c in worktrees {
            let w = &c.worktree;
            fact(
                out,
                "worktree",
                &format!("{} {} branch {}", c.repository, w.path.display(), w.branch),
            );
        }
        return;
    }
    if work_target::shift_worktree_current(site).is_some() {
        let branch = worktrees.first().map_or("", |c| c.worktree.branch.as_str());
        fact(out, "isolation", &format!("worktree, branch {branch}"));
        return;
    }
    fact(out, "isolation", &prefs::pref(site, "shift", "isolation"));
}

fn receipt_facts(out: &mut String, site: &Site) {
    let folder = receipts_folder(site);
    let count = receipt_count(site);
    fact(out, "artifact receipts", &count.to_string());
    fact(
        out,
        "latest artifact receipt",
        &folder
            .as_deref()
            .and_then(latest_receipt_path)
            .unwrap_or_default(),
    );
    let mut unusable = false;
    if work_target::work_mode(site) == Some(WorkMode::Artifact) {
        let dir = receipts::dir(site);
        if dir.is_named() && folder.is_none() {
            unusable = true;
            fact(
                out,
                "receipts warning",
                "the artifact receipts path is not a usable directory",
            );
        }
    }
    if shift_records::receipts_enabled(site) {
        fact(out, "completion record", "per-item receipt");
        if !unusable {
            let missing = missing_model_text(site);
            if missing > 0 {
                fact(out, "receipts missing model text", &missing.to_string());
            }
        }
    } else {
        fact(
            out,
            "completion record",
            "none; the owner disabled receipts",
        );
    }
}
