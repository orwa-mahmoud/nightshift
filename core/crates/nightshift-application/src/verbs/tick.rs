//! `ns tick <number|id|label>`: tick one item of the selected shift's punch list once the closing
//! check finds its records there. Only its box changes; an item already ticked is said to be and
//! left, and a stopped or unknown item, a name more than one item answers to, or an item missing
//! its records or whose Reviewers voted against its work, is refused with the repair.
//! `--already-done` marks an open item of a paused shift, or of a shift that never armed, as
//! already done by the owner, and `--take-back` takes that mark back until the shift is archived.

use std::path::{Path, PathBuf};

use crate::crew::review_rounds;
use crate::crew::review_steps::Steps;
use crate::filing::shift_folder;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::project::workspace::workspace_root;
use crate::receipt::receipts;
use crate::record::revise::{attempted, Attempt, Revised};
use crate::shift::closing;
use crate::shift::shift_history;
use crate::system::clock;
use nightshift_domain::carry;
use nightshift_domain::item_closing;
use nightshift_domain::punch::{self, Item, ItemState};
use nightshift_domain::reviewers::Counted;
use nightshift_domain::shift_records::ShiftState;

const USAGE: &str = include_str!("../../usage/tick.txt");

pub fn run(args: &[String]) -> u8 {
    let Asked {
        project,
        shift,
        want,
        already_done,
        take_back,
    } = match parse(args) {
        Ok(asked) => asked,
        Err(code) => return code,
    };
    let workspace = match workspace_root(&project) {
        Ok(root) => root,
        Err(e) => {
            eprintln!("tick: {e}");
            return 2;
        }
    };
    let site = match Site::choose(&workspace, shift) {
        Ok(site) => site,
        Err(error) => {
            eprintln!("tick: {error}");
            return 2;
        }
    };
    let gave_up = format!(
        "tick: {} changed each time it was read; tick the item again",
        site.name("punch-list")
    );
    let work = if take_back {
        take_back_mark
    } else if already_done {
        mark_already_done
    } else {
        tick
    };
    attempted(gave_up, || Ok(work(&site, &want))).unwrap_or_else(|why| {
        eprintln!("{why}");
        2
    })
}

/// One try at ticking the item `want` names: the exit status, or again when somebody else wrote the
/// list meanwhile.
fn tick(site: &Site, want: &str) -> Attempt<u8> {
    let (item, file, text, nth) = match open_item(site, want) {
        Ok(open) => open,
        Err(code) => return Attempt::Done(code),
    };
    let lacks = closing::missing(site, &item);
    if let Some((votes, spent)) = voted_against(site, &item) {
        let id = &item.id;
        return Attempt::Done(refuse(
            &format!(
                "review the Reviewers of {} voted against its work: only {votes}",
                item.label
            ),
            &if spent {
                format!("no further review starts: settle what they found yourself, then run `ns integrate --item {id}`")
            } else {
                format!("have what they found fixed, then ask them again with `ns start-agent --item {id} --review`")
            },
        ));
    }
    if lacks.is_empty() {
        // A finding typed into the log while the item was open gets its file, and the item, now.
        if let Err(why) = crate::record::snags::draw(site) {
            eprintln!("tick: the snag log was not drawn again: {why}");
        }
        return write_tick(&file, &text, nth, &item);
    }
    for missing in &lacks {
        println!("refuse {} {}", missing.topic(), missing.reason());
        println!("repair {}", missing.repair());
    }
    Attempt::Done(2)
}

/// The vote against the work of `item`, and whether it was the last its plan allows, unless that
/// work went into the shift since.
fn voted_against(site: &Site, item: &Item) -> Option<(Counted, bool)> {
    let shift = site.selected_shift()?;
    let base = receipts::base(site, &item.label, Some(&item.id));
    let of = (&*shift, &*item.id);
    let votes = review_rounds::against(site, of, &base)?;
    let steps = Steps {
        site,
        item: &item.id,
    };
    (!steps.is_integrated()).then(|| (votes, review_rounds::spent(site, of, &base).is_some()))
}

