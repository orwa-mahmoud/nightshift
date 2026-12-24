//! `ns archive-receipts`: file a shift into its archive folder, laid out the way it was live.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use super::archive_final::{Whole, INCOMPLETE};
use super::is_link;
use nightshift_domain::archive::review_label;
use nightshift_domain::item_closing::Closing;
use nightshift_domain::punch::count_boxes;
use nightshift_domain::shift_records::{agent_dir_parts, AgentRole};
use nightshift_domain::state_kind::{refuse_message, StateKind};
use nightshift_infra::archive_files as files;
use nightshift_infra::archive_filing::{Fatal, Filing, Leaves};
use nightshift_infra::archive_journal;
use nightshift_infra::checkouts;
use nightshift_infra::filed_copies::Copies;
use nightshift_infra::site::Site;
use nightshift_infra::state_dir::{self, is_plain_file, is_plain_folder};
use nightshift_infra::workspace::{no_records, WorkspaceError};
use nightshift_infra::worktree_cleanup::{
    enabled, sweep, Fate, Looked, Swept, When, BUSY, SETTING,
};
use nightshift_infra::worktree_release::{release, Released};
use nightshift_infra::{
    archive, computer_use, control, decision_pages, drafts, gate_usage, lock, prefs, punch_file,
    receipts, receipts_index, records, shift_folder, shift_history, shift_page, unfinished,
    work_target,
};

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

/// The site to file: the workspace resolved, its state checked, its run chosen.
fn open_site(o: &Opts) -> Result<Site, u8> {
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
    Site::choose(&ws, o.run.clone()).map_err(|e| fail(&e, 2))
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

fn ended_field(site: &Site, key: &str) -> String {
    site.path("ended")
        .and_then(|e| records::field(&e, key))
        .unwrap_or_default()
}

fn rel(site: &Site, key: &str) -> String {
    site.layout().relative(key, "").unwrap_or_default()
}

/// Where the record `key` sits inside the shift's archive folder.
fn filed(site: &Site, key: &str) -> String {
    nightshift_domain::layout::filed_rel(&rel(site, key)).to_owned()
}

/// Every `.md` page under `group` that is not hidden, relative to it.
fn pages_under(group: &Path, only_md: bool) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![group.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
        {
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                stack.push(p);
            } else if e.file_type().is_ok_and(|t| t.is_file())
                && !name.starts_with('.')
                && (!only_md || Path::new(&name).extension().is_some_and(|x| x == "md"))
            {
                if let Ok(r) = p.strip_prefix(group) {
                    out.push(r.to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/"));
                }
            }
        }
    }
    out.sort();
    out
}

/// The shift's archive folder: the one a filing already begun was given, else the one the shift
/// claims now. A shift that has ended claims it under the site lock, so two shifts filed at once
/// never take one name.
fn destination(
    site: &Site,
    date: &str,
    shift_id: &str,
    (rotate, begun): (bool, Option<&archive_journal::Journal>),
) -> Result<PathBuf, u8> {
    if let Some(begun) = begun {
        return archive::state_path(site.state().root(), &begun.dest).ok_or_else(|| {
            fail(
                &format!(
                    "the filing of {} was begun into {}, which is not a plain folder inside {}/",
                    begun.run,
                    begun.dest,
                    site.records_name()
                ),
                2,
            )
        });
    }
    let _held = if rotate {
        Some(drafts::hold(site).map_err(|why| fail(&why, 2))?)
    } else {
        None
    };
    archive::group(site, date, shift_id).map_err(|_| fail(&archive::root_outside(site), 2))
}

/// Where this shift's records go and whose they are.
struct Target {
    shift_id: String,
    policy_id: String,
    group: PathBuf,
}

/// The id a filing of the shift files it under: the one a filing already begun took, else the one
/// its end record names when it is filed whole or its policy names none, else its policy's.
pub(crate) fn filing_id(
    site: &Site,
    rotate: bool,
    begun: Option<&archive_journal::Journal>,
) -> String {
    let policy_id = work_target::policy_shift_id(site).unwrap_or_default();
    let ended_id = ended_field(site, "shiftId");
    if let Some(begun) = begun {
        begun.shift_id.clone()
    } else if (rotate && !ended_id.is_empty())
        || ((policy_id.is_empty() || policy_id == "unknown") && !ended_id.is_empty())
    {
        ended_id
    } else {
        policy_id
    }
}

