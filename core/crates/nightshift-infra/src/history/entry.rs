//! The history entry of one filed folder, read from that folder's records and written into
//! `history-index.md`. A figure the records do not hold reads unavailable.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::history_entry::{self, Facts};
use nightshift_domain::layout::{
    HISTORY_INDEX_FILE, HISTORY_SUBJECTS_FOLDER, LEGACY_HISTORY_INDEX_FILE, SEGMENTS_FILE,
};
use nightshift_domain::policy::ShiftPolicy;
use nightshift_domain::punch::{self, ItemState};
use nightshift_domain::session_words::{dim_label, scale};
use nightshift_domain::shift_records::{self, punch_title};
use nightshift_domain::usage::{self, DIMENSIONS};

use crate::archive;
use crate::filed_shift;
use crate::git;
use crate::paths::shown;
use crate::record_files;
use crate::records;
use crate::site::Site;
use crate::state_dir::{is_plain_file, is_plain_folder};
use crate::work_target::Worktree;
use crate::write;

use super::history_table;

fn text(path: &Path) -> Option<String> {
    record_files::text(path).ok().flatten()
}

fn rel_to(root: &Path, dir: &Path) -> String {
    dir.strip_prefix(root)
        .map(|p| shown(p).replace('\\', "/"))
        .unwrap_or_else(|_| shown(dir))
}

fn is_filed_folder(table: &nightshift_domain::layout::LayoutTable, dir: &Path) -> bool {
    if !is_plain_folder(dir) {
        return false;
    }
    if dir
        .file_name()
        .is_some_and(|n| n == HISTORY_SUBJECTS_FOLDER)
    {
        return false;
    }
    is_plain_file(&dir.join(crate::shift_folder::CLAIM))
        || filed_shift::in_folder(table, dir, "punch-list").is_some_and(|p| is_plain_file(&p))
}

fn filed_folders(site: &Site, root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for dir in filed_shift::folders(root)? {
        if is_filed_folder(site.table(), &dir) {
            out.push(dir);
        }
    }
    Ok(out)
}

fn record(
    table: &nightshift_domain::layout::LayoutTable,
    dir: &Path,
    key: &str,
) -> Option<PathBuf> {
    filed_shift::in_folder(table, dir, key)
}

fn read_record(
    table: &nightshift_domain::layout::LayoutTable,
    dir: &Path,
    key: &str,
) -> Option<String> {
    record(table, dir, key).and_then(|p| text(&p))
}

fn first_line(path: &Path) -> Option<String> {
    records::first_line(path).filter(|l| !l.is_empty())
}

fn section<'a>(page: &'a str, heading: &str) -> Option<&'a str> {
    let start = page.find(heading)?;
    let rest = &page[start + heading.len()..];
    let end = rest.find("\n## ").unwrap_or(rest.len());
    Some(rest[..end].trim())
}

fn line_value<'a>(block: &'a str, key: &str) -> Option<&'a str> {
    let prefix = format!("- {key}: ");
    block.lines().find_map(|line| line.strip_prefix(&prefix))
}

fn morning_page(table: &nightshift_domain::layout::LayoutTable, dir: &Path) -> Option<String> {
    let receipts = record(table, dir, "receipts")?;
    let names = crate::receipts_index::morning_names(&receipts);
    names.last().and_then(|name| text(&receipts.join(name)))
}

fn goal_of(punch: &str) -> Option<String> {
    let mut lines = punch.lines();
    while let Some(line) = lines.next() {
        if let Some(rest) = line.strip_prefix("Goal:") {
            let rest = rest.trim();
            if !rest.is_empty() {
                return Some(rest.to_owned());
            }
        }
        if line.trim() == "## Goal" {
            return lines
                .map(str::trim)
                .find(|l| !l.is_empty() && !l.starts_with('#'))
                .map(str::to_owned);
        }
    }
    None
}