/// The open item `want` names, the list it stands in, that list's text and the item's place there;
/// or the exit status once it is said why there is none.
fn open_item(site: &Site, want: &str) -> Result<(Item, PathBuf, String, usize), u8> {
    let file = site.path("punch-list").unwrap_or_default();
    let text = read_list(site, &file)?;
    let (nth, item) = the_one_named(site, &text, want)?;
    match item.state {
        ItemState::Ticked => {
            println!("already done: {} is already ticked", item.label);
            Err(0)
        }
        ItemState::Stopped => Err(refuse(
            &format!(
                "stopped {} was closed as stopped at its hard budget",
                item.label
            ),
            "leave it stopped: a spent hard budget closes an item as stopped, never as ticked",
        )),
        ItemState::Open => {
            if !punch::item_is_open_work(&text, nth, &item) {
                return Err(refuse(
                    &item_closing::closed_without_work(&item.label),
                    item_closing::LEAVE_CLOSED,
                ));
            }
            Ok((item, file, text, nth))
        }
    }
}

/// The punch list at `file`, or the refusal already printed.
fn read_list(site: &Site, file: &Path) -> Result<String, u8> {
    let text = is_plain_file(file)
        .then(|| crate::shift::punch_file::read(file).ok())
        .flatten();
    let Some(text) = text else {
        if let Some(damage) = crate::shift::punch_file::unread(file) {
            let name = site.name("punch-list");
            return Err(refuse(
                &format!("item {name} cannot be read: {}", damage.why),
                damage.repair,
            ));
        }
        return Err(refuse(
            &format!("item no punch list at {}", site.name("punch-list")),
            "start a shift with Start, which writes the shift's punch list",
        ));
    };
    Ok(text)
}

/// The one item `want` names, with its place in the list, or the refusal already printed: no item,
/// or more than one, answers to it.
fn the_one_named(site: &Site, text: &str, want: &str) -> Result<(usize, Item), u8> {
    let named = punch::items_named(text, want);
    if named.len() > 1 {
        let each: Vec<String> = named
            .iter()
            .map(|(_, item)| {
                let shares_id = named.iter().filter(|(_, i)| i.id == item.id).count() > 1;
                id_or_label(item, shares_id)
            })
            .collect();
        return Err(refuse(
            &format!(
                "item {want} names more than one item in {}: {}",
                crate::shift::punch_file::items_name(site),
                each.join(", ")
            ),
            &format!(
                "name the one you mean by its id or its whole label: {}",
                each.join(", ")
            ),
        ));
    }
    let Some((nth, item)) = named.into_iter().next() else {
        return Err(refuse(
            &format!(
                "item no item {want} in {}",
                crate::shift::punch_file::items_name(site)
            ),
            &format!(
                "name an open item by its number, its id or its whole label: {}",
                open_names(text)
            ),
        ));
    };
    Ok((nth, item))
}

/// What the command line names: the item, and the shift and project it is looked for in.
struct Asked {
    project: PathBuf,
    shift: Option<String>,
    want: String,
    already_done: bool,
    take_back: bool,
}

/// What the arguments ask for, or the exit status of a usage error.
fn parse(args: &[String]) -> Result<Asked, u8> {
    let mut project = super::default_project();
    let mut shift: Option<String> = None;
    let mut want: Option<String> = None;
    let mut already_done = false;
    let mut take_back = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--already-done" => {
                already_done = true;
                i += 1;
            }
            "--take-back" => {
                take_back = true;
                i += 1;
            }
            flag @ ("--project" | "--shift") => {
                let Some(value) = args.get(i + 1) else {
                    eprintln!("tick: {flag} needs a value");
                    return Err(1);
                };
                if flag == "--shift" {
                    shift = Some(value.clone());
                } else {
                    project = PathBuf::from(value);
                }
                i += 2;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return Err(1);
            }
            other if want.is_none() => {
                want = Some(other.to_owned());
                i += 1;
            }
            other => {
                eprintln!("tick: unknown argument: {other}");
                return Err(1);
            }
        }
    }
    // An empty name would match every item that lacks an id or a number.
    let Some(want) = want.filter(|w| !w.is_empty()) else {
        eprintln!("tick: name the item by its number, its id or its whole label");
        return Err(1);
    };
    if already_done && take_back {
        eprintln!("tick: --already-done and --take-back cannot be used together");
        return Err(1);
    }
    Ok(Asked {
        project,
        shift,
        want,
        already_done,
        take_back,
    })
}

