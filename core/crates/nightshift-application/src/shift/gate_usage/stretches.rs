//! Giving a stretch of the Coordinator's work to the item it was worked for, also when that item's
//! receipt is written only when the work is over. `nightshift_domain::stretch` holds the rules.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use nightshift_domain::punch;
use nightshift_domain::receipt_sessions::authored;
use nightshift_domain::session_words::shift_of;
use nightshift_domain::stretch::{self, First};

use super::{marks_text, row::session_end, session_row};
use crate::host::usage;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::receipt::receipt_ledger;
use crate::receipt::receipts;
use crate::system::write;

const FIRST_WRITTEN: &str = "first-written.tsv";
/// The totals when the receipt of the item in hand was last written: `at`, its label, the total, the
/// host totals, whether that was the writing that took it up, and the receipt's own time.
const LAST_WRITTEN: &str = "last-written";
/// The writing that took an item up says when its work began; only one after it says when it ended.
const TOOK_UP: &str = "took-up";
const AGAIN: &str = "again";

fn file(site: &Site, name: &str) -> io::Result<PathBuf> {
    let file = usage::dir(site)
        .ok_or_else(|| io::Error::other("no usage folder"))?
        .join(name);
    if file.is_link() {
        return Err(io::Error::other(format!("{} is a link", file.display())));
    }
    Ok(file)
}

/// What the item's receipt says in the agent's own words; empty while it says nothing.
fn words(receipt: &Path) -> String {
    if receipts::is_written(receipt) {
        fs::read(receipt).map_or_default(|text| authored(&String::from_utf8_lossy(&text)))
    } else {
        String::new()
    }
}

fn kept(site: &Site) -> io::Result<Option<Vec<First>>> {
    let file = file(site, FIRST_WRITTEN)?;
    if !is_plain_file(&file) {
        return Ok(None);
    }
    Ok(Some(stretch::read(&fs::read_to_string(file)?)))
}

fn keep(site: &Site, all: &[First]) -> io::Result<()> {
    let text: String = all.iter().map(|one| one.line() + "\n").collect();
    write::replace(&file(site, FIRST_WRITTEN)?, &text)
}

/// Whether another agent of the shift has a session in the receipt: its work is on record already.
fn worked_by_another(site: &Site, receipt: &Path) -> bool {
    let own = site.selected_shift().unwrap_or_default();
    receipt_ledger::session_data(receipt)
        .unwrap_or_default()
        .lines()
        .map(shift_of)
        .any(|by| !by.is_empty() && by != own)
}

/// Add to `all` each item whose receipt is there for the first time, and each of `closed`, and give
/// the places of those that ask for a stretch of their own, which only a record already `watched`
/// can say.
fn add_new(site: &Site, all: &mut Vec<First>, closed: &[String], watched: bool) -> Vec<usize> {
    let held = crate::crew::agents::held_items(site, &site.selected_shift().unwrap_or_default());
    let mut fresh = Vec::new();
    let list = crate::shift::punch_file::text(site);
    for (nth, item) in punch::items(&list).into_iter().enumerate() {
        if all.iter().any(|one| one.label == item.label) || held.contains(&item.id) {
            continue;
        }
        let receipt = receipts::path(site, &item.label, Some(item.id.as_str()));
        let says = words(&receipt);
        let is_closed = closed.contains(&item.label);
        if says.is_empty() && !is_closed {
            continue;
        }
        let is_new = is_closed || punch::item_is_open_work(&list, nth, &item);
        let asks = watched && is_new && !worked_by_another(site, &receipt);
        if asks {
            fresh.push(all.len());
        }
        all.push(First {
            label: item.label,
            stretch: 0,
            settled: !asks,
            words: if asks { says } else { String::new() },
            later: None,
        });
    }
    fresh
}

/// Remember each item whose receipt was written for the first time since the last look, with the
/// stretch it was written in, and each of `closed`, ticked with no receipt at all. What was there
/// when the record begins is known, and says nothing.
///
/// # Errors
/// A record could not be read or written.
pub(super) fn note(site: &Site, closed: &[String]) -> io::Result<()> {
    let before = kept(site)?;
    let watched = before.is_some();
    let mut all = before.unwrap_or_default();
    let known = all.len();
    let fresh = add_new(site, &mut all, closed, watched);
    if !fresh.is_empty() {
        split_at_last_writing(site, &mut all)?;
        let next = usage::mark_count(site) + 1;
        for n in fresh {
            all[n].stretch = next;
        }
    }
    if !watched || all.len() > known {
        keep(site, &all)?;
    }
    remember_writing(site, &all)
}