fn usage_from_morning(page: &str) -> Option<String> {
    let block = section(page, "## Time and tokens")?;
    let working = line_value(block, "Working");
    let mut tokens = Vec::new();
    for line in block.lines() {
        let cells: Vec<&str> = line
            .split('|')
            .map(str::trim)
            .filter(|c| !c.is_empty())
            .collect();
        if cells.len() == 2
            && DIMENSIONS
                .iter()
                .any(|d| dim_label(d) == cells[0] || *d == cells[0])
        {
            tokens.push(format!("{} {}", cells[0], cells[1]));
        }
    }
    match (working, tokens.is_empty()) {
        (Some(work), false) => Some(format!("working {work}; {}", tokens.join(", "))),
        (Some(work), true) => Some(format!("working {work}")),
        (None, false) => Some(tokens.join(", ")),
        (None, true) => None,
    }
}

fn usage_from_segments(
    dir: &Path,
    table: &nightshift_domain::layout::LayoutTable,
) -> Option<String> {
    let usage_dir = record(table, dir, "usage")?;
    let segments = text(&usage_dir.join(SEGMENTS_FILE))?;
    let fields = usage::total(&segments)?;
    let parts: Vec<String> = DIMENSIONS
        .iter()
        .filter_map(|dim| {
            usage::field(&fields, dim).map(|v| format!("{} {}", dim_label(dim), scale(v)))
        })
        .collect();
    (!parts.is_empty()).then(|| parts.join(", "))
}

fn duration_of(
    table: &nightshift_domain::layout::LayoutTable,
    dir: &Path,
    morning: Option<&str>,
) -> String {
    if let Some(page) = morning {
        if let Some(how) = section(page, "## How it ended") {
            if let (Some(start), Some(end)) = (line_value(how, "Started"), line_value(how, "Ended"))
            {
                return format!("{start} → {end}");
            }
        }
        if let Some(span) = section(page, "## Time and tokens").and_then(|b| line_value(b, "Span"))
        {
            return span.to_owned();
        }
    }
    let Some(log) = read_record(table, dir, "shift-log") else {
        return String::new();
    };
    let lines = shift_records::shift_log(&log);
    match (lines.first(), lines.last()) {
        (Some(first), Some(last)) => {
            let start = first.split(" · ").next().unwrap_or(first);
            let end = last.split(" · ").next().unwrap_or(last);
            format!("{start} → {end}")
        }
        _ => String::new(),
    }
}

fn ending_of(
    table: &nightshift_domain::layout::LayoutTable,
    dir: &Path,
    punch: Option<&str>,
    morning: Option<&str>,
    unfinished: bool,
) -> String {
    if record(table, dir, "stop").is_some_and(|p| is_plain_file(&p)) {
        return "stopped".to_owned();
    }
    if unfinished {
        return "stopped".to_owned();
    }
    if let Some(ending) = morning
        .and_then(|page| section(page, "## How it ended"))
        .and_then(|how| line_value(how, "Ending"))
    {
        return ending.to_owned();
    }
    if record(table, dir, "ended").is_some_and(|p| is_plain_file(&p)) {
        return "done".to_owned();
    }
    match punch {
        Some(text) if punch::count_boxes(text, ' ') > 0 || punch::count_boxes(text, '-') > 0 => {
            "stopped".to_owned()
        }
        Some(_) => "done".to_owned(),
        None => String::new(),
    }
}

fn commits_of(morning: Option<&str>, work: Option<&Path>, branch: &str, base: &str) -> String {
    if let Some(n) = morning
        .and_then(|page| section(page, "## How it ended"))
        .and_then(|how| line_value(how, "Commits"))
    {
        return n.to_owned();
    }
    let Some(work) = work.filter(|p| p.is_dir()) else {
        return String::new();
    };
    if branch.is_empty() || base.is_empty() {
        return String::new();
    }
    let count = git::said(work, &["rev-list", "--count", &format!("{base}..{branch}")]);
    let tip = git::said(work, &["rev-parse", "--short", branch]);
    match (count, tip) {
        (Some(count), Some(tip)) => format!("{count}, tip {tip}"),
        (Some(count), None) => count,
        (None, Some(tip)) => format!("tip {tip}"),
        (None, None) => String::new(),
    }
}

