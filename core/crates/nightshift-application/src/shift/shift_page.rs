//! A shift's overview page, `shifts/<shift>/README.md`: its state, times, branch, items with their
//! receipts, open decisions and links to its records. Also the parking-entries cache the page and
//! the decision readers share: every decision file as a parking-lot bullet.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use nightshift_domain::decision;
use nightshift_domain::inbox;
use nightshift_domain::record;
use nightshift_domain::session_words::duration;
use nightshift_domain::shift_history::History;
use nightshift_domain::shift_records::ShiftState;

use crate::checkout::work_target::Worktree;
use crate::project::paths::relative;
use crate::project::site::Site;
use crate::project::state_dir::{is_plain_file, is_plain_folder};
use crate::receipt::receipt_files::{cell, private_evidence};
use crate::record::record_files::shown;
use crate::record::records;
use crate::record::shared_text::kept;
use crate::shift::shift_history;
use crate::system::clock::{local_time, Precision};
use crate::system::write;

/// The dispositions that close a review entry.
pub const REVIEW_DISPOSITIONS: &str = "fixed|ignored|answered|rejected-because|accepted-tradeoff";

/// Whether `a` was changed after `b`; false when either is missing, as `test -nt` reads it.
fn newer(a: &Path, b: &Path) -> bool {
    match (
        crate::system::fs::modified(a),
        crate::system::fs::modified(b),
    ) {
        (Some(x), Some(y)) => x > y,
        (Some(_), None) => true,
        _ => false,
    }
}

fn md_files(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(dir).map_or_default(|e| {
        e.filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| {
                p.extension().is_some_and(|x| x == "md")
                    && !p
                        .file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with('.'))
                    && is_plain_file(p)
            })
            .collect()
    });
    out.sort();
    out
}

fn dir_fresh(dir: Option<&Path>, cache: &Path) -> bool {
    let Some(dir) = dir.filter(|d| is_plain_folder(d)) else {
        return true;
    };
    newer(cache, dir) && md_files(dir).iter().all(|f| newer(cache, f))
}

/// Every decision file in `dir` as a bullet of the page in the folder `to`, its links repointed.
fn bullets(site: &Site, dir: &Path, to: &Path) -> String {
    let mut files: Vec<(String, PathBuf)> = md_files(dir)
        .into_iter()
        .map(|f| {
            let text = shown(&f);
            (record::get(&text, "created").replace('\t', " "), f)
        })
        .collect();
    files.sort_by(|a, b| {
        a.0.cmp(&b.0).then_with(|| {
            a.1.as_os_str()
                .as_encoded_bytes()
                .cmp(b.1.as_os_str().as_encoded_bytes())
        })
    });
    let mut out = String::new();
    for (_, f) in files {
        let text = shown(&f);
        if decision::is_notice(&text) {
            continue;
        }
        out.push_str(&crate::record::trail::moved(
            site,
            &decision::bullet(&text),
            dir,
            to,
        ));
        out.push('\n');
    }
    out
}

/// The file that holds the shift's parking-lot entries: the parking lot itself when no decision
/// files exist, else a cache of every decision file as a bullet, rebuilt when a file is newer.
#[must_use]
pub fn parking_entries(site: &Site) -> Option<PathBuf> {
    let lot = site.path("parking-lot")?;
    let parked = site.path("parked").filter(|d| is_plain_folder(d));
    let project = site
        .path("project-decisions")
        .filter(|d| is_plain_folder(d));
    if parked.is_none() && project.is_none() {
        return Some(lot);
    }
    let Some(cache) = site.path("parking-entries").filter(|c| !c.is_link()) else {
        return Some(lot);
    };
    let fresh = newer(&cache, &lot)
        && is_plain_file(&cache)
        && dir_fresh(parked.as_deref(), &cache)
        && dir_fresh(project.as_deref(), &cache);
    if !fresh {
        let folder = cache.parent().unwrap_or(&cache);
        let mut text = "# Decisions\n\n---\n\n".to_owned();
        for dir in [parked.as_deref(), project.as_deref()]
            .into_iter()
            .flatten()
        {
            text.push_str(&bullets(site, dir, folder));
        }
        if is_plain_file(&lot) {
            let lot_text = fs::read_to_string(&lot).unwrap_or_default();
            let filed = crate::record::decision_pages::filed(&lot_text);
            let from = lot.parent().unwrap_or(&lot);
            text.push_str(&crate::record::trail::moved(site, &filed, from, folder));
        }
        let written = cache
            .parent()
            .is_some_and(|p| fs::create_dir_all(p).is_ok())
            && write::replace(&cache, &text).is_ok();
        if !written && !is_plain_file(&cache) {
            return Some(lot);
        }
    }
    Some(cache)
}

/// How a finished shift that lacks evidence its owner asked for stands.
pub const EVIDENCE_MISSING: &str = "finished, evidence missing";

