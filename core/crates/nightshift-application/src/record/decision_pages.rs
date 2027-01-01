//! The pages built from decisions: a shift's parking lot, where a bullet typed below the rule becomes
//! a decision file first, and the project's index of every decision of every shift.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

use nightshift_domain::decision::{applied_default, file_id, is_notice, title, Maker, PRIORITY};
use nightshift_domain::inbox::{closed_up, read_lot, PAGE_HEAD};
use nightshift_domain::old_list;
use nightshift_domain::record;

use crate::filing::archive;
use crate::filing::filed_shift;
use crate::host::host_adapter;
use crate::project::site::Site;
use crate::record::decisions::{store_imported, StoreError};
use crate::record::decisions_table::{
    paths, rows_of, sources, sources_held, Page, Rows, Source, Table,
};
use crate::record::revise::{revise, Revised, ATTEMPTS};
use crate::record::shared_text::kept;
use crate::rules::labels::{Labels, PRIORITIES};
use crate::shift::shift_records;
use crate::system::lock::PidLock;
use crate::system::write;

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
        let l = nightshift_domain::line_ends::bare(l);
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
            out + nightshift_domain::line_ends::bare(l) + "\n"
        })
}

/// The parking lot's entries, each with its marker lines, and what else is below the rule.
fn entries(text: &str) -> (Vec<String>, String) {
    let lot = read_lot(&below_rule(text));
    let entries = lot.below().map(str::to_owned).collect();
    (entries, lot.split("*", false).0)
}

/// The entries below the parking lot's rule, each as a bullet with its marker lines.
#[must_use]
pub fn filed(text: &str) -> String {
    entries(text).0.iter().fold(String::new(), |out, entry| {
        out + &nightshift_domain::inbox::as_bullet(entry) + "\n"
    })
}