fn target(
    site: &Site,
    date: &str,
    rotate: bool,
    begun: Option<&archive_journal::Journal>,
) -> Result<Target, u8> {
    let Some(root) = archive::root(site) else {
        return Err(fail(
            &format!(
                "{} — an absolute path, a path with .., or a symlink is not supported",
                archive::root_outside(site)
            ),
            2,
        ));
    };
    let policy_id = work_target::policy_shift_id(site).unwrap_or_default();
    let shift_id = filing_id(site, rotate, begun);
    let group = destination(site, date, &shift_id, (rotate, begun))?;
    let dest = group.join(filed(site, "receipts"));
    let src = receipts::dir(site);
    if is_link(&src) {
        return Err(fail("refuse to write through a symlink receipts path", 2));
    }
    if src.exists() && !src.is_dir() {
        return Err(fail("receipts path is not a directory", 2));
    }
    if [&root, &group, &dest].iter().any(|p| is_link(p)) {
        return Err(fail("refuse to write through a symlink archive path", 2));
    }
    if [&root, &group, &dest]
        .iter()
        .any(|p| p.exists() && !p.is_dir())
    {
        return Err(fail(
            "refuse to write through a non-directory archive path",
            2,
        ));
    }
    Ok(Target {
        shift_id,
        policy_id,
        group,
    })
}

fn fatal((code, message): Fatal) -> u8 {
    eprintln!("{message}");
    code
}

