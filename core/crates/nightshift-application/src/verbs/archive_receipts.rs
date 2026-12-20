//! `ns archive-receipts`: file a shift into its archive folder, laid out the way it was live.

use std::fs;
use std::path::{Path, PathBuf};

use super::is_link;
use nightshift_domain::archive::review_label;
use nightshift_domain::punch::count_boxes;
use nightshift_domain::state_kind::{refuse_message, StateKind};
use nightshift_infra::archive_files as files;
use nightshift_infra::archive_filing::{Fatal, Filing, Leaves};
use nightshift_infra::archive_journal;
use nightshift_infra::plans::{start, Source};
use nightshift_infra::site::Site;
use nightshift_infra::state_dir::{self, is_plain_file, is_plain_folder};
use nightshift_infra::worktree_release::{release, Released};
use nightshift_infra::{
    archive, control, decision_pages, gate_usage, lock, prefs, receipts, receipts_index, records,
    shift_page, work_target,
};

const USAGE: &str = include_str!("../../usage/archive-receipts.txt");
const VERB: &str = "archive-receipts";

/// What the caller asked for.
struct Opts {
    project: PathBuf,
    run: Option<String>,
    date: String,
    retire: Vec<String>,
    carry: bool,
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
        Err(2) => {
            return Err(fail(
                "invalid .nightshift-link — Nightshift will not guess a workspace",
                2,
            ))
        }
        Err(_) => return Err(cannot()),
    };
    match state_dir::kind(&ws) {
        k @ (StateKind::Malformed | StateKind::Future) => {
            return Err(fail(&refuse_message(k), 2));
        }
        StateKind::Absent => {
            return Err(fail(&format!("no .nightshift/ at {}", ws.display()), 2));
        }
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

/// Where this shift's records go and whose they are.
struct Target {
    shift_id: String,
    policy_id: String,
    group: PathBuf,
}

fn target(site: &Site, date: &str, rotate: bool) -> Result<Target, u8> {
    let Some(root) = archive::root(site) else {
        return Err(fail("archive.root must name a directory inside .nightshift/ — an absolute path, a path with .., or a symlink is not supported", 2));
    };
    let policy_id = work_target::policy_shift_id(site).unwrap_or_default();
    let ended_id = ended_field(site, "shiftId");
    let shift_id = if (rotate && !ended_id.is_empty())
        || ((policy_id.is_empty() || policy_id == "unknown") && !ended_id.is_empty())
    {
        ended_id
    } else {
        policy_id.clone()
    };
    let group = archive::group(site, date, &shift_id)
        .map_err(|_| fail("archive.root must name a directory inside .nightshift/", 2))?;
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

/// The shift's own records follow it once it has ended: its usage readings, its policy, its log.
fn file_own(site: &Site, f: &mut Filing, t: &Target, lines: &mut Vec<String>) -> Result<(), Fatal> {
    if let Some(usage) = site.path("usage").filter(|u| is_plain_folder(u)) {
        let name = usage
            .file_name()
            .map_or_default(|n| n.to_string_lossy().into_owned());
        f.file_folder(&usage, &t.group.join(filed(site, "usage")), &name)?;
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

/// A `usage-<id>/` folder the Start preflight set aside goes to the folder that shift claimed, or
/// into this shift's folder under its own name.
fn file_set_aside(site: &Site, f: &mut Filing, group: &Path) -> Result<(), Fatal> {
    let ns = site.state().root();
    let prefix = ns.join(rel(site, "usage-shift"));
    let (Some(parent), Some(stem)) = (prefix.parent(), prefix.file_name()) else {
        return Ok(());
    };
    let stem = stem.to_string_lossy().into_owned();
    let mut found: Vec<PathBuf> = fs::read_dir(parent)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            let n = p
                .file_name()
                .map_or_default(|n| n.to_string_lossy().into_owned());
            n.starts_with(&stem) && n != stem && is_plain_folder(p)
        })
        .collect();
    found.sort();
    let usage_rel = filed(site, "usage");
    for u in found {
        let ubase = u
            .file_name()
            .map_or_default(|n| n.to_string_lossy().into_owned());
        let id = &ubase[stem.len()..];
        let to = match archive::folder_of(site, id) {
            Some(owner) if !owner.join(&usage_rel).exists() => owner.join(&usage_rel),
            _ => group.join(nightshift_domain::layout::filed_rel(
                &site
                    .layout()
                    .relative("usage-shift", id)
                    .unwrap_or_default(),
            )),
        };
        f.file_folder(&u, &to, &ubase)?;
    }
    Ok(())
}

fn open_count(punch: &Path) -> Option<(usize, usize)> {
    let text = fs::read_to_string(punch).ok()?;
    Some((count_boxes(&text, ' '), count_boxes(&text, '-')))
}

/// Send an ended run's open items to a plan and its open decisions and snags to the project.
fn carry(site: &Site, run: &str, lines: &mut Vec<String>) -> Result<(), u8> {
    let punch = site.path("punch-list").unwrap_or_default();
    let open = if exists_or_link(&punch) && !is_link(&punch) {
        open_count(&punch)
            .ok_or_else(|| fail("could not read the punch list", 2))?
            .0
    } else {
        0
    };
    if open > 0 {
        match start(site, &Source::Run(run)) {
            Ok(started) => lines.push(format!(
                "{VERB}: carried open items: {}",
                started.line(site)
            )),
            Err((_, message)) => {
                return Err(fail(&format!("open items were not carried\n{message}"), 2));
            }
        }
    }
    files::carry_decisions(site).map_err(|_| fail("open decisions were not carried", 2))?;
    files::carry_snags(site).map_err(|_| fail("open snags were not carried", 2))
}

fn report_release(r: Released) {
    match r {
        Released::Removed(line) => println!("{VERB}: {line}"),
        Released::Kept(line) => eprintln!("{VERB}: {line}"),
        Released::Untouched => {}
    }
}

/// The shift's own worktree leaves once its branch is in the owner's checkout. A record left by
/// an earlier shift is never followed.
fn release_shift_worktree(site: &Site) {
    let Some(record) = site.path("shift-worktree") else {
        return;
    };
    let shift = records::field(&record, "shift").unwrap_or_default();
    let current = work_target::policy_shift_id(site).unwrap_or_default();
    if !shift.is_empty()
        && (shift == current
            || shift == ended_field(site, "shiftId")
            || shift == work_target::SHIFT_CONTINUED)
    {
        report_release(release(&record, "shift"));
    }
}

/// Each agent folder of a finished run, once it is inside the run.
fn release_agents(run_dir: &Path) {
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
        let reviewer = dir
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with("review-"));
        let kind = if reviewer { "Reviewer" } else { "Builder" };
        report_release(release(
            &dir.join(nightshift_domain::layout::RUNTIME_FOLDER)
                .join("shift-worktree"),
            kind,
        ));
    }
}