/// The live folder of the shift `site` selects.
fn live_dir(site: &Site) -> Option<PathBuf> {
    let name = site.selected_shift()?;
    crate::rules::profile::shift_folder(site, &name)
}

/// Why the owner cannot mark or take back an item of this shift; `None` when they can.
fn owner_may_not(site: &Site, take_back: bool) -> Option<(String, String)> {
    if site.parent_shift().is_some() {
        return Some((
            "only a shift's own item is marked, never one of its agents".into(),
            "name the shift, not one of its agents".into(),
        ));
    }
    let Some(live) = live_dir(site) else {
        return Some((
            "no shift is selected".into(),
            "name the paused shift with --shift".into(),
        ));
    };
    if let Some(who) = shift_folder::at_work(site, &live) {
        return Some((
            who.clone(),
            "wait until nobody works on the shift, then mark the item again".into(),
        ));
    }
    match shift_history::state(site) {
        ShiftState::Armed => Some((
            "the shift is at work".into(),
            "stop it first, then mark an open item as already done".into(),
        )),
        ShiftState::Ended if !take_back => Some((
            "the shift is finished".into(),
            "archive it, or take back a mark if one of its items was marked".into(),
        )),
        ShiftState::Ended | ShiftState::Stopped | ShiftState::NotArmed => None,
    }
}

/// The item `want` names, the list it stands in and that list's text.
fn named_item(site: &Site, want: &str) -> Result<(Item, PathBuf, String, usize), u8> {
    let file = site.path("punch-list").unwrap_or_default();
    let text = read_list(site, &file)?;
    let (nth, item) = the_one_named(site, &text, want)?;
    Ok((item, file, text, nth))
}

/// The number a log line names the item by: its number, else its id.
fn item_token(item: &Item) -> String {
    let number = punch::item_number(&item.label);
    if number.is_empty() {
        item.id.clone()
    } else {
        number.to_owned()
    }
}

/// Mark the open item `want` as already done by the owner.
fn mark_already_done(site: &Site, want: &str) -> Attempt<u8> {
    if let Some((why, repair)) = owner_may_not(site, false) {
        return Attempt::Done(refuse(&why, &repair));
    }
    let (item, file, text, nth) = match named_item(site, want) {
        Ok(found) => found,
        Err(code) => return Attempt::Done(code),
    };
    if item.state == ItemState::Ticked {
        println!("already done: {} is already ticked", item.label);
        return Attempt::Done(0);
    }
    if item.state == ItemState::Stopped {
        return Attempt::Done(refuse(
            &format!(
                "stopped {} was closed as stopped at its hard budget",
                item.label
            ),
            "leave it stopped: a spent hard budget closes an item as stopped, never as ticked",
        ));
    }
    let all = carry::blocks(&text);
    if all
        .iter()
        .find(|b| punch::names(&b.label, &b.id, want))
        .is_some_and(|b| item_closing::owner_marked(&b.body()))
    {
        println!(
            "already done: {} was marked already done by the owner",
            item.label
        );
        return Attempt::Done(0);
    }
    if punch::item_is_closed(&text, nth) {
        return Attempt::Done(refuse(
            &format!("{} was closed without being worked", item.label),
            "leave it closed: Archive closed it, and that closing is not taken back here",
        ));
    }
    match crate::shift::punch_file::mark_already_done(&file, want, &clock::today()) {
        Ok(Some(label)) => {
            let token = item_token(&item);
            if let Err(code) = kept_with_the_mark(
                site,
                &file,
                &format!("item {token} closed as already done by the owner"),
            ) {
                return Attempt::Done(code);
            }
            println!("marked {label} as already done by the owner");
            Attempt::Done(0)
        }
        Ok(None) => Attempt::Done(refuse(
            &format!("{} cannot be marked", item.label),
            "name an open item of the paused shift",
        )),
        Err(why) => {
            eprintln!("tick: {why}");
            Attempt::Done(2)
        }
    }
}