/// File the live receipts: an open item's stays; a closed one goes with its evidence.
fn file_receipts(f: &mut Filing, open: &[String]) -> Result<(), Fatal> {
    if !f.src.is_dir() {
        return Ok(());
    }
    let mut list: Vec<PathBuf> = fs::read_dir(&f.src)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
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
fn file_own(site: &Site, f: &mut Filing, t: &Target, lines: &mut Vec<String>) -> Result<(), Fatal> {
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
fn file_set_aside(site: &Site) {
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
fn file_set_aside_closed(site: &Site, f: &mut Filing, group: &Path) -> Result<(), Fatal> {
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

fn open_count(punch: &Path) -> Option<(usize, usize)> {
    let text = fs::read_to_string(punch).ok()?;
    Some((count_boxes(&text, ' '), count_boxes(&text, '-')))
}

fn report_release(r: Released) {
    match r {
        Released::Removed(line) => println!("{VERB}: {line}"),
        Released::Kept(line) => eprintln!("{VERB}: {line}"),
        Released::Untouched => {}
    }
}

/// Releases the worktree `record` names, and the folder it stood in once none of a workspace's
/// worktrees is left there.
fn release_one(workspace: &Path, record: &Path, kind: &str) {
    let folder = records::field(record, "repository")
        .and_then(|_| records::field(record, "path"))
        .and_then(|path| Path::new(&path).parent().map(Path::to_path_buf));
    report_release(release(workspace, record, kind));
    if let Some(folder) = folder.filter(|dir| dir.is_dir()) {
        checkouts::clear_folder(&folder);
    }
}

/// The shift's own worktree leaves once its branch is in the owner's checkout. A record left by
/// an earlier shift is never followed.
pub(super) fn release_shift_worktree(site: &Site) {
    for (_, record) in checkouts::records(site) {
        let shift = records::field(&record, "shift").unwrap_or_default();
        if work_target::is_current(site, &shift) {
            release_one(site.workspace(), &record, "shift");
        }
    }
}

/// The worktrees of every agent of a finished shift, once its folder is inside the shift's: a
/// Builder's goes when nothing needs it any more, and each one that stays is named with why.
pub(super) fn release_agents(site: &Site, run_dir: &Path) {
    let mut looked = match sweep(site, When::Filing) {
        Ok(Swept::Looked(all)) => all,
        Ok(Swept::Busy) => {
            println!("{VERB}: {BUSY}");
            return;
        }
        Err(why) => {
            eprintln!("{VERB}: the Builders' worktrees were not looked at: {why}");
            return;
        }
    };
    looked.sort_by(|a, b| (&a.agent, &a.repository).cmp(&(&b.agent, &b.repository)));
    say_looked(&looked);
    release_readers(site, run_dir);
}

/// Name each Builder's worktree that was looked at, with what became of it.
fn say_looked(looked: &[Looked]) {
    // One thing that cannot be read keeps every worktree from being looked at: it is said once.
    let mut unread: Vec<(&str, usize)> = Vec::new();
    for one in looked {
        if let Fate::Unread(why) = &one.fate {
            match unread.iter_mut().find(|(said, _)| said == why) {
                Some((_, times)) => *times += 1,
                None => unread.push((why, 1)),
            }
        } else if matches!(one.fate, Fate::Removed | Fate::Gone) {
            println!("{VERB}: {one}");
        } else {
            eprintln!("{VERB}: {one}");
        }
    }
    for (why, times) in unread {
        eprintln!("{VERB}: {times} Builders' worktrees were not looked at: {why}");
    }
}

/// The worktrees an earlier release gave the Reviewers and Judges of the shift filed at `run_dir`.
fn release_readers(site: &Site, run_dir: &Path) {
    let agents = run_dir.join(nightshift_domain::layout::AGENTS_FOLDER);
    if !is_plain_folder(&agents) {
        return;
    }
    let mut dirs: Vec<PathBuf> = fs::read_dir(&agents)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| is_plain_folder(p))
        .collect();
    dirs.sort();
    for dir in dirs {
        let name = dir.file_name().map_or_default(|n| n.to_string_lossy());
        let reader = match agent_dir_parts(&name) {
            Some((AgentRole::Review(_), _)) => "Reviewer",
            Some((AgentRole::Judge(_), _)) => "Judge",
            _ => continue,
        };
        let runtime = dir.join(nightshift_domain::layout::RUNTIME_FOLDER);
        for record in checkouts::records_in(&runtime) {
            match enabled(site) {
                Ok(true) => release_one(site.workspace(), &record, reader),
                Ok(false) => eprintln!(
                    "{VERB}: kept the {reader} worktree {}: shift.{SETTING} is off",
                    records::field(&record, "path").unwrap_or_default()
                ),
                Err(why) => eprintln!(
                    "{VERB}: the {reader} worktree {} was not looked at: {why}",
                    records::field(&record, "path").unwrap_or_default()
                ),
            }
        }
    }
}

/// Every page filed by this run keeps working from where it now sits.
fn repoint(f: &mut Filing, site: &Site, prefiled: &[String], repointed: &[String]) {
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
        if let Err(e) = nightshift_infra::write::replace(&page, &text) {
            f.kept
                .push(format!("{page_rel} (its links were not updated: {e})"));
        }
    }
}

fn review_sources(site: &Site, f: &mut Filing, label: &str) -> Result<(), Fatal> {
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

fn file_punch_list(site: &Site, f: &mut Filing, lines: &mut Vec<String>) {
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

fn refuse_retire(armed: bool) -> u8 {
    if armed {
        fail("refuse to retire anything while the shift is armed", 2)
    } else {
        fail("refuse to retire anything before the shift has ended", 2)
    }
}

/// The live pages that follow a filing into `group`, which keeps each record at its path: the
/// receipts index of what is left, the decisions pages, and every record's links to what was filed.
/// `run_rel` is the run's folder before the filing.
fn redraw_live(site: &Site, group: &Path, run_rel: &str) {
    if let Err(e) = receipts_index::write_index(site, true) {
        eprintln!("{VERB}: the receipts index was not rewritten: {e}");
    }
    if decision_pages::build(site).is_err() {
        eprintln!("{VERB}: the decisions pages were not rebuilt");
    }
    let rel = |p: &Path| {
        p.strip_prefix(site.state().root())
            .map_or_default(|r| r.to_string_lossy().replace('\\', "/"))
    };
    let moves = [(run_rel.to_owned(), format!("{}/{run_rel}", rel(group)))];
    if let Err(why) = nightshift_infra::trail::refresh(site, &moves) {
        eprintln!("{VERB}: some links still name the live place of what was filed, until ns pages runs: {why}");
    }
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
/// [--carry-forward [--close ITEM=already-done|not-needed]...]`.
pub fn run(args: &[String]) -> u8 {
    let o = match parse(args) {
        Ok(o) => o,
        Err(code) => return code,
    };
    let site = match open_site(&o) {
        Ok(s) => s,
        Err(code) => return code,
    };
    match file(&site, &o) {
        Ok(()) => {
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
                        &rel.to_string_lossy().replace('\\', "/"),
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

/// Refuse what is done only to a shift that has ended.
fn only_once_ended(o: &Opts, armed: bool) -> Result<(), u8> {
    if !o.retire.is_empty() {
        return Err(refuse_retire(armed));
    }
    if !o.close.is_empty() {
        return Err(fail(
            "refuse to close an item before the shift has ended",
            2,
        ));
    }
    Ok(())
}

fn file(site: &Site, o: &Opts) -> Result<(), u8> {
    let run = site.selected_shift().unwrap_or_default();
    if let Some(parent) = site.parent_shift() {
        println!("{VERB}: nothing to file for {run}: it is {} in the shift {parent}, whose records hold its work and are filed with it", nightshift_domain::agent_line::words(&run));
        return Ok(());
    }
    let date = filing_date(o)?;
    if let Some(why) = stays_whole(site, o) {
        println!("{VERB}: {why}");
        return Ok(());
    }
    let armed = site.path("armed").is_some_and(|a| exists_or_link(&a));
    let ended = site.path("ended").is_some_and(|e| is_plain_file(&e));
    // A filing of the whole shift that was begun goes on as itself, whatever has moved since.
    let begun = archive_journal::of(site, &run).filter(|j| j.whole);
    // A stopped shift whose session never came back to clock out is over too.
    let stopped = site.path("stop").is_some_and(|s| is_plain_file(&s));
    let armed = armed && !stopped;
    let rotate = !armed && (ended || stopped || begun.is_some());
    if rotate {
        ready_to_rotate(site, &run, o, begun.as_ref())?;
    } else {
        only_once_ended(o, armed)?;
    }
    rebuild(site);
    let t = target(site, &date, rotate, begun.as_ref())?;
    let released = if rotate {
        nightshift_infra::resources::release_all(site, &run)
    } else {
        Ok(())
    };
    if let Err(why) = released {
        eprintln!("{VERB}: {why}");
    }
    let whole = whole_shift(site, &run, &t, (begun.as_ref(), o), &date);
    if let Some(whole) = whole.filter(|_| rotate) {
        return file_whole(&whole, &t, o);
    }
    file_closed(site, o, (&run, &date, rotate), &t)?;
    // One that is armed no more and has nothing left to do waits for the same.
    if armed || (!rotate && shift_history::finished(site)) {
        println!("{VERB}: {}", not_over(site, &run));
    }
    Ok(())
}

/// Why a shift nobody ended stays where it is, and what files it: one with nothing left to do waits
/// only for its clock-out, which no session may come back to make.
fn not_over(site: &Site, run: &str) -> String {
    let punch = site.path("punch-list").unwrap_or_default();
    let (name, flag) = if run.is_empty() {
        ("the shift".to_owned(), String::new())
    } else {
        (run.to_owned(), format!(" --shift {run}"))
    };
    if matches!(open_count(&punch), Some((0, 0))) {
        format!("{name} stays live: every item is done, but it never clocked out. Run ns stop-shift{flag}, then ns {VERB}{flag}")
    } else {
        format!("{name} stays live: it has not ended, so only what is closed was copied")
    }
}

/// What still works on the ended shift `run`, which nothing is taken from until it is done.
fn still_at_work(site: &Site, run: &str) -> Option<String> {
    let rel = nightshift_domain::layout::shift_dir(site.state(), run)?;
    shift_folder::at_work(site, &site.state().root().join(rel))
}

/// Finish what an interrupted change left of the shift's records, before any of them is read.
fn recover_records(
    site: &Site,
    run: &str,
    begun: Option<&archive_journal::Journal>,
) -> Result<(), u8> {
    unfinished::settle(site).map_err(|e| {
        eprintln!("{VERB}: incomplete: {e}");
        INCOMPLETE
    })?;
    let root = site.state().root();
    let live = root
        .join(nightshift_domain::layout::SHIFTS_FOLDER)
        .join(run);
    let filed = begun.map_or_else(|| live.clone(), |j| root.join(&j.dest));
    shift_folder::recover_records(site, &live, &filed).map_err(|e| {
        eprintln!("{VERB}: incomplete: a record was left half changed: {e}");
        INCOMPLETE
    })
}

/// Say that nothing was filed or changed because `who` still works, and how to file it then.
fn not_begun(run: &str, who: &str, o: &Opts, begun: bool) -> u8 {
    let again = if begun {
        format!("ns repair archive --shift {run}")
    } else {
        let mut again = format!("ns {VERB} --shift {run}");
        for name in &o.retire {
            again.push_str(" --retire ");
            again.push_str(name);
        }
        if o.carry {
            again.push_str(" --carry-forward");
        }
        for (item, closing) in &o.close {
            let _ = write!(again, " --close '{item}={}'", closing.key());
        }
        again
    };
    eprintln!(
        "{VERB}: incomplete: {who}, so nothing of {run} was filed and nothing was changed\n{VERB}: let it end, or stop it with ns stop-shift, then run: {again}"
    );
    INCOMPLETE
}

/// The shift as one folder to file; `None` in a workspace that keeps one shift.
fn whole_shift<'a>(
    site: &'a Site,
    run: &'a str,
    t: &'a Target,
    (begun, o): (Option<&'a archive_journal::Journal>, &'a Opts),
    date: &'a str,
) -> Option<Whole<'a>> {
    if !site.keeps_shifts() || run.is_empty() {
        return None;
    }
    let rel = nightshift_domain::layout::shift_dir(site.state(), run)?;
    Some(Whole {
        site,
        run,
        shift_id: &t.shift_id,
        live: site.state().root().join(rel),
        filed: t.group.clone(),
        date: begun.map_or(date, |j| j.date.as_str()),
        leftover: begun.is_some_and(|j| j.leftover),
        close: begun
            .map(|j| j.close.as_slice())
            .filter(|_| o.close.is_empty())
            .unwrap_or(&o.close),
    })
}

/// File the whole shift, its page written first from every record it has.
fn file_whole(whole: &Whole<'_>, t: &Target, o: &Opts) -> Result<(), u8> {
    let unknown: Vec<&String> = o.retire.iter().filter(|name| !whole.holds(name)).collect();
    if !unknown.is_empty() {
        eprintln!("{VERB}: refused to retire — the shift has no such record:");
        for name in unknown {
            eprintln!("  {name}");
        }
    }
    prepare(whole.site, whole.run, t, (whole.date, o), (true, true));
    file_set_aside(whole.site);
    match whole.file() {
        0 => Ok(()),
        code => Err(code),
    }
}

/// File what is closed of a shift that has not ended, as copies; and, in a workspace that keeps one
/// shift, move the closed records of one that has.
fn file_closed(
    site: &Site,
    o: &Opts,
    (run, date, rotate): (&str, &str, bool),
    t: &Target,
) -> Result<(), u8> {
    prepare(site, run, t, (date, o), (rotate, false));
    let mut f = filing(site, t, rotate, &o.retire)?;
    if let Err((code, message)) = file_closed_records(site, &mut f, (run, rotate), (o, t)) {
        // A filing that has ended its shift and begun to move records is one to finish.
        if !rotate {
            return Err(fatal((code, message)));
        }
        f.kept
            .push(format!("{message}; what follows it was not filed"));
        report(&f, &[], &[]);
    }
    // A record that stays though it was to be filed, because it could not be written or a
    // different one is filed under its name, leaves the note for a later resume.
    if f.kept.is_empty() {
        if rotate {
            archive_journal::close(site, run);
        }
        return Ok(());
    }
    let what = if run.is_empty() { "the shift" } else { run };
    let shift = if run.is_empty() {
        String::new()
    } else {
        format!(" --shift {run}")
    };
    let again = if rotate {
        format!("ns repair archive{shift}")
    } else {
        format!("ns {VERB}{shift}")
    };
    eprintln!(
        "{VERB}: incomplete: the filing of {what} is not finished. Nothing is lost: put right what is named above, then run: {again}"
    );
    Err(INCOMPLETE)
}

/// Every closed record filed, the pages that follow them drawn, and what was done told.
fn file_closed_records(
    site: &Site,
    f: &mut Filing,
    (run, rotate): (&str, bool),
    (o, t): (&Opts, &Target),
) -> Result<(), Fatal> {
    let open = receipts::item_names(site, false);
    let prefiled = pages_under(&t.group, true);
    let mut lines: Vec<String> = Vec::new();
    file_records(site, f, t, (rotate, &open), &mut lines)?;
    let label = label(site, t);
    let repointed: Vec<String> = ["punch-list", "snag-log", "parking-lot", "plan-record"]
        .iter()
        .map(|k| filed(site, k))
        .collect();
    review_sources(site, f, &label)?;
    files::check_pointers(site)
        .map_err(|_| (2, format!("{VERB}: could not check the filed pointers")))?;
    if rotate {
        file_punch_list(site, f, &mut lines);
        release_shift_worktree(site);
    }
    // Before the index, which writes each filed receipt's links as they read from the archive.
    let copies = f.copies.standing();
    let unnoted = |e: std::io::Error| (2, format!("{VERB}: the copies were not noted: {e}"));
    repoint(f, site, &prefiled, &repointed);
    f.copies.renew(&copies).map_err(unnoted)?;
    if f.dest.is_dir() {
        if let Err(e) = receipts_index::write_archive_index(
            site,
            &f.dest,
            &receipts_index::shift_date(site),
            &open,
        ) {
            eprintln!("{VERB}: the archive index was not written: {e}");
        }
    }
    f.copies.renew(&copies).map_err(unnoted)?;
    let run_rel = nightshift_domain::layout::shift_dir(site.state(), run)
        .unwrap_or_else(|| format!("{}/{run}", nightshift_domain::layout::SHIFTS_FOLDER));
    redraw_live(site, &t.group, &run_rel);
    report(f, &o.retire, &lines);
    Ok(())
}

/// Readies the filing: keeps filed raw data out of the receipts repository, writes the records of a
/// shift that never ended as others may read them and, for a shift that rotates, writes its run page
/// unless a resumed filing has it, and notes the filing began.
fn prepare(
    site: &Site,
    run: &str,
    t: &Target,
    (date, o): (&str, &Opts),
    (rotate, whole): (bool, bool),
) {
    if let Err(e) = nightshift_infra::receipts_ignore::complete(site) {
        eprintln!(
            "{VERB}: {} could not be completed, so the receipts repository may take in the raw data of filed shifts ({e})",
            site.name("gitignore")
        );
    }
    // The end of a shift does this too, and a shift can be filed without one.
    if !site.path("ended").is_some_and(|f| f.is_file()) {
        nightshift_infra::shared_records::settle(site);
    }
    if !rotate {
        return;
    }
    if !resumed_page(site, run, t) {
        if let Err(e) = shift_page::write_page(site) {
            eprintln!("{VERB}: the shift's page was not written: {e}");
        }
    }
    note_started(site, run, t, date, (o, whole));
}

/// Files the receipts of the `open` items, the shift's own records when it rotates, what was set
/// aside, and the previous report.
fn file_records(
    site: &Site,
    f: &mut Filing,
    t: &Target,
    (rotate, open): (bool, &[String]),
    lines: &mut Vec<String>,
) -> Result<(), Fatal> {
    file_receipts(f, open)?;
    if rotate {
        file_own(site, f, t, lines)?;
    }
    file_set_aside_closed(site, f, &t.group)?;
    if let Some(report) = site
        .table()
        .path_at(0, "previous-report")
        .map(|r| f.ns.join(r))
        .filter(|r| is_plain_file(r))
    {
        f.file_one(&report, &t.group, Leaves::Closed)?;
    }
    Ok(())
}
