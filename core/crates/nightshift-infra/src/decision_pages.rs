//! The pages built from decisions: a shift's parking lot, where a bullet typed below the rule becomes
//! a decision file first, and the project's index of every decision of every shift.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::decision::is_marker;
use nightshift_domain::inbox::read;

use crate::archive;
use crate::decisions::{store, StoreError};
use crate::decisions_table::{paths, rows, Page, Rows, Table};
use crate::labels::{Labels, PRIORITIES};
use crate::lock::PidLock;
use crate::revise::{revise, Revised, ATTEMPTS};
use crate::site::Site;
use crate::write;

/// What a decisions page opens with.
const HEAD: &str = "Answer a decision in its own file, or with `ns decide`.";

/// What happened to the parking lot's bullets.
#[derive(Debug, Default)]
pub struct Import {
    /// The text that stays below the rule.
    pub left: String,
    /// Bullets that stayed in the parking lot.
    pub kept: usize,
}

fn below_rule(text: &str) -> String {
    let lines: Vec<&str> = text.split_terminator('\n').collect();
    let is_rule = |l: &str| {
        let l = l.strip_suffix('\r').unwrap_or(l);
        l.starts_with("---") && l[3..].chars().all(|c| c == ' ')
    };
    if !lines.iter().any(|l| is_rule(l)) {
        return text.to_owned();
    }
    lines
        .iter()
        .skip_while(|l| !is_rule(l))
        .filter(|l| !is_rule(l))
        .fold(String::new(), |out, l| {
            out + l.strip_suffix('\r').unwrap_or(l) + "\n"
        })
}

/// The parking lot's bullets as separate entries, each with its marker lines, and what else is
/// below the rule.
fn entries(text: &str) -> (Vec<String>, String) {
    let inbox = read(&below_rule(text));
    let (left, filed) = inbox.split("*", false);
    let mut out: Vec<String> = Vec::new();
    for line in filed.split_terminator('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let starts = line.starts_with("- ") && !is_marker(line);
        match out.last_mut() {
            Some(entry) if !starts => {
                entry.push('\n');
                entry.push_str(line);
            }
            None if !starts => {}
            _ => out.push(line.to_owned()),
        }
    }
    (out, left)
}

/// The bullets below the parking lot's rule, each with its marker lines, as the lot files them.
#[must_use]
pub fn filed(text: &str) -> String {
    read(&below_rule(text)).split("*", false).1
}

/// Write every bullet below the parking lot's rule as its own decision file. The caller holds the
/// site lock.
///
/// # Errors
/// A decision file could not be written.
pub fn import(site: &Site) -> Result<Import, String> {
    let Some(lot) = site.path("parking-lot") else {
        return Ok(Import::default());
    };
    if !crate::state_dir::is_plain_file(&lot) {
        return Ok(Import::default());
    }
    let text = fs::read_to_string(&lot).map_err(|e| e.to_string())?;
    let (bullets, left) = entries(&text);
    let mut kept: Vec<String> = Vec::new();
    for bullet in bullets {
        match store(site, &bullet) {
            Ok(()) => {}
            Err(StoreError::Kept) => kept.push(bullet),
            Err(StoreError::Failed(why)) => return Err(why),
        }
    }
    let mut out = String::new();
    let (mut gap, mut any) = (false, false);
    for line in left.split_terminator('\n') {
        if line.starts_with("(empty") {
            continue;
        }
        if line.trim().is_empty() {
            gap = true;
            continue;
        }
        if gap && any {
            out.push('\n');
        }
        gap = false;
        any = true;
        out.push_str(line);
        out.push('\n');
    }
    if !kept.is_empty() {
        if !left.is_empty() {
            out.push('\n');
        }
        out.push_str(&kept.join("\n"));
        out.push('\n');
        eprintln!(
            "ns: {} parking-lot bullet(s) stay in the parking lot: no title, or an answer to a title two open decisions share; answer them in their files or with ns decide <id>",
            kept.len()
        );
    }
    Ok(Import {
        left: out.trim_end_matches('\n').to_owned(),
        kept: kept.len(),
    })
}

/// The page `text` with the project's other pages under its heading.
fn opened(site: &Site, page: &Path, text: &str) -> String {
    let line = crate::trail::elsewhere(site, page);
    if line.is_empty() {
        text.to_owned()
    } else {
        nightshift_domain::nav::set(text, &line)
    }
}

/// Put `text` into `file` unless it already holds it. Refused for empty text.
fn put(file: &Path, text: &str) -> Result<(), String> {
    if text.is_empty() {
        return Err(format!("nothing to write to {}", file.display()));
    }
    if fs::read_to_string(file).is_ok_and(|now| now == text) {
        return Ok(());
    }
    write::replace(file, text).map_err(|e| e.to_string())
}

/// A table of `columns`, with a Priority column after the first when its rows carry one.
fn table(columns: &[&str], rows: &Rows) -> String {
    let mut columns = columns.to_vec();
    if rows.ranked {
        columns.insert(1, "Priority");
    }
    format!(
        "| {} |\n|{}\n{}",
        columns.join(" | "),
        " --- |".repeat(columns.len()),
        rows.lines.join("\n")
    )
}

