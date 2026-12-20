//! A receipt's file map, and the shift's: the files each item changed in the work target since the
//! last tick (in a repository), or the outputs it declares (in an artifact workspace).

use std::fs;
use std::path::Path;
use std::process::Command;

use nightshift_domain::file_map::{self as map, Kind, Row};

use crate::receipt_files::write_block;
use crate::records;
use crate::shift_records::receipts;
use crate::site::Site;
use crate::state_dir::is_plain_file;
use crate::work_mode::WorkMode;
use crate::work_target::{policy_shift_id, work_mode, work_target, SHIFT_CONTINUED};

/// Whether the owner turned the file map on.
#[must_use]
pub fn enabled(site: &Site) -> bool {
    receipts(site, "evidence.fileMap") == "on"
}

fn field(site: &Site, key: &str) -> String {
    site.path("file-map")
        .and_then(|f| records::field(&f, key))
        .unwrap_or_default()
}

fn set(site: &Site, key: &str, value: &str) -> std::io::Result<()> {
    let file = site
        .path("file-map")
        .ok_or_else(|| std::io::Error::other("no file-map path"))?;
    records::set(&file, key, value)
}

fn head(target: &Path) -> String {
    Command::new("git")
        .arg("-C")
        .arg(target)
        .args(["rev-parse", "--verify", "--quiet", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map_or_default(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
}

/// Record where the shift starts: the work target's HEAD, once per shift.
///
/// # Errors
/// The record could not be written.
pub fn start(site: &Site) -> std::io::Result<()> {
    if !enabled(site) || work_mode(site) != Some(WorkMode::Repository) {
        return Ok(());
    }
    let sid = policy_shift_id(site).unwrap_or_default();
    if !field(site, "base").is_empty() {
        let recorded = field(site, "shift");
        if recorded == sid {
            return Ok(());
        }
        if recorded == SHIFT_CONTINUED {
            return set(site, "shift", &sid);
        }
    }
    let Ok(target) = work_target(site) else {
        return Ok(());
    };
    let head = head(&target);
    if head.is_empty() {
        return Ok(());
    }
    set(site, "shift", &sid)?;
    set(site, "base", &head)?;
    set(site, "last", &head)
}

/// The files Git says changed between two commits, with their line counts.
#[must_use]
pub fn git_rows(dir: &Path, from: &str, to: &str) -> Option<Vec<Row>> {
    let diff = |flag: &str| {
        Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["diff", "-M", flag, "-z", from, to])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| o.stdout)
    };
    Some(map::git_rows(&diff("--name-status")?, &diff("--numstat")?))
}

/// The outputs a receipt declares that exist in the target; with `missing`, the ones that exist
/// neither there nor beside the receipt.
#[must_use]
pub fn outputs(receipt: &Path, target: Option<&Path>, missing: bool) -> Vec<String> {
    if !is_plain_file(receipt) {
        return Vec::new();
    }
    let text = fs::read_to_string(receipt).unwrap_or_default();
    let beside = receipt.parent().unwrap_or(Path::new(""));
    map::outputs(&text)
        .into_iter()
        .filter(|p| match target {
            None => true,
            Some(t) if is_plain_file(&t.join(p)) => !missing,
            Some(_) => missing && !beside.join(p).exists(),
        })
        .collect()
}

fn as_rows(paths: Vec<String>) -> Vec<Row> {
    paths
        .into_iter()
        .map(|path| Row {
            path,
            ..Row::default()
        })
        .collect()
}

/// Draw the ticked item's file map in its receipt, and the shift's file map page.
///
/// # Errors
/// The page could not be written.
pub fn tick(site: &Site, label: &str) -> std::io::Result<()> {
    if !enabled(site) {
        return Ok(());
    }
    let receipt = crate::receipts::path(site, label, None);
    if !is_plain_file(&receipt) {
        return Ok(());
    }
    let Some(page) = site.path("shift-map") else {
        return Ok(());
    };
    if work_mode(site) == Some(WorkMode::Artifact) {
        return artifact_tick(site, &receipt, &page);
    }
    if work_mode(site) == Some(WorkMode::Workspace) {
        return workspace_tick(site, &receipt, &page);
    }
    let base = field(site, "base");
    let last = Some(field(site, "last"))
        .filter(|l| !l.is_empty())
        .unwrap_or_else(|| base.clone());
    let target = work_target(site).ok();
    let head = target.as_deref().map_or_default(head);
    let short = |s: &str| s.chars().take(12).collect::<String>();
    let body = if base.is_empty() {
        "## File map\n\nunavailable — no starting commit was recorded when the shift started\n"
            .to_owned()
    } else if head.is_empty() {
        "## File map\n\nunavailable — the work target has no readable HEAD\n".to_owned()
    } else {
        match target.as_deref().and_then(|t| git_rows(t, &last, &head)) {
            Some(rows) => format!("## File map\n\n{}", map::render(&rows, Kind::Git)),
            None => format!(
                "## File map\n\nunavailable — git could not read {}..{}\n",
                short(&last),
                short(&head)
            ),
        }
    };
    report(write_block(&receipt, "file-map", &body), &receipt);
    let text = if base.is_empty() || head.is_empty() {
        "# Shift file map\n\nunavailable — no starting commit was recorded when the shift started\n"
            .to_owned()
    } else {
        match target.as_deref().and_then(|t| git_rows(t, &base, &head)) {
            Some(rows) => format!(
                "# Shift file map\n\nFrom {}, where the shift started, to {}.\n\n{}",
                short(&base),
                short(&head),
                map::render(&rows, Kind::Git)
            ),
            None => format!(
                "# Shift file map\n\nunavailable — git could not read {}..{}\n",
                short(&base),
                short(&head)
            ),
        }
    };
    fs::write(&page, text)?;
    if !head.is_empty() {
        set(site, "last", &head)?;
    }
    Ok(())
}

/// The files that changed in each repository's worktree since `from` names its commit, each path
/// under its repository's name; the repositories Git could not read on their own.
fn repository_rows(
    site: &Site,
    from: impl Fn(&crate::checkouts::Checkout) -> String,
) -> (Vec<Row>, Vec<String>) {
    let (mut rows, mut unread) = (Vec::new(), Vec::new());
    for c in crate::checkouts::recorded(site).unwrap_or_default() {
        let path = &c.worktree.path;
        match git_rows(path, &from(&c), "HEAD") {
            Some(changed) => rows.extend(changed.into_iter().map(|row| Row {
                path: format!("{}/{}", c.repository, row.path),
                ..row
            })),
            None => unread.push(c.repository),
        }
    }
    (rows, unread)
}

fn workspace_tick(site: &Site, receipt: &Path, page: &Path) -> std::io::Result<()> {
    let body = |(rows, unread): (Vec<Row>, Vec<String>)| {
        let mut text = map::render(&rows, Kind::Git);
        if !unread.is_empty() {
            text.push_str("\nunavailable — git could not read the changes in ");
            text.push_str(&unread.join(", "));
            text.push('\n');
        }
        text
    };
    let item = body(repository_rows(site, crate::checkouts::Checkout::ticked));
    report(
        write_block(receipt, "file-map", &format!("## File map\n\n{item}")),
        receipt,
    );
    let shift = body(repository_rows(site, |c| c.worktree.base.clone()));
    fs::write(
        page,
        format!("# Shift file map\n\nIn each repository, from where the shift started.\n\n{shift}"),
    )
}

fn artifact_tick(site: &Site, receipt: &Path, page: &Path) -> std::io::Result<()> {
    let target = work_target(site).ok();
    let mut body = format!(
        "## File map\n\n{}",
        map::render(
            &as_rows(outputs(receipt, target.as_deref(), false)),
            Kind::Artifact
        )
    );
    if let Some(t) = &target {
        let missing = outputs(receipt, Some(t), true);
        if !missing.is_empty() {
            let list: Vec<String> = missing.iter().map(|m| format!("`{m}`")).collect();
            for part in [
                "
Declared but not found in the work target: ",
                &list.join(", "),
                "
",
            ] {
                body.push_str(part);
            }
        }
    }
    report(write_block(receipt, "file-map", &body), receipt);
    let dir = crate::receipts::dir(site);
    let punch = site
        .path("punch-list")
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default();
    let mut all: Vec<String> = nightshift_domain::punch::items(&punch)
        .into_iter()
        .filter(|i| i.state.as_str() == "ticked")
        .flat_map(|i| {
            let id = (!i.id.is_empty()).then_some(i.id.as_str());
            outputs(
                &dir.join(format!("{}.md", crate::receipts::base(site, &i.label, id))),
                target.as_deref(),
                false,
            )
        })
        .collect();
    all.sort();
    all.dedup();
    fs::write(
        page,
        format!(
            "# Shift file map\n\nThe outputs the ticked items declare.\n\n{}",
            map::render(&as_rows(all), Kind::Artifact)
        ),
    )
}

/// A block that cannot be written leaves the receipt as it was and does not stop the tick; the
/// cause is reported.
fn report(result: std::io::Result<()>, receipt: &Path) {
    if let Err(e) = result {
        eprintln!(
            "ns: the file map was not written to {}: {e}",
            receipt.display()
        );
    }
}