fn work_target_of(site: &Site, morning: Option<&str>) -> (String, String) {
    let target = morning
        .and_then(|page| section(page, "## How it ended"))
        .and_then(|how| line_value(how, "Work target"))
        .map(str::to_owned)
        .or_else(|| site.path("work-target").and_then(|p| first_line(&p)))
        .unwrap_or_default();
    let mode = site
        .path("work-mode")
        .and_then(|p| first_line(&p))
        .unwrap_or_default();
    (target, mode)
}

fn branch_of(table: &nightshift_domain::layout::LayoutTable, dir: &Path) -> (String, String) {
    if let Some(record) = record(table, dir, "shift-worktree") {
        if let Ok(Some(tree)) = Worktree::read(&record) {
            return (tree.branch, tree.base);
        }
    }
    let branch = record(table, dir, "shift-branch")
        .and_then(|p| first_line(&p))
        .unwrap_or_default();
    (branch, String::new())
}

fn claim_id(dir: &Path) -> Option<String> {
    first_line(&dir.join(crate::shift_folder::CLAIM))
}

fn earlier_of(
    site: &Site,
    root: &Path,
    folder: &str,
    shift_id: &str,
    folders: &[PathBuf],
) -> String {
    if shift_id.is_empty() || shift_id == "unknown" {
        return "none".to_owned();
    }
    let mut earlier = Vec::new();
    for dir in folders {
        let other = rel_to(root, dir);
        if other == folder {
            continue;
        }
        let id = claim_id(dir)
            .or_else(|| {
                record(site.table(), dir, "ended").and_then(|p| records::field(&p, "shiftId"))
            })
            .unwrap_or_default();
        if id == shift_id {
            earlier.push(other);
        }
    }
    if earlier.is_empty() {
        "none".to_owned()
    } else {
        earlier.join(", ")
    }
}

fn gaps(facts: &Facts, punch: Option<&str>, log: Option<&str>) -> String {
    let mut gaps = Vec::new();
    if punch.is_none() {
        gaps.push("no punch list");
    }
    if log.is_none() {
        gaps.push("no shift log");
    }
    if facts.shift_id.is_empty() {
        gaps.push("shift id unavailable");
    }
    if facts.usage.is_empty() {
        gaps.push("time and tokens unavailable");
    }
    if gaps.is_empty() {
        "none".to_owned()
    } else {
        gaps.join("; ")
    }
}

fn policy_id(policy: &ShiftPolicy) -> Option<String> {
    match policy {
        ShiftPolicy::Ok(snapshot) => Some(snapshot.shift_id.clone()),
        _ => None,
    }
}

