//! What the folder of a filed shift says of it: where each of its records is, the name it had while
//! it was live, the day its records date it by, and the decisions its parking lot still holds as
//! entries.

use crate::system::fs::OnDisk as _;
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::layout::{
    LayoutTable, AGENTS_FOLDER, AGENT_RECORD, FIRST_SHIFT_FOLDER_LAYOUT, LAYOUT_3_AGENTS_FOLDER,
    LAYOUT_3_SHIFTS_FOLDER, LAYOUT_VERSION, ONE_FILE_LIST_LAYOUT,
};
use nightshift_domain::old_list::{self, Entry, Shift, LIST};
use nightshift_domain::session_spend::{self, Spend};
use nightshift_domain::shift_records::{agent_name_parts, archive_date, is_shift_name};
use nightshift_domain::{decision, plan_records, record};

use crate::project::paths::relative;
use crate::project::site::Site;
use crate::record::record_files;
use crate::rules::labels;
use crate::system::clock;

/// The extension of a record a person opens as a file.
pub const RECORD_EXTENSION: &str = "md";
/// What a morning page's file name opens with, before its day.
pub const MORNING: &str = "morning-";
/// The folder of a shift that holds its list, in every layout but the oldest.
const INBOX: &str = "inbox";

/// The error `e` with the path it happened at.
fn at(path: &Path) -> impl Fn(io::Error) -> io::Error + '_ {
    move |e| io::Error::new(e.kind(), format!("{}: {e}", path.display()))
}

fn text(path: &Path) -> io::Result<Option<String>> {
    record_files::text(path).map_err(at(path))
}

/// The records of `dir`, by name; none when the folder is absent.
fn records(dir: &Path) -> io::Result<Vec<String>> {
    let (_, mut files) = record_files::entries(dir).map_err(at(dir))?;
    files.retain(|name| {
        Path::new(name)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case(RECORD_EXTENSION))
    });
    Ok(files)
}

/// The name of the folder `dir`, empty when it has none.
fn name_of(dir: &Path) -> String {
    dir.file_name()
        .map_or_default(|name| name.to_string_lossy().into_owned())
}

/// Whether `dir` is a shift that stays in its group's folder of the archive, as layout 3 filed it:
/// `archive/<group>/runs/<shift>/`, or the folder of one of its agents.
#[must_use]
pub fn as_filed(dir: &Path) -> bool {
    let holds = |dir: &Path, name: &str| dir.parent().is_some_and(|p| name_of(p) == name);
    let shift = if holds(dir, LAYOUT_3_AGENTS_FOLDER) {
        dir.ancestors().nth(2).unwrap_or(dir)
    } else {
        dir
    };
    holds(shift, LAYOUT_3_SHIFTS_FOLDER)
}

/// The folder of every shift filed in the archive at `root`, with those that stay in their group's
/// folder after that group's.
///
/// # Errors
/// A folder is there but cannot be listed; the message names it.
pub fn folders(root: &Path) -> io::Result<Vec<PathBuf>> {
    let inside = |dir: &Path| -> io::Result<Vec<PathBuf>> {
        let (names, _) = record_files::entries(dir).map_err(at(dir))?;
        Ok(names.iter().map(|name| dir.join(name)).collect())
    };
    let mut out = Vec::new();
    for dir in inside(root)? {
        let grouped = inside(&dir.join(LAYOUT_3_SHIFTS_FOLDER))?;
        out.push(dir);
        out.extend(grouped);
    }
    Ok(out)
}

/// The parking lot of the shift in `dir`, in its inbox or, as the oldest layout kept it, beside its
/// other records.
#[must_use]
pub fn lists(dir: &Path) -> Vec<PathBuf> {
    [dir.join(INBOX).join(LIST), dir.join(LIST)]
        .into_iter()
        .filter(|list| list.holds_file())
        .collect()
}

/// Where the record `key` of the shift whose folder is `dir` is kept: at the current layout's
/// place, or at the one of the layout the shift was worked on where it still stands there. `None` when the layout
/// keeps no such file in a shift.
#[must_use]
pub fn in_folder(table: &LayoutTable, dir: &Path, key: &str) -> Option<PathBuf> {
    let place = |version| {
        table
            .path_at(version, key)
            .and_then(nightshift_domain::layout::shift_tail)
    };
    let now = place(LAYOUT_VERSION)?;
    // Its list may have been brought to this layout, and nothing stands at the old place then.
    let then = place(FIRST_SHIFT_FOLDER_LAYOUT)
        .filter(|old| as_filed(dir) && (dir.join(old).is_there() || !dir.join(now).is_there()));
    // A shift that goes on, or was filed, before its project moved to this layout.
    let before = place(ONE_FILE_LIST_LAYOUT)
        .filter(|old| *old != now && dir.join(old).holds_file() && !dir.join(now).is_there());
    Some(dir.join(then.or(before).unwrap_or(now)))
}

/// The folder that holds the agents of the shift whose folder is `dir`.
#[must_use]
pub fn agents_folder(dir: &Path) -> PathBuf {
    dir.join(if as_filed(dir) {
        LAYOUT_3_AGENTS_FOLDER
    } else {
        AGENTS_FOLDER
    })
}