/// Whether the ended run has no open and no stopped item left; an absent list has no open work.
fn run_finished(site: &Site, run_dir: &Path) -> bool {
    if !is_plain_folder(run_dir) {
        return false;
    }
    let punch = site.path("punch-list").unwrap_or_default();
    if !punch.exists() {
        return true;
    }
    open_count(&punch) == Some((0, 0))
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
            eprintln!("{VERB}: {} was not repointed: {e}", page.display());
        }
    }
}

fn review_sources(site: &Site, group: &Path, label: &str, all: bool) -> Result<(), u8> {
    let keys: &[&str] = if all {
        &["snag-log", "parking-lot"]
    } else {
        &["snag-log", "parking-lot", "plan-record"]
    };
    for key in keys {
        files::review_source(site, key, group, label, all)
            .map_err(|_| fail("could not file snag, parking or plan records", 2))?;
    }
    Ok(())
}

/// Move what is left in a finished run into the archive and remove the empty folder.
fn finish(site: &Site, f: &mut Filing, run: &str, run_dir: &Path, label: &str) -> Result<(), u8> {
    if files::adopt_agents(site, run).is_err() {
        return Err(fail(
            &format!("could not move the agents of {run} into its folder"),
            2,
        ));
    }
    release_agents(run_dir);
    let (snag, park) = (site.path("snag-log"), site.path("parking-lot"));
    f.file_finished_shift(run_dir, snag.as_deref(), park.as_deref())
        .map_err(fatal)?;
    let group = f.group.clone();
    review_sources(site, &group, label, true)?;
    if let Some(line) = f.clear_finished_shift(run_dir) {
        println!("{line}");
    }
    Ok(())
}

