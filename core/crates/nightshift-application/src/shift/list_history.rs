//! The history of the punch list during a shift: the list is compared with the view last recorded,
//! every change is named in one shift-log line, and the list as it is now becomes the record.
//! The owner reads how the list moved and judges it.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::io;
use std::path::Path;

use nightshift_domain::calendar::{utc_epoch, utc_text};
use nightshift_domain::contract_history::Part;
use nightshift_domain::layout::SHIFTS_FOLDER;
use nightshift_domain::list_files::{CONTRACT_FILE, ITEMS_FOLDER, ONE_FILE_LIST};
use nightshift_domain::list_note::{self, WentTo, HAND};
use nightshift_domain::own_parts::GATES_FILE;
use nightshift_domain::own_parts::TEAM_RULE;
use nightshift_domain::punch::{list_changes, list_view, view_rewritten, ListChange};
use nightshift_domain::scheduled::parse_stamp;

use crate::host::hardhat::{only_reads_files, Guard};
use crate::host::hook_io::HookInput;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::shift::contract_history;
use crate::shift::shift_history;
use crate::shift::shift_log;
use crate::system::lock::LONG_WAIT;
use crate::system::write;

/// Make `view` the record at `seen`.
fn record(seen: &Path, view: &[String]) -> io::Result<()> {
    if let Some(dir) = seen.parent() {
        fs::create_dir_all(dir)?;
    }
    write::replace(seen, &text_of(view))
}

/// The text of a file that holds `view`.
fn text_of(view: &[String]) -> String {
    view.iter().fold(String::new(), |o, l| o + l + "\n")
}

/// The view a file holds, when it is there.
fn view_of(path: &Path) -> Option<Vec<String>> {
    fs::read_to_string(path)
        .ok()
        .map(|t| t.lines().map(str::to_owned).collect())
}

/// Write `list-start` once: from the view already recorded, else from `now`. A later call leaves
/// it as it is. A shift that begins here has the history of its contract and gates begun with it.
fn keep_start(site: &Site, seen: &Path, now: &[String], text: &str) {
    let Some(start) = site.path("list-start") else {
        return;
    };
    if start.holds_file() || start.is_link() {
        return;
    }
    let known = view_of(seen);
    if known.is_none() {
        if let Err(e) = contract_history::begin(site, text) {
            eprintln!("ns: the history of the contract was not begun: {e}");
        }
    }
    let view = known.unwrap_or_else(|| now.to_vec());
    if let Err(e) = record(&start, &view) {
        eprintln!("ns: {} was not written: {e}", start.display());
    }
}

/// The site lock, so two notes of the same list cannot both record it.
fn held(site: &Site) -> Result<crate::system::lock::PidLock, String> {
    site.hold(LONG_WAIT)
        .ok_or_else(|| "the lock is busy".to_owned())
}

/// A time the page reads: ISO in UTC. A stamp the log already wrote is turned into that form.
fn page_time(text: &str) -> String {
    utc_epoch(text)
        .or_else(|| parse_stamp(text))
        .map_or_else(|| text.to_owned(), utc_text)
}

/// What the view at `seen` is to say once Nightshift wrote the list `was` as `is`; `None` when there is no
/// view, or it is of another contract than `was`, a change that is still to be noted.
#[must_use]
pub fn rewritten(seen: &Path, was: &str, is: &str) -> Option<String> {
    let view = view_rewritten(&view_of(seen)?, was, is)?;
    Some(text_of(&view))
}

/// Record the list as it is now, once Nightshift itself wrote its paths another way: that is no
/// change of what the list asks for. A list no view was recorded of stays so.
pub fn settle(site: &Site) {
    let Some(seen) = site.path("list-seen").filter(|p| is_plain_file(p)) else {
        return;
    };
    let Ok(_held) = held(site) else {
        eprintln!("ns: {} was not written: the lock is busy", seen.display());
        return;
    };
    let kept = site
        .path("punch-list")
        .map(|list| crate::shift::punch_file::read(&list))
        .transpose()
        .and_then(|text| {
            text.map_or(Ok(()), |text| {
                contract_history::settle(site, &text)?;
                let now = list_view(&text);
                if let Some(before) = view_of(&seen) {
                    contract_history::note_items(site, &before, &now, None)?;
                }
                record(&seen, &now)
            })
        });
    if let Err(e) = kept {
        eprintln!("ns: {} was not written: {e}", seen.display());
    }
}

/// Let `write` write the paths in the record `rel`, named from the records folder, another way, and
/// answer whether it changed it. When that is the punch list of a shift whose list is followed,
/// what else changed in it is told first, and its paths written another way are no change of what
/// it asks.
///
/// # Errors
/// What `write` answers.
pub fn rewriting_paths<E>(
    site: &Site,
    rel: &str,
    write: impl FnOnce() -> Result<bool, E>,
) -> Result<bool, E> {
    let shift = rel
        .strip_prefix(SHIFTS_FOLDER)
        .and_then(|below| below.strip_prefix('/')?.split_once('/'))
        .map(|(shift, _)| site.for_shift(shift))
        .filter(|shift| {
            let list = crate::shift::punch_file::list_of(&site.state().root().join(rel));
            shift.path("punch-list") == Some(list)
        })
        .filter(|shift| {
            shift
                .path("list-seen")
                .is_some_and(|seen| seen.holds_file())
        });
    let Some(shift) = shift else {
        return write();
    };
    if let Err(e) = note(&shift) {
        eprintln!("ns: the punch list was not noted: {e}");
    }
    let changed = write()?;
    if changed {
        settle(&shift);
    }
    Ok(changed)
}