/// The name the filed shift in `dir` had while it was live, which its sessions, its agents and the
/// decisions carried on from it still say: the newest session's, else its agents', else its
/// decisions'. An archive folder named by a day, an identity or a title is another name. The
/// folder's own name when no record says one.
///
/// # Errors
/// A record is there but cannot be read; the message names it.
pub fn live_name(table: &LayoutTable, dir: &Path) -> io::Result<String> {
    let is_agents = |item: &str| -> bool {
        let suffix = format!("-{item}.md");
        in_folder(table, dir, "receipts")
            .and_then(|receipts| records(&receipts).ok())
            .is_some_and(|names| names.iter().any(|n| n.ends_with(&suffix)))
    };
    let newest = sessions(table, dir)?
        .into_iter()
        .filter(|s| s.shift.is_some())
        .max_by_key(|s| s.ended_at)
        .and_then(|s| s.shift)
        .map(|shift| match agent_name_parts(&shift) {
            // A shift's own name may end as an agent's does; an agent's ends in the item it worked.
            Some((of, _, item)) if is_agents(&item) => of,
            _ => shift,
        });
    if let Some(name) = newest {
        return Ok(name);
    }
    let agents = agents_folder(dir);
    for agent in record_files::entries(&agents).map_err(at(&agents))?.0 {
        let Some(record) = in_folder(table, &agents.join(agent), AGENT_RECORD) else {
            break;
        };
        let parent = text(&record)?.and_then(|t| {
            t.lines()
                .find_map(|l| l.strip_prefix("parent=").map(|p| p.trim().to_owned()))
        });
        if let Some(name) = parent.filter(|n| is_shift_name(n)) {
            return Ok(name);
        }
    }
    for (file, record) in decisions(table, dir)? {
        let shift = plan_records::decision(&file, &record).map(|d| d.shift);
        if let Some(name) = shift.filter(|n| is_shift_name(n)) {
            return Ok(name);
        }
    }
    Ok(name_of(dir))
}

/// The name and the text of each decision file of the shift in `dir`, by name.
fn decisions(table: &LayoutTable, dir: &Path) -> io::Result<Vec<(String, String)>> {
    let Some(parked) = in_folder(table, dir, "parked") else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for file in records(&parked)? {
        if let Some(record) = text(&parked.join(&file))? {
            out.push((file, record));
        }
    }
    Ok(out)
}

/// The day the records of the shift in `dir` date it by: the one its archive folder's name opens
/// with, else the day it ended. Either can be before the day it was archived, which
/// [`crate::filing::archive::archived_on`] gives.
///
/// # Errors
/// As [`ended_on`].
pub fn day(table: &LayoutTable, dir: &Path) -> io::Result<Option<String>> {
    // A shift that stays in its group's folder is filed under the group's name.
    let archive = if as_filed(dir) {
        dir.ancestors().nth(2).unwrap_or(dir)
    } else {
        dir
    };
    match archive_date(&name_of(archive)) {
        Some(day) => Ok(Some(day.to_owned())),
        None => ended_on(table, dir),
    }
}

/// The day the shift in `dir` ended: its last morning page's, else its last session's.
///
/// # Errors
/// A record is there but cannot be read; the message names it.
pub fn ended_on(table: &LayoutTable, dir: &Path) -> io::Result<Option<String>> {
    let Some(receipts) = in_folder(table, dir, "receipts") else {
        return Ok(None);
    };
    let last = records(&receipts)?
        .iter()
        .filter_map(|name| archive_date(name.strip_prefix(MORNING)?.strip_suffix(".md")?))
        .max()
        .map(str::to_owned);
    if last.is_some() {
        return Ok(last);
    }
    let ended = sessions(table, dir)?
        .into_iter()
        .filter_map(|s| s.ended_at)
        .max();
    Ok(ended
        .and_then(|at| i64::try_from(at).ok())
        .and_then(clock::local_day))
}

/// Every session the receipts of the shift in `dir` hold.
fn sessions(table: &LayoutTable, dir: &Path) -> io::Result<Vec<Spend>> {
    let Some(receipts) = in_folder(table, dir, "receipts") else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for name in records(&receipts)? {
        let Some(receipt) = text(&receipts.join(name))? else {
            continue;
        };
        out.extend(
            session_spend::lines_from_receipt(&receipt)
                .into_iter()
                .filter_map(session_spend::parse),
        );
    }
    Ok(out)
}

/// The entries of `list`, the parking lot of the filed shift in `dir`, that have no decision file
/// of their own there.
///
/// # Errors
/// A record is there but cannot be read; the message names it.
pub fn unfiled(table: &LayoutTable, dir: &Path, list: &str) -> io::Result<Vec<Entry>> {
    // Most filed lists hold no entry, and the shift's own records take reading.
    if old_list::entries(list, &Shift::default()).is_empty() {
        return Ok(Vec::new());
    }
    let shift = Shift {
        name: live_name(table, dir)?,
        day: day(table, dir)?.unwrap_or_default(),
    };
    let titles: Vec<String> = decisions(table, dir)?
        .iter()
        .map(|(_, record)| decision::title(record))
        .collect();
    let mut entries = old_list::entries(list, &shift);
    entries.retain(|entry| !titles.iter().any(|title| entry.is_titled(title)));
    Ok(entries)
}

/// The same entries of the parking lot at `list`, each as the record it stands for, under the id it
/// goes by until it has a file of its own.
///
/// # Errors
/// As [`unfiled`].
pub fn listed(site: &Site, dir: &Path, list: &Path) -> io::Result<Vec<String>> {
    let Some(held) = text(list)? else {
        return Ok(Vec::new());
    };
    let shown = |path: &Path| path.display().to_string();
    let rel = relative(&shown(site.state().root()), &shown(list));
    let entries = unfiled(site.table(), dir, &held)?;
    Ok(entries
        .into_iter()
        .filter_map(|mut entry| {
            labels::set_keys(site, &mut entry.bullet);
            let id = entry.ids(&rel).next()?;
            record::set(&entry.record(), "id", &id)
        })
        .collect())
}
