//! The records of a shift filed one part at a time: its receipts, its own files, what was set aside and its list.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use crate::filing::archive;
use crate::filing::archive_files as files;
use crate::filing::archive_filing::{Fatal, Filing, Leaves};
use crate::project::site::Site;
use crate::project::state_dir::{is_plain_file, is_plain_folder};
use crate::receipt::computer_use;
use crate::receipt::receipts_index;
use crate::record::decision_pages;
use nightshift_domain::punch::count_boxes;

use super::target::{filed, pages_under, rel, Target};
use super::{exists_or_link, fail, VERB};

/// File the live receipts: an open item's stays; a closed one goes with its evidence.
pub(super) fn file_receipts(f: &mut Filing, open: &[String]) -> Result<(), Fatal> {
    if !f.src.holds_folder() {
        return Ok(());
    }
    let mut list: Vec<PathBuf> = fs::read_dir(&f.src)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|e| {
            e.file_type()
                .is_ok_and(nightshift_domain::ports::files::Kind::is_file)
        })
        .map(|e| e.path())
        .collect();
    list.sort();
    for receipt in list {
        let base = receipt
            .file_name()
            .map_or_default(|n| n.to_string_lossy().into_owned());
        if base.starts_with('.') || base == "README.md" || open.contains(&base) {
            continue;
        }
        f.file_receipt(&receipt)?;
    }
    Ok(())
}

/// The shift's own records follow it once it has ended: its usage readings, what it used of the
/// computer, its findings, its policy, its log.
pub(super) fn file_own(
    site: &Site,
    f: &mut Filing,
    t: &Target,
    lines: &mut Vec<String>,
) -> Result<(), Fatal> {
    for key in ["usage", "evidence", computer_use::RECORD] {
        if let Some(record) = site.path(key).filter(|folder| is_plain_folder(folder)) {
            let name = record
                .file_name()
                .map_or_default(|n| n.to_string_lossy().into_owned());
            f.file_folder(&record, &t.group.join(filed(site, key)), &name)?;
        }
    }
    let policy_rel = filed(site, "shift-policy");
    if let Some(policy) = site.path("shift-policy").filter(|p| is_plain_file(p)) {
        if !t.policy_id.is_empty() && t.policy_id == t.shift_id {
            let dir = Path::new(&policy_rel)
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .map_or_else(|| t.group.clone(), |p| t.group.join(p));
            if f.file_one(&policy, &dir, Leaves::Own)? {
                lines.push(format!(
                    "{VERB}: filed the shift policy as {}/{policy_rel}",
                    t.group.display()
                ));
            }
        }
    }
    match files::journal(site, &t.group) {
        Ok(Some(p)) => lines.push(format!("{VERB}: filed the shift log as {}", p.display())),
        Ok(None) => {}
        Err(_) => {
            let journal = rel(site, "shift-log");
            let name = journal.rsplit('/').next().unwrap_or(&journal).to_owned();
            f.kept
                .push(format!("{name} (the shift log could not be filed)"));
        }
    }
    Ok(())
}

/// Each `usage-<id>/` folder the Start preflight set aside in the shift's folder, with the id of
/// the shift it is of.
fn set_aside(site: &Site) -> Vec<(PathBuf, String)> {
    let prefix = site.state().root().join(rel(site, "usage-shift"));
    let (Some(parent), Some(stem)) = (prefix.parent(), prefix.file_name()) else {
        return Vec::new();
    };
    let stem = stem.to_string_lossy().into_owned();
    let mut found: Vec<(PathBuf, String)> = fs::read_dir(parent)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| is_plain_folder(p))
        .filter_map(|p| {
            let id = p
                .file_name()?
                .to_string_lossy()
                .strip_prefix(&stem)?
                .to_owned();
            (!id.is_empty()).then_some((p, id))
        })
        .collect();
    found.sort();
    found
}

/// The place for the usage folder of the shift `id` in the folder that shift claimed, when it has
/// none there.
fn usage_of(site: &Site, id: &str) -> Option<PathBuf> {
    archive::folder_of(site, id)
        .map(|owner| owner.join(filed(site, "usage")))
        .filter(|there| !exists_or_link(there))
}

/// The set-aside usage of another filed shift goes to that shift's folder before the whole folder
/// moves; any other stays with the folder.
pub(super) fn file_set_aside(site: &Site) {
    for (folder, id) in set_aside(site) {
        let Some(to) = usage_of(site, &id) else {
            continue;
        };
        let moved = to
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| fs::rename(&folder, &to));
        if let Err(e) = moved {
            eprintln!(
                "{VERB}: {} stays with this shift: it could not move to {}: {e}",
                folder.display(),
                to.display()
            );
        }
    }
}