/// Note how the list moved since the recorded view. Returns whether anything moved; with no view
/// recorded yet the list is recorded and nothing is logged. A difference nobody wrote through a
/// command is recorded as made by hand.
///
/// # Errors
/// The lock is busy, or `.list-seen` cannot be written.
pub fn note(site: &Site) -> Result<bool, String> {
    note_as(site, HAND, &[])
}

/// As [`note`], with who made the change and, for each item that left, where it went.
///
/// # Errors
/// The lock is busy, or `.list-seen` cannot be written.
pub fn note_as(site: &Site, who: &str, gone: &[(String, WentTo)]) -> Result<bool, String> {
    if is_noted(site) {
        return Ok(false);
    }
    let _held = held(site)?;
    note_held(site, who, gone)
}

/// Note what changed in the list by the end of the tool call `input` of the agent `who`: the change is
/// the agent's when the call names a file of the list and one was written since the call began, at
/// `began`, and by hand otherwise.
///
/// # Errors
/// As [`note`].
pub fn note_call(
    site: &Site,
    guard: &Guard,
    input: &HookInput,
    began: Option<i64>,
    who: &str,
) -> Result<bool, String> {
    // The snapshot Start takes begins the record; a call never does.
    let is_begun = site.path("list-seen").is_some_and(|p| is_plain_file(&p));
    if !is_begun || is_noted(site) {
        return Ok(false);
    }
    let names_it = |said: &str| {
        [CONTRACT_FILE, GATES_FILE, ITEMS_FOLDER, ONE_FILE_LIST]
            .iter()
            .any(|name| said.contains(name))
    };
    let written = site
        .path("punch-list")
        .and_then(|list| crate::shift::punch_file::written_at(&list));
    let is_in_call = began
        .zip(written)
        .is_none_or(|(began, written)| written >= began);
    let is_its_own = is_in_call
        && !only_reads_files(&input.tool)
        && guard
            .payload_any(&input.tool, &input.raw, &input.command, &names_it)
            .unwrap_or(false);
    note_as(site, if is_its_own { who } else { HAND }, &[])
}

/// Whether the list stands as it was last recorded, so there is nothing to note. The pages ask at
/// every reading of a shift, and a record written again tells them that the shift changed.
fn is_noted(site: &Site) -> bool {
    let plain = |key: &str| site.path(key).filter(|p| is_plain_file(p));
    let (Some(seen), Some(list), Some(_)) =
        (plain("list-seen"), plain("punch-list"), plain("list-start"))
    else {
        return false;
    };
    crate::shift::punch_file::read(&list).is_ok_and(|text| {
        view_of(&seen).as_ref() == Some(&list_view(&text))
            && contract_history::is_noted(site, &text)
    })
}

/// [`note_as`] while the caller holds the site lock.
fn note_held(site: &Site, who: &str, gone: &[(String, WentTo)]) -> Result<bool, String> {
    let Some(seen) = site.path("list-seen") else {
        return Ok(false);
    };
    // A finished shift's view is a leftover once it is gone, so none is written again.
    if seen.is_link() || !seen.holds_file() && shift_history::finished(site) {
        return Ok(false);
    }
    let list = site.path("punch-list").filter(|p| is_plain_file(p));
    let Some(text) = list.and_then(|p| crate::shift::punch_file::read(&p).ok()) else {
        if !seen.holds_file() {
            return Ok(false);
        }
        fs::remove_file(&seen).map_err(|e| format!("{} was not removed: {e}", seen.display()))?;
        shift_log::note(site, "punch list changed: the punch list is gone");
        return Ok(true);
    };
    let now = list_view(&text);
    keep_start(site, &seen, &now, &text);
    let parts = contract_history::note(site, &text, who)
        .map_err(|e| format!("the history of the contract was not written: {e}"))?;
    let before = view_of(&seen);
    if let Some(before) = &before {
        contract_history::note_items(site, before, &now, Some(who))
            .map_err(|e| format!("the history of the items was not written: {e}"))?;
    }
    record(&seen, &now).map_err(|e| format!("{} was not written: {e}", seen.display()))?;
    let Some(before) = before else {
        return Ok(false);
    };
    let mut changes = list_changes(&before, &now);
    // What stands above the items and is neither the contract's text nor the gates is who works them.
    if parts
        .as_ref()
        .is_some_and(|parts| !parts.contains(&Part::Contract))
    {
        for change in &mut changes {
            if change.kind == Part::Contract.key() {
                TEAM_RULE.clone_into(&mut change.kind);
            }
        }
    }
    if parts.is_some_and(|parts| parts.contains(&Part::Gates)) {
        changes.push(ListChange {
            kind: Part::Gates.key().to_owned(),
            key: String::new(),
            label: String::new(),
        });
    }
    if changes.is_empty() {
        return Ok(false);
    }
    let summary: Vec<String> = changes
        .iter()
        .filter_map(|change| line_of(change, who, gone))
        .collect();
    if summary.is_empty() {
        return Ok(false);
    }
    shift_log::note(site, &format!("punch list changed: {}", summary.join("; ")));
    Ok(true)
}

