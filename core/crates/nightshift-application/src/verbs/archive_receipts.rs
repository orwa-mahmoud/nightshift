//! `ns archive-receipts`: file a shift into its archive folder, laid out the way it was live.

mod parts;
mod target;
mod whole;
mod worktrees;

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::archive::review_label;
use nightshift_domain::item_closing::Closing;
use nightshift_domain::state_kind::{refuse_message, StateKind};
use nightshift_infra::archive_filing::{Fatal, Filing};
use nightshift_infra::filed_copies::Copies;
use nightshift_infra::site::Site;
use nightshift_infra::state_dir::is_plain_file;
use nightshift_infra::workspace::{no_records, WorkspaceError};
use nightshift_infra::{
    archive_journal, control, gate_usage, history, lock, prefs, punch_file, receipts, records,
    shift_history, state_dir, work_target,
};

use parts::open_count;
use target::{filed, Target};
use whole::{file, not_begun, recover_records, still_at_work};

pub(crate) use target::filing_id;
pub(super) use worktrees::{release_agents, release_shift_worktree};

const USAGE: &str = include_str!("../../usage/archive-receipts.txt");

pub(crate) const VERB: &str = "archive-receipts";

/// What the caller asked for.
struct Opts {
    project: PathBuf,
    run: Option<String>,
    date: String,
    retire: Vec<String>,
    carry: bool,
    /// The open items to close instead of making drafts of them, each by its id or its label.
    close: Vec<(String, Closing)>,
    /// Give every filed folder that has no history entry one, and do nothing else.
    index_missing: bool,
}

/// One `--close` value, `<item>=already-done` or `<item>=not-needed`.
fn closing(value: &str) -> Result<(String, Closing), u8> {
    value
        .rsplit_once('=')
        .filter(|(item, _)| !item.trim().is_empty())
        .and_then(|(item, key)| Some((item.trim().to_owned(), Closing::of(key)?)))
        .ok_or_else(|| {
            let [done, not] = Closing::ALL.map(Closing::key);
            fail(
                &format!("--close takes ITEM={done} or ITEM={not}, not {value}"),
                1,
            )
        })
}

fn fail(message: &str, code: u8) -> u8 {
    eprintln!("{VERB}: {message}");
    code
}

fn parse(args: &[String]) -> Result<Opts, u8> {
    let mut o = Opts {
        project: super::default_project(),
        run: None,
        date: String::new(),
        retire: Vec::new(),
        carry: false,
        close: Vec::new(),
        index_missing: false,
    };
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        let value = || {
            args.get(i + 1)
                .cloned()
                .ok_or_else(|| fail(&format!("{a} needs a value"), 1))
        };
        match a {
            "--project" => o.project = PathBuf::from(value()?),
            "--shift" => o.run = Some(value()?),
            "--date" => o.date = value()?,
            "--retire" => {
                let v = value()?;
                if v.is_empty() || v.contains('/') || v.starts_with('.') {
                    return Err(fail(
                        &format!("--retire takes a record name, not a path: {v}"),
                        1,
                    ));
                }
                o.retire.push(v);
            }
            "--close" => o.close.push(closing(&value()?)?),
            "--carry-forward" => {
                o.carry = true;
                i += 1;
                continue;
            }
            "--index-missing" => {
                o.index_missing = true;
                i += 1;
                continue;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return Err(1);
            }
            _ => return Err(fail(&format!("unknown argument: {a}"), 1)),
        }
        i += 2;
    }
    if !o.close.is_empty() && !o.carry {
        return Err(fail("--close goes with --carry-forward", 1));
    }
    Ok(o)
}

fn date_ok(d: &str) -> bool {
    let b = d.as_bytes();
    b.len() == 10
        && b.iter().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                *c == b'-'
            } else {
                c.is_ascii_digit()
            }
        })
}

/// The workspace resolved and its state checked, with no shift chosen.
fn open_workspace(o: &Opts) -> Result<Site, u8> {
    let cannot = || fail(&format!("cannot cd to {}", o.project.display()), 1);
    if !o.project.is_dir() {
        return Err(cannot());
    }
    let ws = match control::resolve(&o.project) {
        Ok(r) => r.workspace,
        Err(WorkspaceError::Project(_)) => return Err(cannot()),
        Err(e) => return Err(fail(&e.to_string(), 2)),
    };
    match state_dir::kind(&ws) {
        k @ (StateKind::Malformed | StateKind::Future) => {
            return Err(fail(&refuse_message(k), 2));
        }
        StateKind::Absent => return Err(fail(&no_records(&ws), 2)),
        _ => {}
    }
    Site::open(&ws, None).map_err(|e| fail(&e.to_string(), 2))
}