/// As [`file_set_aside`], for a shift filed in part: a folder no filed shift claims is filed under
/// its own name.
pub(super) fn file_set_aside_closed(
    site: &Site,
    f: &mut Filing,
    group: &Path,
) -> Result<(), Fatal> {
    for (folder, id) in set_aside(site) {
        let name = folder
            .file_name()
            .map_or_default(|n| n.to_string_lossy().into_owned());
        let to = usage_of(site, &id).unwrap_or_else(|| {
            group.join(nightshift_domain::layout::filed_rel(
                &site
                    .layout()
                    .relative("usage-shift", &id)
                    .unwrap_or_default(),
            ))
        });
        f.file_folder(&folder, &to, &name)?;
    }
    Ok(())
}

pub(super) fn open_count(punch: &Path) -> Option<(usize, usize)> {
    let text = crate::shift::punch_file::read(punch).ok()?;
    Some((count_boxes(&text, ' '), count_boxes(&text, '-')))
}

/// Every page filed by this run keeps working from where it now sits.
pub(super) fn repoint(f: &mut Filing, site: &Site, prefiled: &[String], repointed: &[String]) {
    let journal = filed(site, "shift-log");
    let index = format!("{}/README.md", filed(site, "receipts"));
    for page_rel in pages_under(&f.group, false) {
        let left_alone = Path::new(&page_rel).extension().is_none_or(|x| x != "md")
            || page_rel.ends_with(".original.md")
            || page_rel == journal
            || page_rel == index
            || prefiled.contains(&page_rel)
            || repointed.contains(&page_rel);
        if !left_alone {
            let shift = site
                .selected_shift()
                .and_then(|s| nightshift_domain::layout::shift_dir(site.state(), &s))
                .unwrap_or_default();
            let dir = page_rel.rsplit_once('/').map_or("", |(d, _)| d);
            repoint_page(f, &page_rel, &archive::live_dir_of_filed(site, &shift, dir));
        }
    }
}

/// Rewrites the links of the filed page at `page_rel` to work from where it now sits; a page
/// whose links cannot be worked out is named as left as written.
fn repoint_page(f: &mut Filing, page_rel: &str, live: &str) {
    let page = f.group.join(page_rel);
    if !is_plain_file(&page) {
        return;
    }
    let text = fs::read_to_string(&page)
        .ok()
        .and_then(|t| archive::relocate_text(&t, live, &page, &f.group, &f.ns));
    let Some(text) = text else {
        let base = page_rel.rsplit('/').next().unwrap_or(page_rel).to_owned();
        f.kept
            .push(format!("{base} (its links were left as written)"));
        return;
    };
    if fs::read_to_string(&page).ok().as_deref() != Some(text.as_str()) {
        if let Err(e) = crate::system::write::replace(&page, &text) {
            f.kept
                .push(format!("{page_rel} (its links were not updated: {e})"));
        }
    }
}

pub(super) fn review_sources(site: &Site, f: &mut Filing, label: &str) -> Result<(), Fatal> {
    for key in ["snag-log", "parking-lot", "plan-record"] {
        let kept = files::review_source(site, key, &f.group, label).map_err(|_| {
            (
                2,
                format!("{VERB}: could not file snag, parking or plan records"),
            )
        })?;
        f.kept.extend(kept);
    }
    Ok(())
}

pub(super) fn file_punch_list(site: &Site, f: &mut Filing, lines: &mut Vec<String>) {
    let name = || {
        let rel = rel(site, "punch-list");
        rel.rsplit('/').next().unwrap_or(&rel).to_owned()
    };
    match files::punch_list(site, &f.group) {
        Ok(Some(p)) => lines.push(format!("{VERB}: filed the punch list as {}", p.display())),
        Ok(None) => {}
        Err(3) => f.kept.push(format!(
            "{} (a different punch list is already filed at {}/{}; the live list is unchanged)",
            name(),
            f.group.display(),
            filed(site, "punch-list")
        )),
        Err(_) => f.kept.push(format!(
            "{} (it could not be filed into {})",
            name(),
            f.group.display()
        )),
    }
}

pub(super) fn refuse_retire(armed: bool) -> u8 {
    if armed {
        fail("refuse to retire anything while the shift is armed", 2)
    } else {
        fail("refuse to retire anything before the shift has ended", 2)
    }
}

/// The live pages that follow a filing into `group`, which keeps each record at its path: the
/// receipts index of what is left, the decisions pages, and every record's links to what was filed.
/// `run_rel` is the run's folder before the filing.
pub(super) fn redraw_live(site: &Site, group: &Path, run_rel: &str) {
    if let Err(e) = receipts_index::write_index(site, true) {
        eprintln!("{VERB}: the receipts index was not rewritten: {e}");
    }
    if decision_pages::build(site).is_err() {
        eprintln!("{VERB}: the decisions pages were not rebuilt");
    }
    let rel = |p: &Path| {
        p.strip_prefix(site.state().root())
            .map_or_default(crate::project::paths::shown)
    };
    let moves = [(run_rel.to_owned(), format!("{}/{run_rel}", rel(group)))];
    if let Err(why) = crate::record::trail::refresh(site, &moves) {
        eprintln!("{VERB}: some links still name the live place of what was filed, until ns pages runs: {why}");
    }
}