fn line_of(change: &ListChange, who: &str, gone: &[(String, WentTo)]) -> Option<String> {
    match change.kind.as_str() {
        "contract" | "gates" | TEAM_RULE | "added" | "removed" | "reworded" | "moved" => {
            let dest = gone
                .iter()
                .find(|(key, _)| *key == change.key)
                .map(|(_, to)| to);
            Some(list_note::written(change, who, dest))
        }
        _ => None,
    }
}

/// The key and the title of each item in the view at `path`; empty when there is none.
fn items_of(site: &Site, path: &str) -> Vec<(String, String)> {
    site.path(path)
        .and_then(|p| view_of(&p))
        .unwrap_or_default()
        .into_iter()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            (fields.next() == Some("item")).then(|| {
                let mut next = || fields.next().unwrap_or("").to_owned();
                (next(), next())
            })
        })
        .filter(|(key, _)| !key.is_empty())
        .collect()
}

/// The ids `list-start` holds; empty when the shift has none. An item that had no id yet when the
/// shift started is there by its title, and answers here with the id it was given since.
#[must_use]
pub fn start_ids(site: &Site) -> Vec<String> {
    let seen = items_of(site, "list-seen");
    items_of(site, "list-start")
        .into_iter()
        .map(|(key, title)| {
            if key != title {
                return key;
            }
            seen.iter()
                .find(|(_, now)| *now == title)
                .map_or(key, |(id, _)| id.clone())
        })
        .collect()
}

/// What the records say of one item: whether it was added or changed after the start, when it
/// was created, when it was last modified, and by whom.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ItemFacts {
    pub added_later: bool,
    pub changed_later: bool,
    pub created: Option<String>,
    pub modified: Option<String>,
    pub modified_by: Option<String>,
}

/// The facts of each item of `site`, by id. `started` is when the shift started, as the page
/// writes a time.
#[must_use]
pub fn facts(site: &Site, ids: &[String], started: Option<&str>) -> Vec<(String, ItemFacts)> {
    let start = start_ids(site);
    let log = site
        .path("shift-log")
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default();
    ids.iter()
        .map(|id| (id.clone(), facts_of(id, &start, &log, started)))
        .collect()
}

/// What the shift's `log` notes of the item `id`, each with its time as written.
fn notes_on<'a>(id: &'a str, log: &'a str) -> impl Iterator<Item = (&'a str, list_note::Noted)> {
    log.lines()
        .filter_map(|line| {
            let line = line.trim();
            line.strip_prefix("- ").unwrap_or(line).split_once(" · ")
        })
        .flat_map(move |(when, message)| {
            list_note::read(message)
                .into_iter()
                .filter(move |noted| noted.key == id)
                .map(move |noted| (when, noted))
        })
}

fn facts_of(id: &str, start: &[String], log: &str, started: Option<&str>) -> ItemFacts {
    let at_start = start.iter().any(|k| k == id);
    let mut added_at = None;
    let mut last: Option<(String, String, String)> = None;
    for (when, noted) in notes_on(id, log) {
        if noted.kind == "added" {
            added_at = Some(page_time(when));
        }
        if matches!(
            noted.kind.as_str(),
            "added" | "reworded" | "moved" | "removed"
        ) {
            last = Some((page_time(when), noted.who, noted.kind));
        }
    }
    let added_later = !at_start && (!start.is_empty() || added_at.is_some());
    let changed_later = at_start
        && last
            .as_ref()
            .is_some_and(|(_, _, kind)| kind == "reworded" || kind == "moved");
    let created = if at_start {
        started.map(page_time)
    } else {
        added_at.or_else(|| started.map(page_time))
    };
    let (modified, modified_by) = match last {
        Some((when, who, _)) => (Some(when), (!who.is_empty()).then_some(who)),
        None => (created.clone(), None),
    };
    ItemFacts {
        added_later,
        changed_later: changed_later && !added_later,
        created,
        modified,
        modified_by,
    }
}

/// Who a command records: the agent whose records it runs as, else the person.
#[must_use]
pub fn who_writes(site: &Site) -> String {
    if let Some(name) = site.selected_shift() {
        if nightshift_domain::shift_records::agent_name_parts(&name).is_some() {
            return nightshift_domain::agent_line::words(&name);
        }
    }
    crate::project::person::acting(site, "").map_or_else(|_| HAND.to_owned(), |a| a.person)
}