/// The shift's state as its markers and its items say it: one whose items are all done says so,
/// also when nobody ended it, and that evidence is missing when it is.
#[must_use]
pub fn shift_state(site: &Site) -> &'static str {
    if !shift_history::lacking_evidence(site).is_empty() {
        return EVIDENCE_MISSING;
    }
    let finished = shift_history::finished(site);
    match shift_history::state(site) {
        ShiftState::Ended => "ended",
        ShiftState::Armed => "armed",
        ShiftState::Stopped if finished => "finished (stopped)",
        ShiftState::Stopped => "stopped",
        ShiftState::NotArmed if finished => "finished (nobody ended it)",
        ShiftState::NotArmed => "not armed",
    }
}

fn escape(s: &str) -> String {
    s.replace('|', "\\|")
}

/// Write the selected shift's overview page. Nothing is written for an agent or a shift with
/// no folder of its own.
///
/// # Errors
/// The page could not be written.
pub fn write_page(site: &Site) -> std::io::Result<()> {
    let Some(run) = site.selected_shift() else {
        return Ok(());
    };
    if site.layout().agent_field(&run, "parent").is_some() {
        return Ok(());
    }
    let ns = site.state().root().to_path_buf();
    let Some(run_rel) = nightshift_domain::layout::shift_dir(site.state(), &run) else {
        return Ok(());
    };
    if !is_plain_folder(&ns.join(&run_rel)) {
        return Ok(());
    }
    let Some(page) = site
        .path("shift-page")
        .filter(|p| p.starts_with(ns.join(&run_rel)))
    else {
        return Ok(());
    };
    let from = page.parent().map_or_default(Path::to_path_buf);
    if !is_plain_folder(&from) || page.is_link() || (page.is_there() && !page.holds_file()) {
        return Ok(());
    }
    let text = page_text(site, &run, &from);
    write::replace(&page, &kept(site, &page, &text))?;
    // An item somebody finished while the page was made is on it all the same, and each item leads to
    // the receipt it has by now.
    site.path("punch-list")
        .filter(|list| is_plain_file(list))
        .map_or(Ok(()), |list| crate::shift::punch_file::link(&list))
}

fn page_text(site: &Site, run: &str, from: &Path) -> String {
    let history = shift_history::read(site);
    let started = history
        .started
        .and_then(|e| local_time(e, Precision::Minute));
    let ended = site
        .path("ended")
        .and_then(|e| records::field(&e, "endedAt"))
        .map(|v| v.trim_end_matches('\r').to_owned())
        .filter(|v| nightshift_domain::words::is_digits(v))
        .and_then(|v| local_time(v.parse().ok()?, Precision::Minute));
    let branch = site
        .path("shift-branch")
        .filter(|b| b.holds_file())
        .and_then(|b| fs::read_to_string(b).ok())
        .map(|t| {
            t.split('\n')
                .next()
                .unwrap_or("")
                .trim_end_matches('\r')
                .to_owned()
        })
        .filter(|b| !b.is_empty())
        .or_else(|| {
            crate::checkout::checkouts::records(site)
                .first()
                .and_then(|(_, record)| Worktree::read(record).ok()?)
                .map(|w| w.branch.replace('\r', ""))
                .filter(|b| !b.is_empty())
        });
    let punch = site.path("punch-list").filter(|p| p.holds_file());
    let punch_text = punch
        .as_ref()
        .map_or_default(|p| crate::shift::punch_file::shown(p));
    let shift = if punch.is_some() {
        nightshift_domain::punch::shift_name(&punch_text)
    } else {
        String::new()
    };
    let name = if shift.is_empty() {
        run.to_owned()
    } else {
        shift.clone()
    };
    let receipts = crate::receipt::receipts::dir(site);
    let from_s = from.display().to_string();
    let (rel, morning) = if receipts.holds_folder() {
        let r = relative(&from_s, &receipts.join("x").display().to_string());
        let r = format!("{}/", r.rsplit_once('/').map_or("", |(head, _)| head));
        (
            Some(r),
            crate::receipt::receipts_index::morning_names(&receipts).pop(),
        )
    } else {
        (None, None)
    };
    let mut out = format!("# {name}\n\n- State: {}\n", shift_state(site));
    for (label, value) in [
        ("Started", &started),
        ("Ended", &ended),
        ("Branch", &branch),
    ] {
        if let Some(v) = value {
            put!(out, "- {label}: {v}\n");
        }
    }
    out.push_str(&worked_line(&history));
    if let Some(list) = &punch {
        let own = crate::shift::punch_file::overview(list).unwrap_or_else(|e| {
            eprintln!("ns: {} was not read: {e}", list.display());
            None
        });
        out.push_str(&own.map_or_else(
            || items_section(site, &punch_text, rel.as_deref(), &receipts),
            |own| own.count + &own.items,
        ));
    }
    out.push_str(&pauses_section(&history));
    out.push_str(&open_decisions(site, from));
    let records = record_links(site, from, &receipts, morning.as_deref(), &shift);
    if !records.is_empty() {
        out.push_str("\n## Records\n\n");
        out.push_str(&records.join("\n"));
        out.push('\n');
    }
    out
}