/// The site to file: the workspace resolved, its state checked, its run chosen.
fn open_site(o: &Opts) -> Result<Site, u8> {
    let site = open_workspace(o)?;
    if !site.keeps_shifts() {
        return Ok(site);
    }
    let ws = site.workspace().to_path_buf();
    Site::choose(&ws, o.run.clone()).map_err(|e| fail(&e, 2))
}

fn shift_id_of(site: &Site) -> String {
    site.path("ended")
        .and_then(|p| records::field(&p, "shiftId"))
        .filter(|id| !id.is_empty())
        .or_else(|| work_target::policy_shift_id(site))
        .unwrap_or_default()
}

fn index_after_filing(site: &Site, run: &str, shift_id: &str) {
    if let Err(e) = history::after_filing(site, run, shift_id) {
        eprintln!("{VERB}: the history entry was not written: {e}");
        eprintln!("{VERB}: the shift is filed. Then run: ns {VERB} --index-missing");
    }
}

fn index_missing(o: &Opts) -> u8 {
    let site = match open_workspace(o) {
        Ok(s) => s,
        Err(code) => return code,
    };
    match history::write_missing(&site) {
        Ok(written) => {
            if written.is_empty() {
                println!("{VERB}: every filed folder already has its history entry");
            } else {
                for folder in written {
                    println!("{folder}");
                }
            }
            0
        }
        Err(e) => fail(&format!("the history index was not written: {e}"), 2),
    }
}

/// Items worked while no hook ran are read back first, so the filed pages carry their figures.
fn rebuild(site: &Site) {
    let Some(held) = site
        .path("lock")
        .and_then(|l| lock::PidLock::acquire(&l, 10))
    else {
        eprintln!("{VERB}: usage not rebuilt: the accounting lock is busy");
        return;
    };
    if gate_usage::rebuild_unhooked(site).is_err() {
        eprintln!("{VERB}: usage not rebuilt from the session transcript");
    }
    drop(held);
}

fn exists_or_link(p: &Path) -> bool {
    p.exists() || fs::symlink_metadata(p).is_ok()
}

fn fatal((code, message): Fatal) -> u8 {
    eprintln!("{message}");
    code
}

fn report(f: &Filing, retire: &[String], lines: &[String]) {
    let unmatched: Vec<&String> = retire.iter().filter(|w| !f.filed.contains(w)).collect();
    if !unmatched.is_empty() {
        eprintln!("{VERB}: refused to retire — this shift filed no such record:");
        for w in unmatched {
            eprintln!("  {w}");
        }
    }
    if !f.kept.is_empty() {
        eprintln!("{VERB}: kept in live storage:");
        for k in &f.kept {
            eprintln!("{k}");
        }
    }
    if f.copied != 0 || f.removed != 0 || !lines.is_empty() {
        println!("{}", f.group.display());
        if f.removed != 0 {
            println!(
                "{VERB}: retired {} closed record(s) from live storage",
                f.removed
            );
        }
    }
    for l in lines {
        println!("{l}");
    }
}

fn filing(site: &Site, t: &Target, rotate: bool, retire: &[String]) -> Result<Filing, u8> {
    let root = site.state().root();
    let copies = Copies::read(site.path("filed-copies"), root).map_err(|e| {
        fail(
            &format!("the notes of what was copied before cannot be read: {e}"),
            2,
        )
    })?;
    Ok(Filing {
        src: receipts::dir(site),
        dest: t.group.join(filed(site, "receipts")),
        group: t.group.clone(),
        ns: root.to_path_buf(),
        copies,
        rotate,
        retire: retire.to_vec(),
        ticked: receipts::item_names(site, true),
        filed: Vec::new(),
        kept: Vec::new(),
        copied: 0,
        removed: 0,
    })
}

/// The label a review file's Filed pointer gives this shift's folder.
fn label(site: &Site, t: &Target) -> String {
    let group_name = t
        .group
        .file_name()
        .map_or_default(|n| n.to_string_lossy().into_owned());
    review_label(
        &group_name,
        &t.shift_id,
        &prefs::pref(site, "archive", "layout"),
    )
}

/// `ns archive-receipts [--project DIR] [--shift NAME] [--date YYYY-MM-DD] [--retire NAME]...
/// [--carry-forward [--close ITEM=already-done|not-needed]...] [--index-missing]`.
pub fn run(args: &[String]) -> u8 {
    let o = match parse(args) {
        Ok(o) => o,
        Err(code) => return code,
    };
    if o.index_missing {
        return index_missing(&o);
    }
    let site = match open_site(&o) {
        Ok(s) => s,
        Err(code) => return code,
    };
    let run_name = site.selected_shift().unwrap_or_default();
    let shift_id = shift_id_of(&site);
    match file(&site, &o) {
        Ok(()) => {
            index_after_filing(&site, &run_name, &shift_id);
            if let Some(run) = site
                .selected_shift()
                .filter(|_| !shift_history::paused(&site))
            {
                super::clean::after(site.workspace(), &run, super::clean::After::Archive);
            }
            0
        }
        Err(code) => code,
    }
}

