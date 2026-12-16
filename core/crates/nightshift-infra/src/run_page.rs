//! A run's overview page, `runs/<run>/README.md`: its state, times, branch, items with their
//! receipts, open decisions and links to its records. Also the parking-entries cache the page and
//! the decision readers share: every decision file as a parking-lot bullet.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use nightshift_domain::decision;
use nightshift_domain::inbox;
use nightshift_domain::record;

use crate::clock::{local_time, Precision};
use crate::paths::relative;
use crate::receipt_files::cell;
use crate::records;
use crate::site::Site;
use crate::state_dir::{is_plain_file, is_plain_folder};
use crate::write;

/// The dispositions that close a review entry.
pub const REVIEW_DISPOSITIONS: &str = "fixed|ignored|answered|rejected-because|accepted-tradeoff";

fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

fn modified(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// Whether `a` was changed after `b`; false when either is missing, as `test -nt` reads it.
fn newer(a: &Path, b: &Path) -> bool {
    match (modified(a), modified(b)) {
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

fn bullets(dir: &Path) -> String {
    let mut files: Vec<(String, PathBuf)> = md_files(dir)
        .into_iter()
        .map(|f| {
            let text = fs::read_to_string(&f).unwrap_or_default();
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
        let text = fs::read_to_string(&f).unwrap_or_default();
        if decision::is_notice(&text) {
            continue;
        }
        out.push_str(&decision::bullet(&text));
        out.push('\n');
    }
    out
}

/// The file that holds the run's parking-lot entries: the parking lot itself when no decision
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
    let Some(cache) = site.path("parking-entries").filter(|c| !is_link(c)) else {
        return Some(lot);
    };
    let fresh = newer(&cache, &lot)
        && is_plain_file(&cache)
        && dir_fresh(parked.as_deref(), &cache)
        && dir_fresh(project.as_deref(), &cache);
    if !fresh {
        let mut text = "# Decisions\n\n---\n\n".to_owned();
        for dir in [parked.as_deref(), project.as_deref()]
            .into_iter()
            .flatten()
        {
            text.push_str(&bullets(dir));
        }
        if is_plain_file(&lot) {
            let lot_text = fs::read_to_string(&lot).unwrap_or_default();
            text.push_str(&crate::decision_pages::filed(&lot_text));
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

/// The run's state as its markers say it.
#[must_use]
pub fn run_state(site: &Site) -> &'static str {
    let plain = |key: &str| site.path(key).is_some_and(|p| is_plain_file(&p));
    if plain("stop") {
        "stopped"
    } else if plain("ended") {
        "ended"
    } else if site.path("armed").is_some_and(|p| p.is_file()) {
        "armed"
    } else {
        "not armed"
    }
}

fn first_mark(site: &Site) -> Option<i64> {
    let marks =
        fs::read_to_string(crate::usage::dir(site)?.join(nightshift_domain::layout::MARKS_FILE))
            .ok()?;
    marks.split_terminator('\n').find_map(|line| {
        let epoch = line.split(['\t', '\r']).next().unwrap_or("");
        (!epoch.is_empty() && epoch.bytes().all(|b| b.is_ascii_digit()))
            .then(|| epoch.parse().ok())
            .flatten()
    })
}

fn policy_epoch(site: &Site) -> Option<i64> {
    let text = fs::read_to_string(site.path("shift-policy")?).ok()?;
    let at = text.find("\"createdAt\"")?;
    let rest = text[at + 11..]
        .trim_start_matches([' ', '\t'])
        .strip_prefix(':')?
        .trim_start_matches([' ', '\t'])
        .strip_prefix('"')?;
    let stamp = &rest[..rest.find('"')?];
    chrono::NaiveDateTime::parse_from_str(stamp, "%Y-%m-%dT%H:%M:%SZ")
        .ok()
        .map(|t| t.and_utc().timestamp())
}

fn escape(s: &str) -> String {
    s.replace('|', "\\|")
}

/// Write the selected run's overview page. Nothing is written for a helper's run or a run with
/// no folder of its own.
///
/// # Errors
/// The page could not be written.
pub fn write_page(site: &Site) -> std::io::Result<()> {
    let Some(run) = site.selected_run() else {
        return Ok(());
    };
    if site.layout().helper_field(&run, "parent").is_some() {
        return Ok(());
    }
    let ns = site.state().root().to_path_buf();
    let Some(run_rel) = nightshift_domain::layout::run_dir(site.state(), &run) else {
        return Ok(());
    };
    if !is_plain_folder(&ns.join(&run_rel)) {
        return Ok(());
    }
    let Some(page) = site
        .path("run-page")
        .filter(|p| p.starts_with(ns.join(&run_rel)))
    else {
        return Ok(());
    };
    let from = page.parent().map_or_default(Path::to_path_buf);
    if !is_plain_folder(&from) || is_link(&page) || (page.exists() && !page.is_file()) {
        return Ok(());
    }
    let text = page_text(site, &run, &from);
    write::replace(&page, &text)
}

fn page_text(site: &Site, run: &str, from: &Path) -> String {
    let started = first_mark(site)
        .or_else(|| policy_epoch(site))
        .and_then(|e| local_time(e, Precision::Minute));
    let ended = site
        .path("ended")
        .and_then(|e| records::field(&e, "endedAt"))
        .map(|v| v.trim_end_matches('\r').to_owned())
        .filter(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|v| local_time(v.parse().ok()?, Precision::Minute));
    let branch = site
        .path("run-branch")
        .filter(|b| b.is_file())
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
            site.path("shift-worktree")
                .and_then(|f| records::field(&f, "branch"))
                .map(|b| b.replace('\r', ""))
                .filter(|b| !b.is_empty())
        });
    let punch = site.path("punch-list").filter(|p| p.is_file());
    let punch_text = punch
        .as_ref()
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default();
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
    let receipts = crate::receipts::dir(site);
    let from_s = from.display().to_string();
    let (rel, morning) = if receipts.is_dir() {
        let r = relative(&from_s, &receipts.join("x").display().to_string());
        let r = format!("{}/", r.rsplit_once('/').map_or("", |(head, _)| head));
        (
            Some(r),
            crate::receipts_index::morning_names(&receipts).pop(),
        )
    } else {
        (None, None)
    };
    let mut out = format!("# {name}\n\n- State: {}\n", run_state(site));
    for (label, value) in [
        ("Started", &started),
        ("Ended", &ended),
        ("Branch", &branch),
    ] {
        if let Some(v) = value {
            put!(out, "- {label}: {v}\n");
        }
    }
    if punch.is_some() {
        out.push_str(&items_section(site, &punch_text, rel.as_deref(), &receipts));
    }
    out.push_str(&open_decisions(site));
    let records = record_links(site, from, &receipts, morning.as_deref(), &shift);
    if !records.is_empty() {
        out.push_str("\n## Records\n\n");
        out.push_str(&records.join("\n"));
        out.push('\n');
    }
    out
}

fn items_section(site: &Site, punch_text: &str, rel: Option<&str>, receipts: &Path) -> String {
    let mut out = String::new();
    let items = nightshift_domain::punch::items(punch_text);
    let done = items
        .iter()
        .filter(|i| i.state.as_str() == "ticked")
        .count();
    put!(out, "- Items: {done} done, {} total\n", items.len());
    let rows: Vec<String> = items
        .iter()
        .map(|it| {
            let id = (!it.id.is_empty()).then_some(it.id.as_str());
            let base = crate::receipts::base(site, &it.label, id);
            let cellv = match rel {
                Some(r) if !base.is_empty() && receipts.join(format!("{base}.md")).is_file() => {
                    cell(receipts, &format!("{base}.md")).replace("./", r)
                }
                _ => String::new(),
            };
            format!(
                "| {} | {} | {} |",
                escape(&it.label),
                escape(it.state.as_str()),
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

fn open_decisions(site: &Site) -> String {
    let mut out = String::new();
    if let Some(entries) = parking_entries(site).filter(|e| is_plain_file(e)) {
        let text = fs::read_to_string(entries)
            .unwrap_or_default()
            .replace('\r', "");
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
        .path("run-plan-record")
        .filter(|p| p.is_file())
        .or_else(|| {
            let key = nightshift_domain::naming::slug(shift);
            (!shift.is_empty() && !key.is_empty())
                .then(|| {
                    site.path("plan-records")
                        .map(|d| d.join(format!("{key}.md")))
                })
                .flatten()
        });
    let wanted = [
        (Some(receipts.join("README.md")), "Receipts"),
        (site.path("parking-lot"), "Parking lot"),
        // An empty one has nothing to read, and is dropped when the run is filed.
        (
            site.path("snag-log")
                .filter(|p| !crate::archive_files::page_stub(p)),
            "Snag log",
        ),
        (morning.map(|m| receipts.join(m)), "Morning page"),
        (plan, "Plan record"),
    ];
    let from = from.display().to_string();
    wanted
        .into_iter()
        .filter_map(|(path, label)| {
            let path = path.filter(|p| p.is_file())?;
            Some(format!(
                "- [{label}]({})",
                relative(&from, &path.display().to_string())
            ))
        })
        .collect()
}