/// The selected shift's parking lot as a table of its decisions and notices, after importing any
/// bullet typed below the rule. Nothing when no shift is selected or there is nothing to show.
///
/// # Errors
/// The import or the page write failed.
pub fn shift_page(site: &Site) -> Result<(), String> {
    let (Some(_run), Some(lot), Some(dir)) = (
        site.selected_shift(),
        site.path("parking-lot"),
        site.path("parked"),
    ) else {
        return Ok(());
    };
    let is_link = fs::symlink_metadata(&lot).is_ok_and(|m| m.file_type().is_symlink());
    if is_link || !(lot.is_file() || dir.is_dir()) {
        return Ok(());
    }
    let lock = site.path("lock").ok_or("no lock path")?;
    let _held = PidLock::acquire(&lock, 10).ok_or("the site lock is held")?;
    for _ in 0..ATTEMPTS {
        // Read before the import, so a bullet typed since is still there for the next one.
        let seen = match fs::read(&lot) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            read => Some(read.map_err(|e| e.to_string())?),
        };
        let imported = import(site)?;
        let page = lot_page(site, &lot, &imported);
        let Some(seen) = seen else {
            return put(&lot, &page);
        };
        if seen == page.as_bytes()
            || revise(&lot, &seen, Some(page.as_bytes())).map_err(|e| e.to_string())?
                == Revised::Done
        {
            return Ok(());
        }
    }
    Err(format!("{} is edited again and again", lot.display()))
}

/// The parking lot `lot` drawn from the shift's decisions and notices, with what stays below its
/// rule.
fn lot_page(site: &Site, lot: &Path, imported: &Import) -> String {
    let lot_text = lot.to_string_lossy().into_owned();
    let root = lot_text
        .rsplit_once("/inbox/")
        .map_or(lot_text.as_str(), |(head, _)| head);
    let root = Path::new(root);
    let found = paths(root, &["receipts", "inbox/decisions"]);
    let priorities = Labels::of(Some(site), PRIORITIES);
    let decisions = rows(root, &found, Page::Run, Table::Decisions, &priorities);
    let notices = rows(root, &found, Page::Run, Table::Notices, &priorities);
    let mut page =
        format!("# Parking lot\n\n{HEAD} A bullet below the line becomes a decision.\n\n");
    if !decisions.lines.is_empty() {
        page.push_str(&table(
            &["Decision", "Status", "Item", "By", "Date"],
            &decisions,
        ));
        page.push_str("\n\n");
    }
    if !notices.lines.is_empty() {
        page.push_str("## Information\n\n");
        page.push_str(&table(&["Notice", "During", "Date"], &notices));
        page.push_str("\n\n");
    }
    page.push_str("---\n");
    if !imported.left.is_empty() {
        page.push('\n');
        page.push_str(&imported.left);
        page.push('\n');
    }
    opened(site, lot, &page)
}

/// The shift's parking-lot page and the project's index of every decision, then the links of every
/// record.
///
/// # Errors
/// A page or a record could not be written, or the archive root is refused.
pub fn build(site: &Site) -> Result<(), String> {
    pages(site)?;
    crate::trail::refresh(site, &[])
}

/// Every decision of the project, live and filed, as its index lists them. `None` when the archive
/// root is refused.
fn project_rows(site: &Site) -> Option<Rows> {
    let ns = site.state().root();
    let root = archive::root(site)?;
    let root_rel = root
        .strip_prefix(ns)
        .map_or_default(|p| p.to_string_lossy().into_owned());
    let mut under = vec![
        nightshift_domain::layout::SHIFTS_FOLDER.to_owned(),
        root_rel,
    ];
    if crate::state_dir::is_plain_folder(&ns.join("inbox")) {
        under.push("inbox".to_owned());
    }
    let under: Vec<&str> = under.iter().map(String::as_str).collect();
    let found = paths(ns, &under);
    let priorities = Labels::of(Some(site), PRIORITIES);
    Some(rows(
        ns,
        &found,
        Page::Project,
        Table::Decisions,
        &priorities,
    ))
}

/// The files of the open decisions in the order the project's index lists them.
#[must_use]
pub fn open_in_order(site: &Site) -> Vec<String> {
    project_rows(site).map_or_default(|rows| rows.open)
}

/// The shift's parking-lot page, then the project's index of every decision, live and filed.
///
/// # Errors
/// A page could not be built or written, or the archive root is refused.
pub fn pages(site: &Site) -> Result<(), String> {
    if index_file(site).is_none() {
        return Ok(());
    }
    shift_page(site)?;
    index_page(site)
}

/// The project's index of decisions, in a layout that has one; never a link somebody put there.
fn index_file(site: &Site) -> Option<PathBuf> {
    site.path("decision-index")
        .filter(|p| !fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink()))
}

/// The project's index of every decision, live and filed. Nothing while there is none.
///
/// # Errors
/// The page could not be written, or the archive root is refused.
pub fn index_page(site: &Site) -> Result<(), String> {
    let Some(index) = index_file(site) else {
        return Ok(());
    };
    let all = project_rows(site).ok_or("archive.root must name a directory inside .nightshift/")?;
    if all.lines.is_empty() {
        return Ok(());
    }
    let page = format!(
        "# Decisions\n\n{HEAD}\n\n{}\n",
        table(&["Decision", "Shift", "Status", "Item", "By", "Date"], &all)
    );
    put(&index, &opened(site, &index, &page))
}