fn file_punch_list(site: &Site, group: &Path, lines: &mut Vec<String>) {
    match files::punch_list(site, group) {
        Ok(Some(p)) => lines.push(format!("{VERB}: filed the punch list as {}", p.display())),
        Ok(None) => {}
        Err(3) => eprintln!(
            "{VERB}: a different punch list is already filed at {}/{}; the live list is unchanged",
            group.display(),
            filed(site, "punch-list")
        ),
        Err(_) => eprintln!(
            "{VERB}: could not file the punch list into {}",
            group.display()
        ),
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

fn filing(site: &Site, t: &Target, rotate: bool, retire: &[String]) -> Filing {
    Filing {
        src: receipts::dir(site),
        dest: t.group.join(filed(site, "receipts")),
        group: t.group.clone(),
        ns: site.state().root().to_path_buf(),
        rotate,
        retire: retire.to_vec(),
        ticked: receipts::item_names(site, true),
        filed: Vec::new(),
        kept: Vec::new(),
        copied: 0,
        removed: 0,
        blocked: false,
        // The plan's identity, which the shift's folder brought with it.
        hidden_records: site
            .table()
            .path_at(nightshift_domain::layout::LAYOUT_VERSION, "shift-identity")
            .and_then(|p| p.rsplit('/').next())
            .map(str::to_owned)
            .into_iter()
            .collect(),
    }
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
/// [--carry-forward]`.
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
            if let Some(run) = site.selected_shift() {
                super::clean::after(site.workspace(), &run, super::clean::After::Archive);
            }
            0
        }
        Err(code) => code,
    }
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
fn note_started(site: &Site, run: &str, t: &Target, date: &str, o: &Opts) {
    let noted = archive_journal::open(
        site,
        &archive_journal::Journal {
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
            started: nightshift_infra::clock::local_now(nightshift_infra::clock::Precision::Minute),
        },
    );
    if let Err(e) = noted {
        eprintln!("{VERB}: the archive was not noted as started, so it cannot be resumed if it is cut short: {e}");
    }
}

fn file(site: &Site, o: &Opts) -> Result<(), u8> {
    let run = site.selected_shift().unwrap_or_default();
    if let Some(parent) = site.parent_shift() {
        println!("{VERB}: nothing to file for {run}: it is {} in the shift {parent}, whose records hold its work and are filed with it", nightshift_domain::agent_line::words(&run));
        return Ok(());
    }
    let run_rel = nightshift_domain::layout::shift_dir(site.state(), &run)
        .unwrap_or_else(|| format!("{}/{run}", nightshift_domain::layout::SHIFTS_FOLDER));
    rebuild(site);
    let date = if o.date.is_empty() {
        nightshift_infra::clock::today()
    } else {
        o.date.clone()
    };
    if !date_ok(&date) {
        return Err(fail("--date must be YYYY-MM-DD", 1));
    }
    let armed = site.path("armed").is_some_and(|a| exists_or_link(&a));
    let ended = site.path("ended").is_some_and(|e| is_plain_file(&e));
    let rotate = !armed && ended;
    if !rotate && !o.retire.is_empty() {
        return Err(refuse_retire(armed));
    }
    let t = target(site, &date, rotate)?;
    prepare(site, &run, &t, (&date, o), rotate);
    let open = receipts::item_names(site, false);
    let mut f = filing(site, &t, rotate, &o.retire);
    let prefiled = pages_under(&t.group, true);
    let mut lines: Vec<String> = Vec::new();
    file_records(site, &mut f, &t, (rotate, &open), &mut lines).map_err(fatal)?;
    let label = label(site, &t);
    let repointed: Vec<String> = ["punch-list", "snag-log", "parking-lot", "plan-record"]
        .iter()
        .map(|k| filed(site, k))
        .collect();
    review_sources(site, &t.group, &label, false)?;
    files::check_pointers(site).map_err(|_| fail("could not check the filed pointers", 2))?;
    if rotate {
        close_run(site, &mut f, (&run, &t.group, &label), o.carry, &mut lines)?;
    }
    // Before the index, which writes each filed receipt's links as they read from the archive.
    repoint(&mut f, site, &prefiled, &repointed);
    if f.dest.is_dir() {
        if let Err(e) =
            receipts_index::write_archive_index(&f.dest, &receipts_index::shift_date(site), &open)
        {
            eprintln!("{VERB}: the archive index was not written: {e}");
        }
    }
    redraw_live(site, &t.group, &run_rel);
    report(&f, &o.retire, &lines);
    // The archive has finished only when no record it meant to file was left behind: one kept
    // live because it could not be written, or because a different record is filed under its
    // name, leaves the note for a later resume.
    if rotate && f.kept.is_empty() && !f.blocked {
        archive_journal::close(site, &run);
    }
    Ok(())
}

/// Readies the filing: keeps filed run records out of the receipts repository and, for a shift
/// that rotates, writes its run page unless a resumed filing has it, and notes the filing began.
fn prepare(site: &Site, run: &str, t: &Target, (date, o): (&str, &Opts), rotate: bool) {
    if let Err(e) = files::anchor_runtime_ignore(site) {
        eprintln!(
            "{VERB}: could not keep runtime/ out of the receipts repository in {}: {e}",
            site.name("gitignore")
        );
    }
    if !rotate {
        return;
    }
    if !resumed_page(site, run, t) {
        if let Err(e) = shift_page::write_page(site) {
            eprintln!("{VERB}: the shift's page was not written: {e}");
        }
    }
    note_started(site, run, t, date, o);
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
    file_set_aside(site, f, &t.group)?;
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

/// Closes the run of a shift that rotates: carries its open decisions when asked or pending,
/// files the punch list, lets the shift's worktree go, and finishes a run folder nothing is left
/// in.
fn close_run(
    site: &Site,
    f: &mut Filing,
    (run, group, label): (&str, &Path, &str),
    carry_asked: bool,
    lines: &mut Vec<String>,
) -> Result<(), u8> {
    let per_run = site.keeps_shifts() && !run.is_empty();
    let pending = site
        .path("pending-filing")
        .is_some_and(|p| is_plain_file(&p));
    if (carry_asked || pending) && per_run {
        carry(site, run, lines)?;
    }
    let run_dir = nightshift_domain::layout::shift_dir(site.state(), run).map_or_else(
        || {
            f.ns.join(nightshift_domain::layout::SHIFTS_FOLDER)
                .join(run)
        },
        |r| f.ns.join(r),
    );
    let mut finished = per_run && run_finished(site, &run_dir);
    file_punch_list(site, group, lines);
    if finished && site.path("punch-list").is_some_and(|p| p.exists()) {
        finished = false;
    }
    release_shift_worktree(site);
    if finished {
        finish(site, f, run, &run_dir, label)?;
    }
    Ok(())
}