/// A later writing of the item in hand's own receipt, in the stretch still open, may be where its
/// work ended and the next item's began: the stretch is closed there, and [`settle`] says whose the
/// rest is.
fn split_at_last_writing(site: &Site, all: &mut [First]) -> io::Result<()> {
    let file = file(site, LAST_WRITTEN)?;
    if !is_plain_file(&file) {
        return Ok(());
    }
    let text = fs::read_to_string(&file)?;
    let cells: Vec<&str> = text.trim_end_matches('\n').split('\t').collect();
    let [at, owner, total, hosts, AGAIN, written] = cells[..] else {
        return Ok(());
    };
    let Ok(at) = at.parse::<i64>() else {
        return Ok(());
    };
    let measured = !total.is_empty() || usage::total(site).is_none_or(|now| now.is_empty());
    if usage::active(site).as_deref() != Some(owner)
        || usage::last_mark_at(site).is_none_or(|last| at <= last)
        || !measured
        || written_at(site, owner).as_deref() != Some(written)
    {
        return Ok(());
    }
    usage::mark(site, owner, "switch", Some(at), Some(total), Some(hosts))?;
    session_row(site, owner, session_end(site, owner));
    if let Some(one) = all.iter_mut().find(|one| one.label == owner) {
        let says = words(&receipts::path(site, owner, None));
        one.later = Some((usage::mark_count(site), says));
    }
    Ok(())
}

/// When the item's receipt was last written, as the file system tells it.
fn written_at(site: &Site, label: &str) -> Option<String> {
    let when = fs::metadata(receipts::path(site, label, None))
        .and_then(|m| m.modified())
        .ok()?;
    let since = when.duration_since(UNIX_EPOCH).ok()?;
    Some(since.as_nanos().to_string())
}

/// Keep where the totals stand when the item in hand's receipt was written again.
fn remember_writing(site: &Site, all: &[First]) -> io::Result<()> {
    let Some(owner) = usage::active(site) else {
        return Ok(());
    };
    if !all.iter().any(|one| one.label == owner) {
        return Ok(());
    }
    let Some(written) = written_at(site, &owner) else {
        return Ok(());
    };
    let file = file(site, LAST_WRITTEN)?;
    let before = if is_plain_file(&file) {
        fs::read_to_string(&file)?
    } else {
        String::new()
    };
    let cells: Vec<&str> = before.trim_end_matches('\n').split('\t').collect();
    let known = cells.get(1) == Some(&owner.as_str());
    if known && cells.last() == Some(&written.as_str()) {
        return Ok(());
    }
    let which = if known { AGAIN } else { TOOK_UP };
    let line = format!(
        "{}\t{owner}\t{}\t{}\t{which}\t{written}\n",
        crate::system::clock::epoch_now(),
        usage::total(site).unwrap_or_default(),
        usage::host_totals(site).unwrap_or_default()
    );
    write::replace(&file, &line)
}

/// Whether somebody took the item up: its receipt says something in an agent's own words. The time
/// of one nobody took up is the next item's.
pub(super) fn taken_up(site: &Site, label: &str) -> bool {
    receipts::is_written(&receipts::path(site, label, None))
}