/// Take back the owner's mark of the item `want`.
fn take_back_mark(site: &Site, want: &str) -> Attempt<u8> {
    if let Some((why, repair)) = owner_may_not(site, true) {
        return Attempt::Done(refuse(&why, &repair));
    }
    let (item, file, text, _) = match named_item(site, want) {
        Ok(found) => found,
        Err(code) => return Attempt::Done(code),
    };
    let all = carry::blocks(&text);
    if !all
        .iter()
        .find(|b| punch::names(&b.label, &b.id, want))
        .is_some_and(|b| item_closing::owner_marked(&b.body()))
    {
        return Attempt::Done(refuse(
            &format!("{} was not marked already done by the owner", item.label),
            "take back only a mark the owner made on a paused shift",
        ));
    }
    match crate::shift::punch_file::take_back_mark(&file, want) {
        Ok(Some(label)) => {
            let token = item_token(&item);
            if let Err(code) = kept_with_the_mark(
                site,
                &file,
                &format!("item {token} taken back from already done"),
            ) {
                return Attempt::Done(code);
            }
            println!("took back the mark of {label}");
            Attempt::Done(0)
        }
        Ok(None) => Attempt::Done(refuse(
            &format!("{} was not marked already done by the owner", item.label),
            "take back only a mark the owner made on a paused shift",
        )),
        Err(why) => {
            eprintln!("tick: {why}");
            Attempt::Done(2)
        }
    }
}

/// Tick the `nth` item of the list that read as `text`, and say so. One that somebody else wrote
/// since is left as they wrote it.
fn write_tick(file: &std::path::Path, text: &str, nth: usize, item: &Item) -> Attempt<u8> {
    let ticked = punch::with_item_ticked(text, nth);
    match crate::shift::punch_file::put(file, text, &ticked) {
        Ok(Revised::Done) => {}
        Ok(Revised::Changed) => return Attempt::Again,
        Err(e) => {
            eprintln!("tick: {} was not written: {e}", file.display());
            return Attempt::Done(2);
        }
    }
    println!("ticked {}", item.label);
    Attempt::Done(0)
}

/// The open items as a person names them: each one's number, else its id, else its label.
fn open_names(text: &str) -> String {
    let names: Vec<String> = punch::items(text)
        .into_iter()
        .enumerate()
        .filter(|(nth, i)| punch::item_is_open_work(text, *nth, i))
        .map(|(_, i)| {
            let number = punch::item_number(&i.label);
            if !number.is_empty() {
                number.to_owned()
            } else if !i.id.is_empty() {
                i.id
            } else {
                i.label
            }
        })
        .collect();
    if names.is_empty() {
        "none is open".to_owned()
    } else {
        names.join(", ")
    }
}

/// The item's id, else its whole label: what tells it from the others, unless a list edited by
/// hand gives another item the same label or number. An id it shares tells nothing.
fn id_or_label(item: &Item, shares_id: bool) -> String {
    if item.id.is_empty() || shares_id {
        item.label.clone()
    } else {
        item.id.clone()
    }
}

/// Bring the home page up to date and append `line` to the shift log.
fn kept_with_the_mark(site: &Site, file: &Path, line: &str) -> Result<(), u8> {
    if let Err(e) = crate::shift::punch_file::home(file) {
        eprintln!("tick: the home page was not written: {e}");
        return Err(2);
    }
    if let Err(e) = crate::shift::shift_log::append(site, line) {
        eprintln!("tick: the shift log was not written: {e}");
        return Err(2);
    }
    Ok(())
}

fn refuse(what: &str, repair: &str) -> u8 {
    println!("refuse {what}\nrepair {repair}");
    2
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn a_list_the_owner_edited_meanwhile_keeps_their_edit() {
        let dir = std::env::temp_dir().join(format!("ns-tick-meanwhile-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("the folder is made");
        let file = dir.join("punch-list.md");
        let read = "## Items\n\n- [ ] **1. One.**\n";
        let edited = format!("{read}- [ ] **2. Two.**\n");
        fs::write(&file, &edited).expect("the list is written");
        let item = punch::items(read).remove(0);
        assert_eq!(write_tick(&file, read, 0, &item), Attempt::Again);
        assert_eq!(fs::read_to_string(&file).expect("the list"), edited);
        assert_eq!(write_tick(&file, &edited, 0, &item), Attempt::Done(0));
        fs::remove_dir_all(&dir).expect("the folder is removed");
    }
}