/// Warn about each decision file in `dir` that is not among the `known` ones yet.
fn warn_new(dir: &Path, known: &mut HashSet<PathBuf>) {
    for file in crate::record::named_files::files(dir) {
        if !known.contains(&file) {
            warn_shape(&file);
            known.insert(file);
        }
    }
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
    if !crate::project::state_dir::is_plain_file(&lot) {
        return Ok(Import::default());
    }
    let text = fs::read_to_string(&lot).map_err(|e| e.to_string())?;
    let maker = imported_maker(site, &text);
    let (bullets, left) = entries(&text);
    let mut kept: Vec<String> = Vec::new();
    let parked = site.path("parked");
    let mut known: HashSet<PathBuf> = parked
        .as_ref()
        .map_or_default(|dir| crate::record::named_files::files(dir).into_iter().collect());
    for bullet in bullets {
        match store_imported(site, &bullet, &maker) {
            Ok(()) => {
                if let Some(dir) = &parked {
                    warn_new(dir, &mut known);
                }
            }
            Err(StoreError::Kept) => kept.push(bullet),
            Err(StoreError::Failed(why)) => return Err(why),
        }
    }
    let mut out = closed_up(&left);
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

/// Who an imported bullet names: the agent, when it appeared on a live shift's page of this
/// version while that shift's own session writes; nobody when that cannot be told.
fn imported_maker(site: &Site, lot: &str) -> Maker {
    if !site.is_live() || site.selected_shift().is_none() {
        return Maker::default();
    }
    if !lot.lines().any(|line| line.starts_with(PAGE_HEAD)) {
        return Maker::default();
    }
    let recorded = shift_records::session_line(site, 1);
    let Some((_, here)) = host_adapter::conversation_here() else {
        return Maker::default();
    };
    if recorded.is_empty() || here != recorded {
        return Maker::default();
    }
    crate::host::who::parked(site)
}

/// Warn when a stored decision has no priority or no default. A notice asks nothing, so it warns
/// about neither. The decision stays as written.
fn warn_shape(file: &Path) {
    let Ok(text) = fs::read_to_string(file) else {
        return;
    };
    if let Some(line) = shape_warning(file, &text) {
        eprintln!("{line}");
    }
}

/// The warning a stored decision gets when it has no priority or no default; none for a notice or
/// a complete one.
fn shape_warning(file: &Path, text: &str) -> Option<String> {
    if is_notice(text) {
        return None;
    }
    let missing_priority = record::get(text, PRIORITY).is_empty();
    let missing_default = applied_default(text).is_empty();
    if !missing_priority && !missing_default {
        return None;
    }
    let heading = title(text);
    let id = {
        let recorded = record::get(text, "id");
        if recorded.is_empty() {
            file.file_name()
                .and_then(|name| file_id(&name.to_string_lossy()))
                .unwrap_or_default()
        } else {
            recorded
        }
    };
    let named = if id.is_empty() {
        heading
    } else {
        format!("{heading} ({id})")
    };
    let one = if id.is_empty() { "<id>" } else { &id };
    let priority = format!("ns decide {one} label --priority <name>");
    let default = format!(
        "add `· Default: <what the shift does meanwhile, and why>` to the question in {}",
        file.display()
    );
    let missing = match (missing_priority, missing_default) {
        (true, true) => format!("priority and no default: {priority}; {default}"),
        (true, false) => format!("priority: {priority}"),
        (false, _) => format!("default: {default}"),
    };
    Some(format!("ns: {named} has no {missing}"))
}

/// The page `text` with the project's other pages under its heading.
///
/// Which of them are shared may differ between clones, so a shift that was last worked in another one
/// keeps the links it was given there.
pub(crate) fn opened(site: &Site, page: &Path, text: &str) -> String {
    let line = if crate::checkout::shared_shift::comes_from_others(site) {
        let now = fs::read_to_string(page).unwrap_or_default();
        nightshift_domain::nav::line(&now).unwrap_or_default()
    } else {
        crate::record::trail::elsewhere(site, page)
    };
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
pub(crate) fn table(columns: &[&str], rows: &Rows) -> String {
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

/// The tables of a shift's own page, its decisions and then its notices, from its records
/// `sources`; each has a blank line after it, and one with no rows is left out.
pub(crate) fn tables(sources: &[Source], page: Page, priorities: &Labels) -> String {
    let decisions = rows_of(sources, page, Table::Decisions, priorities);
    let notices = rows_of(sources, page, Table::Notices, priorities);
    let mut out = String::new();
    if !decisions.lines.is_empty() {
        out.push_str(&table(
            &["Decision", "Status", "Item", "By", "Date"],
            &decisions,
        ));
        out.push_str("\n\n");
    }
    if !notices.lines.is_empty() {
        out.push_str("## Information\n\n");
        out.push_str(&table(&["Notice", "During", "Date"], &notices));
        out.push_str("\n\n");
    }
    out
}

/// The selected shift's parking lot as a table of its decisions and notices, after importing any
/// bullet typed below the rule. Nothing when no shift is selected or there is nothing to show.
///
/// # Errors
/// The import or the page write failed.
pub fn shift_page(site: &Site) -> Result<(), String> {
    let is_selected = site.selected_shift().is_some();
    let (true, Some(lot), Some(dir)) = (is_selected, site.path("parking-lot"), site.path("parked"))
    else {
        return Ok(());
    };
    let is_link = lot.is_link();
    if is_link || !(lot.holds_file() || dir.holds_folder()) {
        return Ok(());
    }
    let lock = site.path("lock").ok_or("no lock path")?;
    let _held = PidLock::acquire(&lock, 10).ok_or("the site lock is held")?;
    drawn(&lot, |_| Ok(lot_page(site, &lot, &import(site)?)))
}

/// Write the page `file` as `draw` makes it from the text it has, again when it was edited meanwhile:
/// `draw` files what was typed into it, and a bullet typed since is still there for the next time.
///
/// # Errors
/// `draw` failed, or the page cannot be read or written.
pub(crate) fn drawn(
    file: &Path,
    draw: impl Fn(&str) -> Result<String, String>,
) -> Result<(), String> {
    for _ in 0..ATTEMPTS {
        let seen = match fs::read(file) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            read => Some(read.map_err(|e| e.to_string())?),
        };
        let page = draw(&String::from_utf8_lossy(
            seen.as_deref().unwrap_or_default(),
        ))?;
        let Some(seen) = seen else {
            return put(file, &page);
        };
        if seen == page.as_bytes()
            || revise(file, &seen, Some(page.as_bytes())).map_err(|e| e.to_string())?
                == Revised::Done
        {
            return Ok(());
        }
    }
    Err(format!("{} is edited again and again", file.display()))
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
    let mut page =
        format!("# Parking lot\n\n{PAGE_HEAD} A bullet below the line becomes a decision.\n\n");
    page.push_str(&tables(&sources(root, &found), Page::Run, &priorities));
    page.push_str("---\n");
    if !imported.left.is_empty() {
        page.push('\n');
        page.push_str(&imported.left);
        page.push('\n');
    }
    opened(site, lot, &page)
}

/// The parking lot of the filed shift in `dir`, drawn again from its decisions as they now read. A
/// list that is no page of its decisions stays as it is.
///
/// # Errors
/// The page could not be read or written.
pub fn filed_page(site: &Site, dir: &Path) -> Result<(), String> {
    let lock = site.path("lock").ok_or("no lock path")?;
    let _held = PidLock::acquire(&lock, 10).ok_or("the site lock is held")?;
    let records = sources(dir, &paths(dir, &["receipts", "inbox/decisions"]));
    let priorities = Labels::of(Some(site), PRIORITIES);
    for list in filed_shift::lists(dir) {
        let now =
            fs::read_to_string(&list).map_err(|e| format!("reading {}: {e}", list.display()))?;
        if !now.lines().any(|line| line.starts_with(PAGE_HEAD)) {
            continue;
        }
        let page = if list.parent() == Some(dir) {
            Page::Folder
        } else {
            Page::Run
        };
        let tables = tables(&records, page, &priorities);
        put(&list, &old_list::page(&now, &[], &tables))?;
    }
    Ok(())
}

/// The shift's parking-lot page and the project's index of every decision, then the links of every
/// record.
///
/// # Errors
/// A page or a record could not be written, or the archive root is refused.
pub fn build(site: &Site) -> Result<(), String> {
    pages(site)?;
    crate::record::trail::refresh(site, &[])
}

/// Every decision of the project, live and filed, as its index lists them. `None` when the archive
/// root is refused. `held` gives the text of a record the caller has read already.
fn project_rows(site: &Site, held: impl Fn(&str) -> Option<String>) -> Option<Rows> {
    let ns = site.state().root();
    let root = archive::root(site)?;
    let root_rel = root
        .strip_prefix(ns)
        .map_or_default(|p| p.to_string_lossy().into_owned());
    let mut under = vec![
        nightshift_domain::layout::SHIFTS_FOLDER.to_owned(),
        root_rel,
    ];
    if crate::project::state_dir::is_plain_folder(&ns.join("inbox")) {
        under.push("inbox".to_owned());
    }
    let under: Vec<&str> = under.iter().map(String::as_str).collect();
    let found = paths(ns, &under);
    let priorities = Labels::of(Some(site), PRIORITIES);
    Some(rows_of(
        &sources_held(ns, &found, held),
        Page::Project,
        Table::Decisions,
        &priorities,
    ))
}

/// The files of the open decisions in the order the project's index lists them. `held` gives the text
/// of a record the caller has read already.
#[must_use]
pub fn open_in_order(site: &Site, held: impl Fn(&str) -> Option<String>) -> Vec<String> {
    project_rows(site, held).map_or_default(|rows| rows.open)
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
    crate::record::snags::draw(site)?;
    index_page(site)
}

/// The project's index of decisions, in a layout that has one; never a link somebody put there.
fn index_file(site: &Site) -> Option<PathBuf> {
    site.path("decision-index").filter(|p| !p.is_link())
}

/// The project's index of every decision, live and filed. Nothing while there is none.
///
/// # Errors
/// The page could not be written, or the archive root is refused.
pub fn index_page(site: &Site) -> Result<(), String> {
    let Some(index) = index_file(site) else {
        return Ok(());
    };
    let all = project_rows(site, |_| None).ok_or_else(|| archive::root_outside(site))?;
    if all.lines.is_empty() {
        return Ok(());
    }
    let page = format!(
        "# Decisions\n\n{PAGE_HEAD}\n\n{}\n",
        table(&["Decision", "Shift", "Status", "Item", "By", "Date"], &all)
    );
    put(&index, &kept(site, &index, &opened(site, &index, &page)))
}

#[cfg(test)]
mod tests {
    use super::{import, shape_warning};
    use crate::project::scratch::Scratch;
    use crate::project::site::Site;
    use crate::record::named_files;
    use std::fs;

    fn site_with_lot(lot: &str) -> (Scratch, Site) {
        let scratch = Scratch::new(&std::env::temp_dir()).expect("a folder");
        let state = scratch.path().join(".nightshift");
        fs::create_dir_all(state.join("shifts/night/inbox")).expect("the shift");
        fs::write(state.join("state-version"), "5\n").expect("the version");
        fs::write(
            state.join("shifts/night/inbox/parking-lot.md"),
            format!("# Parking lot\n\n---\n\n{lot}"),
        )
        .expect("the parking lot");
        let site = Site::open(scratch.path(), Some("night".to_owned())).expect("the site opens");
        (scratch, site)
    }

    fn stored(site: &Site) -> Vec<(std::path::PathBuf, String)> {
        let dir = site.path("parked").expect("the decisions folder");
        named_files::files(&dir)
            .into_iter()
            .map(|file| {
                let text = fs::read_to_string(&file).expect("a record reads");
                (file, text)
            })
            .collect()
    }

    #[test]
    fn a_wrong_shaped_entry_warns_and_is_stored_with_its_words() {
        let (_scratch, site) = site_with_lot(
            "- Keep the column name\n  Low\n  Question: Should the column keep its name?\n  Default taken: keep it\n",
        );
        import(&site).expect("the pages import");
        let records = stored(&site);
        assert_eq!(records.len(), 1, "{records:?}");
        let (file, text) = &records[0];
        assert!(text.contains("Keep the column name"), "{text}");
        assert!(text.contains("Low"), "{text}");
        assert!(
            text.contains("Question: Should the column keep its name?"),
            "{text}"
        );
        assert!(text.contains("Default taken: keep it"), "{text}");
        let warning = shape_warning(file, text).expect("the wrong shape warns");
        assert!(
            warning.contains("has no priority and no default"),
            "{warning}"
        );
        assert!(warning.contains("ns decide "), "{warning}");
        assert!(warning.contains("label --priority <name>"), "{warning}");
        assert!(
            warning.contains("· Default: <what the shift does meanwhile, and why>"),
            "{warning}"
        );
        assert!(warning.contains(&file.display().to_string()), "{warning}");
    }

    #[test]
    fn a_right_shaped_entry_is_silent() {
        let (_scratch, site) = site_with_lot(
            "- Keep the column name · priority: low · Should the column keep its name? · Default: keep it, because the screens already use it\n",
        );
        import(&site).expect("the pages import");
        let records = stored(&site);
        assert_eq!(records.len(), 1, "{records:?}");
        let (file, text) = &records[0];
        assert!(text.contains("priority:"), "{text}");
        assert_eq!(shape_warning(file, text), None, "{text}");
    }

    #[test]
    fn a_notice_warns_about_nothing() {
        let (_scratch, site) =
            site_with_lot("- [notice] 2026-12-12 revived the shift after a crash\n");
        import(&site).expect("the pages import");
        let records = stored(&site);
        assert_eq!(records.len(), 1, "{records:?}");
        let (file, text) = &records[0];
        assert_eq!(shape_warning(file, text), None, "{text}");
    }

    #[test]
    fn a_priority_the_catalog_does_not_hold_is_left_as_written() {
        let (_scratch, site) = site_with_lot(
            "- Keep the column name · priority: someday · Should the column keep its name? · Default: keep it\n",
        );
        import(&site).expect("the pages import");
        let records = stored(&site);
        assert_eq!(records.len(), 1, "{records:?}");
        let (file, text) = &records[0];
        assert!(text.contains("priority: someday"), "{text}");
        assert_eq!(shape_warning(file, text), None, "{text}");
    }
}