fn verification_of(policy: &ShiftPolicy) -> String {
    let ShiftPolicy::Ok(snapshot) = policy else {
        return String::new();
    };
    let level = snapshot
        .document
        .get("verificationLevel")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    let profile = snapshot
        .document
        .get("shift")
        .and_then(|v| v.get("verificationProfile"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    match (profile.is_empty(), level.is_empty()) {
        (false, false) => format!("{profile} profile; verification {level}"),
        (false, true) => format!("{profile} profile"),
        (true, false) => format!("verification {level}"),
        (true, true) => String::new(),
    }
}

fn limits_of(policy: &ShiftPolicy) -> String {
    let ShiftPolicy::Ok(snapshot) = policy else {
        return String::new();
    };
    match snapshot
        .document
        .get("shift")
        .and_then(|v| v.get("hours"))
        .and_then(serde_json::Value::as_f64)
    {
        Some(hours) => format!("{hours} hours"),
        None => match snapshot.document.get("deadlineEpoch") {
            Some(serde_json::Value::Null) | None => "no clock (finite list)".to_owned(),
            Some(_) => String::new(),
        },
    }
}

fn facts_of(site: &Site, root: &Path, dir: &Path, folders: &[PathBuf]) -> Facts {
    let table = site.table();
    let folder = rel_to(root, dir);
    let punch = read_record(table, dir, "punch-list");
    let log = read_record(table, dir, "shift-log");
    let morning = morning_page(table, dir);
    let policy = ShiftPolicy::read(read_record(table, dir, "shift-policy").as_deref());
    let title = punch_title(punch.as_deref()).unwrap_or_default();
    let objective = punch
        .as_deref()
        .and_then(goal_of)
        .filter(|g| !g.is_empty())
        .unwrap_or_else(|| title.clone());
    let items = punch.as_deref().map(punch::items).unwrap_or_default();
    let ticked = items
        .iter()
        .filter(|i| i.state == ItemState::Ticked)
        .count();
    let open: Vec<String> = items
        .iter()
        .filter(|i| i.state != ItemState::Ticked)
        .map(|i| {
            if i.id.is_empty() {
                i.label.clone()
            } else {
                i.id.clone()
            }
        })
        .collect();
    let ended = record(table, dir, "ended");
    let shift_id = policy_id(&policy)
        .or_else(|| ended.as_ref().and_then(|p| records::field(p, "shiftId")))
        .or_else(|| claim_id(dir))
        .unwrap_or_default();
    let host = ended
        .as_ref()
        .and_then(|p| records::field(p, "host"))
        .or_else(|| {
            morning
                .as_deref()
                .and_then(|page| section(page, "## How it ended"))
                .and_then(|how| line_value(how, "Host"))
                .map(|h| h.split('·').next().unwrap_or(h).trim().to_owned())
        })
        .unwrap_or_default();
    let (work_target, work_mode) = work_target_of(site, morning.as_deref());
    let (branch, base) = branch_of(table, dir);
    let work = if work_target.is_empty() {
        None
    } else {
        Some(PathBuf::from(&work_target))
    };
    let unfinished = !open.is_empty();
    let usage = morning
        .as_deref()
        .and_then(usage_from_morning)
        .or_else(|| usage_from_segments(dir, table))
        .unwrap_or_default();
    let duration = duration_of(table, dir, morning.as_deref());
    let commits = commits_of(morning.as_deref(), work.as_deref(), &branch, &base);
    let outcome = if items.is_empty() {
        String::new()
    } else {
        format!("{ticked} of {} ticked", items.len())
    };
    let sources = record(table, dir, "receipts")
        .map(|p| format!("{}/", rel_to(root, &p)))
        .unwrap_or_else(|| format!("{folder}/"));
    let mut facts = Facts {
        folder: folder.clone(),
        title,
        version: String::new(),
        objective,
        contracts: if items.is_empty() {
            String::new()
        } else {
            items
                .iter()
                .map(|i| {
                    if i.id.is_empty() {
                        i.label.clone()
                    } else {
                        i.id.clone()
                    }
                })
                .collect::<Vec<_>>()
                .join(" ")
        },
        verification: verification_of(&policy),
        sources,
        limits: limits_of(&policy),
        host,
        shift_id: shift_id.clone(),
        work_target,
        work_mode,
        branch,
        base,
        outcome,
        evidence: format!("{folder}/"),
        commits,
        duration,
        usage,
        ending: ending_of(table, dir, punch.as_deref(), morning.as_deref(), unfinished),
        open_items: if punch.is_none() {
            String::new()
        } else if open.is_empty() {
            "none".to_owned()
        } else {
            open.join(", ")
        },
        earlier: earlier_of(site, root, &folder, &shift_id, folders),
        record_gaps: String::new(),
    };
    facts.record_gaps = gaps(&facts, punch.as_deref(), log.as_deref());
    facts
}

fn read_index(root: &Path) -> io::Result<String> {
    let current = root.join(HISTORY_INDEX_FILE);
    if is_plain_file(&current) {
        return fs::read_to_string(&current);
    }
    let legacy = root.join(LEGACY_HISTORY_INDEX_FILE);
    if is_plain_file(&legacy) {
        let text = fs::read_to_string(&legacy)?;
        if history_entry::is_legacy_index(&text) {
            return Ok(text);
        }
    }
    Ok(String::new())
}

fn adopt_legacy(root: &Path) -> io::Result<()> {
    let current = root.join(HISTORY_INDEX_FILE);
    if is_plain_file(&current) {
        return Ok(());
    }
    let legacy = root.join(LEGACY_HISTORY_INDEX_FILE);
    if !is_plain_file(&legacy) {
        return Ok(());
    }
    let text = fs::read_to_string(&legacy)?;
    if history_entry::is_legacy_index(&text) {
        fs::rename(&legacy, &current)?;
    }
    Ok(())
}

fn ensure_index(root: &Path) -> io::Result<String> {
    if !is_plain_folder(root) {
        fs::create_dir_all(root)?;
    }
    adopt_legacy(root)?;
    let mut text = read_index(root)?;
    if text.trim().is_empty() {
        text = history_entry::empty_index();
        write::replace(&root.join(HISTORY_INDEX_FILE), &text)?;
    } else if !is_plain_file(&root.join(HISTORY_INDEX_FILE)) {
        write::replace(&root.join(HISTORY_INDEX_FILE), &text)?;
    }
    Ok(text)
}

fn folder_matches(site: &Site, dir: &Path, run: &str, shift_id: &str) -> bool {
    if !shift_id.is_empty() && claim_id(dir).as_deref() == Some(shift_id) {
        return true;
    }
    if dir.file_name().is_some_and(|n| n == run) {
        return true;
    }
    filed_shift::live_name(site.table(), dir).is_ok_and(|name| name == run)
}

/// Write the history entry of the filed folder `dir`, unless one is already there. The table
/// at the top is brought up to date afterwards.
///
/// # Errors
/// The archive, its index or the folder's records cannot be read or written.
pub fn write_folder(site: &Site, dir: &Path) -> io::Result<bool> {
    let Some(root) = archive::root(site) else {
        return Err(io::Error::other(archive::root_outside(site)));
    };
    if !is_filed_folder(site.table(), dir) {
        return Ok(false);
    }
    let folders = filed_folders(site, &root)?;
    let folder = rel_to(&root, dir);
    let mut index = ensure_index(&root)?;
    if history_entry::covers(&index, &folder) {
        history_table(&root)?;
        return Ok(false);
    }
    let entry = history_entry::render(&facts_of(site, &root, dir, &folders));
    index = history_entry::append(&index, &folder, &entry);
    write::replace(&root.join(HISTORY_INDEX_FILE), &index)?;
    history_table(&root)?;
    Ok(true)
}

/// After a filing: write the entry of `run` when its live folder has gone. A paused shift,
/// still live, gets none.
///
/// # Errors
/// The archive or its index cannot be written.
pub fn after_filing(site: &Site, run: &str, shift_id: &str) -> io::Result<()> {
    let Some(rel) = nightshift_domain::layout::shift_dir(site.state(), run) else {
        return Ok(());
    };
    if is_plain_folder(&site.state().root().join(rel)) {
        return Ok(());
    }
    let Some(root) = archive::root(site) else {
        return Ok(());
    };
    for dir in filed_folders(site, &root)? {
        if folder_matches(site, &dir, run, shift_id) {
            write_folder(site, &dir)?;
        }
    }
    Ok(())
}

/// Give every filed folder that has no history entry one, and do nothing else. The folders
/// written are returned, relative to the records folder.
///
/// # Errors
/// The archive or its index cannot be read or written.
pub fn write_missing(site: &Site) -> io::Result<Vec<String>> {
    let Some(root) = archive::root(site) else {
        return Err(io::Error::other(archive::root_outside(site)));
    };
    let mut written = Vec::new();
    for dir in filed_folders(site, &root)? {
        if write_folder(site, &dir)? {
            written.push(rel_to(site.state().root(), &dir));
        }
    }
    Ok(written)
}

/// The folders of filed shifts that no history entry is about, relative to the records folder.
///
/// # Errors
/// The archive or its index cannot be read.
pub fn without_entry(site: &Site) -> io::Result<Vec<String>> {
    let Some(root) = archive::root(site) else {
        return Ok(Vec::new());
    };
    let index = read_index(&root).unwrap_or_default();
    let mut out = Vec::new();
    for dir in filed_folders(site, &root)? {
        let folder = rel_to(&root, &dir);
        if !history_entry::covers(&index, &folder) {
            out.push(rel_to(site.state().root(), &dir));
        }
    }
    Ok(out)
}