/// How long the shift took and how much of that it was paused, once it has been.
fn worked_line(history: &History) -> String {
    let Some((elapsed, paused)) = history.seconds(crate::system::clock::epoch_now()) else {
        return String::new();
    };
    if history.pauses.is_empty() || !history.is_measured() {
        return String::new();
    }
    let words = |s: i64| duration(&s.to_string());
    format!(
        "- Elapsed: {}, {} of it paused\n",
        words(elapsed),
        words(paused)
    )
}

/// When the shift left its work, why, and when it went on.
fn pauses_section(history: &History) -> String {
    if history.pauses.is_empty() {
        return String::new();
    }
    let at = |e: i64| local_time(e, Precision::Minute).unwrap_or_else(|| e.to_string());
    let mut out = String::from("\n## Pauses\n\n| Paused | Resumed | Why |\n| --- | --- | --- |\n");
    for p in &history.pauses {
        let why = match &p.said {
            Some(said) => format!("{}: {said}", p.why.words()),
            None => p.why.words().to_owned(),
        };
        put!(
            out,
            "| {} | {} | {} |\n",
            at(p.from),
            p.to.map_or_else(|| "not yet".to_owned(), at),
            escape(&why)
        );
    }
    out
}

fn items_section(site: &Site, punch_text: &str, rel: Option<&str>, receipts: &Path) -> String {
    let mut out = String::new();
    let items = nightshift_domain::punch::items(punch_text);
    let records = nightshift_domain::shift_records::items(Some(punch_text));
    let done = items
        .iter()
        .filter(|i| i.state.as_str() == "ticked")
        .count();
    put!(out, "- Items: {done} done, {} total\n", items.len());
    let private = private_evidence(site, receipts);
    let rows: Vec<String> = items
        .iter()
        .enumerate()
        .map(|(at, it)| {
            let id = (!it.id.is_empty()).then_some(it.id.as_str());
            let base = crate::receipt::receipts::base(site, &it.label, id);
            let cellv = match rel {
                Some(r) if !base.is_empty() && receipts.join(format!("{base}.md")).holds_file() => {
                    cell(receipts, &format!("{base}.md"), &private).replace("./", r)
                }
                _ => String::new(),
            };
            let state = records
                .get(at)
                .map_or(it.state.as_str(), |record| record.home_state("ticked"));
            format!(
                "| {} | {} | {} |",
                escape(&it.label),
                escape(state),
                escape(&cellv)
            )
        })
        .collect();
    if !rows.is_empty() {
        out.push_str("\n## Items\n\n| Item | State | Receipt |\n| --- | --- | --- |\n");
        out.push_str(&rows.join("\n"));
        out.push('\n');
    }
    out
}

/// The decisions still open, their links working from the page's folder `page`.
fn open_decisions(site: &Site, page: &Path) -> String {
    let mut out = String::new();
    if let Some(entries) = parking_entries(site).filter(|e| is_plain_file(e)) {
        let text = fs::read_to_string(&entries)
            .unwrap_or_default()
            .replace('\r', "");
        let folder = entries.parent().unwrap_or(&entries);
        let text = crate::record::trail::moved(site, &text, folder, page);
        let open: Vec<String> = inbox::read(&text)
            .open(REVIEW_DISPOSITIONS)
            .into_iter()
            .map(|(_, l)| l)
            .collect();
        if !open.is_empty() {
            out.push_str("\n## Open decisions\n\n");
            out.push_str(&open.join("\n"));
            out.push('\n');
        }
    }
    out
}

fn record_links(
    site: &Site,
    from: &Path,
    receipts: &Path,
    morning: Option<&str>,
    shift: &str,
) -> Vec<String> {
    let plan = site
        .path("shift-plan-record")
        .filter(|p| p.holds_file())
        .or_else(|| {
            nightshift_domain::naming::keys(shift)
                .iter()
                .filter_map(|key| crate::planning::plan_record::staged_file(site, key))
                .find(|p| p.holds_file())
        });
    let wanted = [
        (Some(receipts.join("README.md")), "Receipts"),
        (site.path("parking-lot"), "Parking lot"),
        // An empty one has nothing to read, and is dropped when the shift is filed.
        (
            site.path("snag-log")
                .filter(|p| !crate::record::snags::is_empty(p)),
            "Snag log",
        ),
        (morning.map(|m| receipts.join(m)), "Morning page"),
        (plan, "Plan record"),
    ];
    let from = from.display().to_string();
    wanted
        .into_iter()
        .filter_map(|(path, label)| {
            let path = path.filter(|p| p.holds_file())?;
            Some(format!(
                "- [{label}]({})",
                relative(&from, &path.display().to_string())
            ))
        })
        .collect()
}