/// Give the item `label`, just ticked, the stretch its receipt was first written in when that
/// receipt was finished from the start. When the item that holds the stretch may have been worked in
/// it as well, the two cannot be told apart, and this one says which it is counted with.
///
/// # Errors
/// A record could not be read or written.
pub(super) fn settle(site: &Site, label: &str) -> io::Result<()> {
    let mut all = kept(site)?.unwrap_or_default();
    let Some(at) = all
        .iter()
        .position(|one| one.label == label && !one.settled)
    else {
        return Ok(());
    };
    all[at].settled = true;
    keep(site, &all)?;
    let first = &all[at];
    let tick = usage::mark_count(site);
    let receipt = receipts::path(site, label, None);
    if first.stretch == tick || !first.was_whole(&words(&receipt)) {
        return Ok(());
    }
    let own = site.selected_shift().unwrap_or_default();
    let generation = super::row::generation(site);
    let checkpoint = format!("{generation}:{}", first.stretch);
    let list = crate::shift::punch_file::text(site);
    for (nth, item) in punch::items(&list).into_iter().enumerate() {
        if item.label == label {
            continue;
        }
        let from = receipts::path(site, &item.label, Some(item.id.as_str()));
        let data = receipt_ledger::session_data(&from)?;
        let Some(line) = stretch::closed_at(&data, &checkpoint, &own) else {
            continue;
        };
        let over = !punch::item_is_open_work(&list, nth, &item)
            && all.iter().any(|one| {
                one.label == item.label && one.over_before(first.stretch, &words(&from))
            });
        if !over {
            return count_with(site, label, &item.label);
        }
        return give(
            site,
            (&item.label, &from, &data, line),
            (label, &receipt),
            first.stretch,
        );
    }
    Ok(())
}

/// Let an item whose tick closed nothing of its own, ticked in one step with the item before it, say
/// that it is counted with that one.
///
/// # Errors
/// A record could not be read or written.
pub(super) fn never_nought(site: &Site, label: &str) -> io::Result<()> {
    let data = receipt_ledger::session_data(&receipts::path(site, label, None))?;
    let marks = marks_text(site);
    let before = marks.lines().rev().nth(1).unwrap_or("");
    let with = before.split('\t').nth(1).unwrap_or("");
    let item = punch::items(&crate::shift::punch_file::text(site))
        .iter()
        .any(|item| item.label == with && item.label != label);
    if data.trim().is_empty()
        || !stretch::is_nothing(&data)
        || stretch::counted_with(&data).is_some()
        || !item
    {
        return Ok(());
    }
    // The item before may itself be counted with another: the figure is that one's.
    let holder = receipt_ledger::session_data(&receipts::path(site, with, None))?;
    let holder = holder.lines().last().and_then(stretch::counted_with);
    count_with(site, label, holder.as_deref().unwrap_or(with))
}

/// Let the item `label`'s last session say that its work is counted with the item `with`.
///
/// # Errors
/// The receipt could not be written.
fn count_with(site: &Site, label: &str, with: &str) -> io::Result<()> {
    let receipt = receipts::path(site, label, None);
    let data = receipt_ledger::session_data(&receipt)?;
    let data = data.trim_end_matches('\n');
    let (rest, last) = data.rsplit_once('\n').unwrap_or(("", data));
    if last.is_empty() {
        return Ok(());
    }
    let line = stretch::counted(last, with);
    receipt_ledger::replace_sessions(&receipt, label, stretch_text(rest, &line).as_str())
}

fn stretch_text(rest: &str, line: &str) -> String {
    if rest.is_empty() {
        line.to_owned()
    } else {
        format!("{rest}\n{line}")
    }
}

/// Move a session from the item it was recorded on to the one it was worked for, with its mark and
/// its turns.
fn give(
    site: &Site,
    (was, from, data, line): (&str, &Path, &str, &str),
    (label, receipt): (&str, &Path),
    mark: usize,
) -> io::Result<()> {
    write::replace(
        &file(site, nightshift_domain::layout::MARKS_FILE)?,
        &stretch::relabelled(&marks_text(site), mark, label),
    )?;
    usage::turns_give(site, mark, was, label)?;
    let line = nightshift_domain::receipt_sessions::set_turns(
        line,
        nightshift_domain::session_words::extra(line, "checkpoint"),
        &usage::turns_for(site, label, &mark.to_string()),
        "",
    );
    // The item it belongs to first: a write that stops in between leaves the session on both, where
    // it is seen, and never on none.
    let own = receipt_ledger::session_data(receipt)?;
    receipt_ledger::replace_sessions(receipt, label, &stretch::with_line(&own, &line))?;
    let left: Vec<&str> = data
        .lines()
        .filter(|one| {
            nightshift_domain::session_words::extra(one, "checkpoint")
                != nightshift_domain::session_words::extra(&line, "checkpoint")
        })
        .collect();
    receipt_ledger::replace_sessions(from, was, &left.join("\n"))
}