/// Why nothing of the shift is filed: it is paused, and its owner did not ask to file it for good.
/// Every record stays in its folder, the finished ones too, for the shift to go on from. A filing
/// of the whole shift that was begun was asked for.
fn stays_whole(site: &Site, o: &Opts) -> Option<String> {
    let run = site.selected_shift().unwrap_or_default();
    if o.carry || !shift_history::paused(site) {
        return None;
    }
    match archive_journal::of(site, &run) {
        Some(begun) if begun.whole => return None,
        // Of a filing of its closed records alone nothing more is wanted.
        Some(_) => archive_journal::close(site, &run),
        None => {}
    }
    let punch = site.path("punch-list").unwrap_or_default();
    let (open, halted) = open_count(&punch).unwrap_or_default();
    let mut left = Vec::new();
    if open > 0 {
        left.push(format!("{open} open"));
    }
    if halted > 0 {
        left.push(format!("{halted} stopped at the budget"));
    }
    let left = if left.is_empty() {
        "its items unread".to_owned()
    } else {
        format!("items left: {}", left.join(", "))
    };
    let (name, flag) = if run.is_empty() {
        ("the shift".to_owned(), String::new())
    } else {
        (run.clone(), format!(" --shift {run}"))
    };
    Some(format!(
        "nothing filed: {name} is paused, {left}. Its folder stays whole, and Start resumes it. To file it for good, with that work carried to the project: ns {VERB}{flag} --carry-forward"
    ))
}

/// Whether this archive resumes one that already wrote the run's page. That page was written
/// from all the run's records; by now some have left, and a page written again would list fewer.
fn resumed_page(site: &Site, run: &str, t: &Target) -> bool {
    archive_journal::of(site, run).is_some()
        && site.path("shift-page").is_some_and(|live| {
            let filed = live.strip_prefix(site.state().root()).map_or_else(
                |_| t.group.clone(),
                |rel| {
                    t.group.join(nightshift_domain::layout::filed_rel(
                        &nightshift_infra::paths::shown(rel),
                    ))
                },
            );
            is_plain_file(&live) || is_plain_file(&filed)
        })
}

/// Note that the archive of an ended shift has started, before its first record moves, so one
/// that is cut short can be told from one never asked for and resumed as the same archive.
fn note_started(site: &Site, run: &str, t: &Target, date: &str, (o, whole): (&Opts, bool)) {
    let noted = archive_journal::open(
        site,
        &archive_journal::Journal {
            whole,
            leftover: false,
            run: run.to_owned(),
            shift_id: t.shift_id.clone(),
            dest: t
                .group
                .strip_prefix(site.state().root())
                .unwrap_or(&t.group)
                .to_string_lossy()
                .replace('\\', "/"),
            date: date.to_owned(),
            retire: o.retire.clone(),
            carry: o.carry,
            close: o.close.clone(),
            started: nightshift_infra::clock::local_now(nightshift_infra::clock::Precision::Minute),
        },
    );
    if let Err(e) = noted {
        eprintln!("{VERB}: the archive was not noted as started, so it cannot be resumed if it is cut short: {e}");
    }
}

/// The date the shift is filed under: the one asked for, else today.
fn filing_date(o: &Opts) -> Result<String, u8> {
    let date = if o.date.is_empty() {
        nightshift_infra::clock::today()
    } else {
        o.date.clone()
    };
    if !date_ok(&date) {
        return Err(fail("--date must be YYYY-MM-DD", 1));
    }
    Ok(date)
}

/// Nobody may still be at work in a shift that is filed whole, and its records are recovered first.
fn ready_to_rotate(
    site: &Site,
    run: &str,
    o: &Opts,
    begun: Option<&archive_journal::Journal>,
) -> Result<(), u8> {
    if let Some(who) = still_at_work(site, run) {
        return Err(not_begun(run, &who, o, begun.is_some()));
    }
    recover_records(site, run, begun)?;
    // One already begun may have moved its list, and what it was asked to close was looked at then.
    if begun.is_none() {
        check_closings(o, &punch_file::text(site))?;
    }
    Ok(())
}

/// Every item to close is one of the list `text`, so nothing is filed on a name that fits none.
fn check_closings(o: &Opts, text: &str) -> Result<(), u8> {
    for (item, _) in &o.close {
        punch_file::names_one(text, item).map_err(|why| fail(&why, 2))?;
    }
    Ok(())
}
