//! `ns repair`: the scoped repairs Doctor points at, for the terminal, the model and the app's
//! Health page alike. Each one completes or restores from what is intact and never invents what
//! is missing: an interrupted archive is finished as the archive it was, an unreadable record is
//! put back only from a surviving copy that leaves no doubt, and a host's hooks are installed
//! with the host's own commands. Exit 0 done or nothing to do, 1 usage, 2 refused, 3 the owner
//! must choose, 4 something meant for the archive is still where it was.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use crate::system::process::{Command, Run as _, Stdio};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use super::archive_final::{Whole, HELD, INCOMPLETE};
use super::repair_leftovers::{find, Kind, Leftover};
use super::repair_older::{self, Older};
use crate::filing::archive_journal::{self, Journal};
use crate::filing::shift_folder::{self, Filing, Pair};
use crate::planning::drafts;
use crate::project::site::Site;
use crate::project::state_dir::{is_plain_file, is_plain_folder};
use crate::project::workspace::workspace_root;
use crate::shift::lease;
use crate::shift::unfinished;
use crate::system::clock;
use crate::system::write;
use nightshift_domain::layout::UNNAMED_SHIFT;
use nightshift_domain::list_files::{CONTRACT_FILE, ONE_FILE_LIST};
use nightshift_domain::migrate::OLD_RECORDS_GUIDE;

use crate::app::shifts;

const USAGE: &str = include_str!("../../usage/repair.txt");
/// The exit status of a repair the arguments do not describe.
const USAGE_EXIT: u8 = 1;
/// The exit status of a repair that would not run: what it would not do, and how to put it right, were printed.
pub(crate) const REFUSED: u8 = 2;
/// The exit status of a repair that leaves a choice: what to choose between was printed.
pub(crate) const CHOOSE: u8 = 3;
const PREFIX: &str = "repair";
const ACTIONS: [&str; 3] = ["archive", "record", "hooks"];

pub(super) enum Stop {
    Usage(String),
    Refuse(String, String),
    /// The owner has to choose; what to choose between was printed.
    Choose,
    /// Something meant for the archive is still where it was; what and why was printed.
    Incomplete,
}

pub(super) fn refuse(what: impl Into<String>, repair: impl Into<String>) -> Stop {
    Stop::Refuse(what.into(), repair.into())
}

#[derive(Default)]
struct Args {
    action: String,
    project: Option<PathBuf>,
    run: String,
    file: String,
    host: String,
    check: bool,
}

/// What a repair says, and whether it looked only and found something still to file.
type Told = (String, bool);

fn parse(args: &[String]) -> Result<Args, Stop> {
    let mut a = Args::default();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "-h" | "--help" => {
                print!("{USAGE}");
                return Err(Stop::Usage(String::new()));
            }
            "--check" => a.check = true,
            word if !word.starts_with("--") => {
                if !a.action.is_empty() {
                    return Err(Stop::Usage(format!("unknown argument: {word}")));
                }
                word.clone_into(&mut a.action);
            }
            _ => {
                let value = args
                    .get(i + 1)
                    .cloned()
                    .ok_or_else(|| Stop::Usage(format!("{arg} needs a value")))?;
                match arg {
                    "--project" => a.project = Some(value.into()),
                    "--shift" => a.run = value,
                    "--file" => a.file = value,
                    "--host" => a.host = value,
                    other => return Err(Stop::Usage(format!("unknown argument: {other}"))),
                }
                i += 1;
            }
        }
        i += 1;
    }
    Ok(a)
}

fn workspace(a: &Args) -> Result<PathBuf, Stop> {
    let project = a.project.clone().unwrap_or_else(super::host_project);
    workspace_root(&project).map_err(|e| {
        let (what, repair) = super::unusable(&e);
        refuse(what, repair)
    })
}

/// Every file and link under `dir`, relative to it, in path order. Links are not followed.
fn files_under(dir: &Path) -> Vec<PathBuf> {
    shift_folder::entries(dir).unwrap_or_default()
}

/// How the two sides of an interrupted archive stand.
#[derive(Default)]
struct Reconciled {
    /// Records in the archive folder.
    filed: usize,
    /// Records still live in the shift's folder.
    live: usize,
    /// Records on both sides that read the same.
    same: usize,
    /// Records on both sides that differ, relative to the shift's folder.
    differ: Vec<String>,
}

fn reconcile(filing: &Filing<'_>) -> Reconciled {
    // What only the runtime keeps, a hidden marker, is not counted as a record.
    let hidden = |rel: &Path| {
        rel.components()
            .any(|c| c.as_os_str().to_string_lossy().starts_with('.'))
    };
    let mut r = Reconciled {
        filed: files_under(filing.filed)
            .iter()
            .filter(|rel| !hidden(rel))
            .count(),
        ..Reconciled::default()
    };
    for rel in files_under(filing.live) {
        let counted = usize::from(!hidden(&rel));
        r.live += counted;
        match filing.pair(&rel) {
            Pair::Same => r.same += counted,
            Pair::Differs => r.differ.push(crate::project::paths::shown(&rel)),
            Pair::Missing | Pair::Mergeable | Pair::Earlier => {}
        }
    }
    r
}

/// Why an interrupted archive of the journal's shift cannot be touched now: a live writer.
/// A stop-work order ends nothing for a shift that is being filed whole: it stays in the folder
/// until the next Start, and that shift has none.
fn live_writer(site: &Site, whole: bool) -> Option<String> {
    if site.path("armed").is_some_and(|p| p.is_there()) {
        return Some("its shift is armed".to_owned());
    }
    if !whole && site.path("stop").is_some_and(|p| p.is_there()) {
        return Some("a stop-work order stands on it".to_owned());
    }
    lease::load(site)
        .filter(crate::shift::fence::lease_pid_live)
        .map(|l| format!("process {} still holds its lease", l.pid))
}

/// How running an archive again ended.
enum Rerun {
    Finished,
    /// Something is left; what the archive said names it.
    Incomplete(String),
    /// It stopped; the last thing it said.
    Failed(String),
}

/// Run the same archive again, with what it was first asked: it files what is left, and keeps
/// both sides of a record that differs.
fn rerun(ws: &Path, site: &Site, j: &Journal) -> Rerun {
    let exe = crate::system::env::current_exe().unwrap_or_default();
    let mut cmd = Command::new(exe);
    cmd.args(["archive-receipts", "--project"]).arg(ws);
    if !j.date.is_empty() {
        cmd.args(["--date", &j.date]);
    }
    for name in &j.retire {
        cmd.args(["--retire", name]);
    }
    if j.carry {
        cmd.arg("--carry-forward");
    }
    if j.run.is_empty() {
        cmd.env_remove("NIGHTSHIFT_SHIFT");
    } else {
        cmd.env("NIGHTSHIFT_SHIFT", &j.run);
    }
    let done = match cmd.stdin(Stdio::null()).output() {
        Ok(done) => done,
        Err(e) => return Rerun::Failed(format!("it could not start: {e}")),
    };
    let said = crate::system::process::all_it_said(&done);
    if done.status.success() && archive_journal::of(site, &j.run).is_none() {
        return Rerun::Finished;
    }
    let left = [INCOMPLETE, HELD].map(|code| Some(i32::from(code)));
    if done.status.success() || left.contains(&done.status.code()) {
        return Rerun::Incomplete(said);
    }
    Rerun::Failed(
        said.trim()
            .lines()
            .last()
            .unwrap_or("it stopped with no message")
            .to_owned(),
    )
}

/// Add to `out` what finishing the filing would do, or what it waits for.
fn foretell(j: &Journal, whole: &Whole<'_>, writer: Option<&str>, out: &mut String) {
    if let Some(why) = writer {
        put!(out, "ok archive it cannot be finished yet: {why}\n");
    }
    if j.whole && j.run != UNNAMED_SHIFT {
        out.push_str(&ahead(whole.site, whole));
    }
}

fn resume_one(ws: &Path, site: &Site, j: &Journal, check: bool) -> Result<Told, Stop> {
    let named = if j.run.is_empty() {
        "the shift"
    } else {
        j.run.as_str()
    };
    let state = site.state().root().to_path_buf();
    let dest = state.join(&j.dest);
    let run_dir = if j.run.is_empty() {
        state.clone()
    } else {
        state
            .join(nightshift_domain::layout::SHIFTS_FOLDER)
            .join(&j.run)
    };
    let own = site.for_shift(&j.run);
    let whole = Whole {
        site: &own,
        run: &j.run,
        shift_id: &j.shift_id,
        live: run_dir.clone(),
        filed: dest.clone(),
        date: &j.date,
        leftover: j.leftover,
        close: &j.close,
    };
    if !j.run.is_empty() && !run_dir.holds_folder() {
        return already_filed(site, j, (named, &dest), (&whole, check));
    }
    let writer = live_writer(&own, j.whole);
    if let Some(why) = writer.as_ref().filter(|_| !check) {
        return Err(refuse(
            format!("archive of {named} is not resumed: {why}"),
            "let the shift end, or stop it with ns stop-shift, then run ns repair archive again",
        ));
    }
    let filing = Filing {
        site,
        live: &run_dir,
        filed: &dest,
        id: &j.shift_id,
    };
    let before = reconcile(&filing);
    let mut out = format!(
        "ok archive of {named} to {} was cut short: {} records are filed, {} are still live, {} of those are already filed and read the same\n",
        j.dest, before.filed, before.live, before.same
    );
    for rel in &before.differ {
        put!(
            out,
            "ok archive {rel} differs between the two sides; both are kept; {OLD_RECORDS_GUIDE}\n"
        );
    }
    if check {
        foretell(j, &whole, writer.as_deref(), &mut out);
        return Ok((out, true));
    }
    let resumed = if j.run == UNNAMED_SHIFT {
        merge_unnamed(site, &filing, j)
    } else {
        rerun(ws, site, j)
    };
    match resumed {
        Rerun::Finished => {}
        Rerun::Incomplete(said) => {
            print!("{out}{said}");
            return Err(Stop::Incomplete);
        }
        Rerun::Failed(said) => {
            print!("{out}refuse archive of {named} did not finish: {said}\nrepair fix what it names, then run ns repair archive again; what was filed stays filed and what is live stays live\n");
            return Err(Stop::Incomplete);
        }
    }
    let after = files_under(&dest).len();
    put!(
        out,
        "ok archive of {named} is complete: {after} records are in {}\n",
        j.dest
    );
    Ok((out, false))
}

/// What finishing the filing will do beside moving records: the open work it carries and the
/// runtime markers that go.
fn ahead(site: &Site, whole: &Whole<'_>) -> String {
    let mut out = String::new();
    match whole.open_work() {
        Ok(open) => {
            for what in open {
                put!(
                    out,
                    "ok archive {what} is open and will be carried to the project\n"
                );
            }
        }
        Err(why) => put!(out, "ok archive {why}\n"),
    }
    if let Some(who) = shift_folder::at_work(site, &whole.live) {
        put!(out, "ok archive nothing can move yet: {who}\n");
    }
    for marker in shift_folder::markers(site, &whole.live).unwrap_or_default() {
        put!(
            out,
            "ok archive the runtime marker {} will go\n",
            marker.display()
        );
    }
    out
}

/// Put what a runtime with no named shift left into the folder of the filed shift it is of.
fn merge_unnamed(site: &Site, filing: &Filing<'_>, j: &Journal) -> Rerun {
    // Its records were written with no shift named, so what they leave open is nobody's to carry.
    let records: Vec<&str> = [CONTRACT_FILE, ONE_FILE_LIST, "inbox"]
        .into_iter()
        .filter(|name| filing.live.join(name).is_there())
        .collect();
    if !records.is_empty() {
        return Rerun::Incomplete(format!(
            "{} holds {}, written for no named shift; {OLD_RECORDS_GUIDE}\n",
            filing.live.display(),
            records.join(" and ")
        ));
    }
    let left = match drafts::hold(site) {
        Ok(_held) => filing.file(),
        Err(why) => return Rerun::Failed(why),
    };
    if !left.is_empty() {
        return Rerun::Incomplete(
            left.iter()
                .fold(String::new(), |out, u| format!("{out}{u}\n")),
        );
    }
    archive_journal::close(site, &j.run);
    Rerun::Finished
}

/// The archive of a shift whose folder is gone: every record left before the note was cleared, so
/// only the note is left, and it is cleared unless this is a check. A shift whose archive folder
/// is gone as well is refused.
fn already_filed(
    site: &Site,
    j: &Journal,
    (named, dest): (&str, &Path),
    (whole, check): (&Whole<'_>, bool),
) -> Result<Told, Stop> {
    if !is_plain_folder(dest) {
        return Err(refuse(
            format!(
                "archive of {named} names {} and neither it nor the shift's folder is there",
                j.dest
            ),
            "look for the shift's records by hand; nothing was changed",
        ));
    }
    if check {
        return Ok((
            format!(
                "ok archive of {named} moved every record; {} are in {}; its links and its note are left to settle\n",
                files_under(dest).len(),
                j.dest
            ),
            true,
        ));
    }
    // The folder moved; its links and the pages that list it may not have followed yet.
    if j.whole && whole.file() != 0 {
        return Err(Stop::Incomplete);
    }
    archive_journal::close(site, &j.run);
    Ok((
        format!(
            "ok archive of {named} had finished; {} records are in {}; its note is cleared\n",
            files_under(dest).len(),
            j.dest
        ),
        false,
    ))
}

fn archive(a: &Args) -> Result<String, Stop> {
    let ws = workspace(a)?;
    let site =
        Site::open(&ws, None).map_err(|e| refuse(format!("workspace {e}"), "run ns doctor"))?;
    if !a.file.is_empty() {
        return repair_older::choose(&site, (&a.file, &a.run), a.check);
    }
    let cut = cut_writes(&site, a.check)?;
    if !cut.is_empty() {
        // Said first: what follows is read from whole records.
        let rest = settled(a, &ws, &site);
        return after_cut_writes(cut, a.check, rest);
    }
    settled(a, &ws, &site)
}

/// What a stopped command left half written beside a record, settled first so that every record is
/// whole; with `check`, only said.
fn cut_writes(site: &Site, check: bool) -> Result<String, Stop> {
    let failed = |why: String| {
        refuse(
            format!("archive a stopped command left a record half written: {why}"),
            "fix what it names, then run this again; nothing is lost",
        )
    };
    let found =
        unfinished::find(site).map_err(|e| failed(format!("the records cannot be read: {e}")))?;
    let mut said: Vec<String> = found
        .iter()
        .filter(|one| !one.writer_runs)
        .map(unfinished::Unfinished::said)
        .collect();
    if !check && !said.is_empty() {
        let _held = drafts::hold(site).map_err(failed)?;
        said = unfinished::settle(site).map_err(failed)?;
    }
    let end = if check {
        "ns repair archive settles it"
    } else {
        "it is settled"
    };
    Ok(said.iter().fold(String::new(), |out, one| {
        out + &format!("ok archive {one}; {end}\n")
    }))
}

/// The repair of everything else, with the `cut` writes said before it; a check that found any has
/// something left.
fn after_cut_writes(cut: String, check: bool, rest: Result<String, Stop>) -> Result<String, Stop> {
    match rest {
        Ok(said) if check => {
            print!("{cut}{said}");
            Err(Stop::Incomplete)
        }
        Ok(said) => Ok(cut + &said),
        Err(stop) => {
            print!("{cut}");
            Err(stop)
        }
    }
}

/// What is said when no filing was cut short: the older records, when there are any. A shift the
/// project never had is refused.
fn nothing_cut_short(a: &Args, site: &Site) -> Result<String, Stop> {
    let older = repair_older::file(site, &a.run, a.check)?;
    if !older.said.is_empty() {
        return older.ended(true);
    }
    if a.run.is_empty() {
        return Ok("ok archive nothing was interrupted; nothing changed\n".to_owned());
    }
    let all = shifts::all(site.workspace()).map_err(|e| {
        refuse(
            format!("archive the shifts cannot be read: {e:?}"),
            "run ns doctor",
        )
    })?;
    shifts::named(&all, &a.run)
        .map_err(|why| refuse(format!("archive {why}"), "name one of them with --shift"))?;
    Ok(format!(
        "ok archive nothing was interrupted for {}; nothing changed\n",
        a.run
    ))
}

/// The filings cut short, the folders left over and the older records, settled or said.
fn settled(a: &Args, ws: &Path, site: &Site) -> Result<String, Stop> {
    let journals: Vec<Journal> = archive_journal::all(site)
        .into_iter()
        .filter(|j| a.run.is_empty() || j.run == a.run)
        .collect();
    let leftovers =
        find(site, &a.run).map_err(|e| refuse(format!("archive {e}"), "run ns doctor"))?;
    if journals.is_empty() && leftovers.is_empty() {
        return nothing_cut_short(a, site);
    }
    if !a.check && a.run.is_empty() && journals.len() > 1 {
        let names: Vec<&str> = journals.iter().map(|j| j.run.as_str()).collect();
        return Err(refuse(
            format!(
                "archive several filings were cut short: {}",
                names.join(", ")
            ),
            "finish one at a time: ns repair archive --shift NAME; --check shows each first",
        ));
    }
    let mut out = String::new();
    let mut waits = false;
    for j in &journals {
        let (said, left) = resume_one(ws, site, j, a.check)?;
        out.push_str(&said);
        waits |= left;
    }
    for left in &leftovers {
        // A folder nobody asked to file is only named until its own name is given.
        if a.check || a.run.is_empty() {
            out.push_str(&told(site, left));
            waits = true;
        } else {
            out.push_str(&finish_leftover(ws, site, left)?);
        }
    }
    let older = repair_older::file(site, &a.run, a.check)?;
    out.push_str(&older.said);
    Older {
        said: out,
        left: waits | older.left,
        ..older
    }
    .ended(false)
}

/// What a leftover folder is and what would settle it.
fn told(site: &Site, left: &Leftover) -> String {
    let folder = format!("{}/{}", nightshift_domain::layout::SHIFTS_FOLDER, left.run);
    let settle = format!("ns repair archive --shift {}", left.run);
    match &left.kind {
        Kind::Markers => format!(
            "ok archive {folder} holds only runtime markers nothing uses; {settle} removes it\n"
        ),
        Kind::Unclaimed(files) => unclaimed(&folder, files),
        Kind::Filed { id, filed } => {
            let r = reconcile(&Filing {
                site,
                live: &left.dir,
                filed,
                id,
            });
            let mut out = format!(
                "ok archive {folder} is left of the shift filed as {}: {} of its {} records are there already and read the same; {settle} files the rest\n",
                filed.display(), r.same, r.live
            );
            for rel in &r.differ {
                put!(
                    out,
                    "ok archive {folder}/{rel} differs between the two sides; both are kept; {OLD_RECORDS_GUIDE}\n"
                );
            }
            out
        }
    }
}

fn unclaimed(folder: &str, files: &[String]) -> String {
    format!(
        "ok archive {folder} names no filed shift, so nothing in it is moved or removed: {}; {OLD_RECORDS_GUIDE}\n",
        files.join(", ")
    )
}

/// Settle the one leftover folder the owner named.
fn finish_leftover(ws: &Path, site: &Site, left: &Leftover) -> Result<String, Stop> {
    let folder = format!("{}/{}", nightshift_domain::layout::SHIFTS_FOLDER, left.run);
    let blocked = |why: String| {
        refuse(
            format!("archive {folder} was not settled: {why}"),
            "fix what it names, then run this again; nothing is lost",
        )
    };
    match &left.kind {
        Kind::Unclaimed(files) => {
            print!("{}", unclaimed(&folder, files));
            Err(Stop::Incomplete)
        }
        Kind::Markers => {
            let _held = drafts::hold(site).map_err(blocked)?;
            let kept = shift_folder::retire_markers_of(site, &left.dir).map_err(blocked)?;
            if let Some(first) = kept.first() {
                return Err(blocked(first.to_string()));
            }
            Ok(format!(
                "ok archive {folder} held only runtime markers nothing used; it is removed\n"
            ))
        }
        Kind::Filed { id, filed } => {
            let j = Journal {
                run: left.run.clone(),
                shift_id: id.clone(),
                dest: filed
                    .strip_prefix(site.state().root())
                    .unwrap_or(filed)
                    .to_string_lossy()
                    .replace('\\', "/"),
                date: clock::today(),
                whole: true,
                leftover: true,
                started: clock::local_now(clock::Precision::Minute),
                ..Journal::default()
            };
            archive_journal::open(site, &j)
                .map_err(|e| blocked(format!("its journal was not written: {e}")))?;
            resume_one(ws, site, &j, false).map(|(said, _)| said)
        }
    }
}

/// The record `given` names, by its full path or from the workspace, with no link on the way.
fn record_path(site: &Site, given: &str) -> Result<PathBuf, Stop> {
    let state = site.state().root();
    let asked = Path::new(given);
    let full = if asked.is_absolute() {
        asked.to_path_buf()
    } else {
        site.stored_path(given)
    };
    let inside = full.strip_prefix(state).map_err(|_| {
        refuse(
            format!("record {given} is not one of the project's Nightshift records"),
            format!("name a file under {}", state.display()),
        )
    })?;
    if inside
        .components()
        .any(|c| !matches!(c, std::path::Component::Normal(_)))
    {
        return Err(refuse(
            format!("record {given} is not a plain path"),
            "name the file by its path",
        ));
    }
    let mut at = state.to_path_buf();
    for part in inside.components() {
        at.push(part);
        if at.is_link() {
            return Err(refuse(
                format!("record {} is a link", at.display()),
                "repair the file it points at by hand",
            ));
        }
    }
    Ok(full)
}

/// The versions of a record that survive in Git and read as text: the one of the last commit
/// that touched it, then the staged one, each with where it came from. Versions that agree are
/// one, named for the commit. Git is asked in the workspace, or in the records folder when the
/// project keeps its records outside it.
fn surviving(site: &Site, file: &Path) -> Vec<(String, String)> {
    // `./` has Git read a name from the folder it is asked in, not from the top of the repository.
    let places = [(site.workspace(), ""), (site.state().root(), "./")];
    let Some((at, rel)) = places.into_iter().find_map(|(dir, from)| {
        let rel = file.strip_prefix(dir).ok()?;
        let named = crate::project::paths::shown(rel);
        Some((dir, format!("{from}{named}")))
    }) else {
        return Vec::new();
    };
    let mut found: Vec<(String, String)> = Vec::new();
    let mut take = |source: String, bytes: Option<Vec<u8>>| {
        let Some(text) = bytes
            .and_then(|b| String::from_utf8(b).ok())
            .filter(|t| !t.trim().is_empty())
        else {
            return;
        };
        if !found.iter().any(|(_, known)| *known == text) {
            found.push((source, text));
        }
    };
    let commit = crate::checkout::git::printed(at, &["log", "-n", "1", "--format=%H", "--", &rel])
        .and_then(|b| String::from_utf8(b).ok())
        .map(|h| h.trim().to_owned())
        .filter(|h| !h.is_empty());
    if let Some(commit) = commit {
        let short: String = commit.chars().take(8).collect();
        take(
            format!("commit {short}"),
            crate::checkout::git::printed(at, &["show", &format!("{commit}:{rel}")]),
        );
    }
    take(
        "what Git has staged".to_owned(),
        crate::checkout::git::printed(at, &["show", &format!(":{rel}")]),
    );
    found
}

fn record(a: &Args) -> Result<String, Stop> {
    if a.file.is_empty() {
        return Err(Stop::Usage("record needs --file".into()));
    }
    let ws = workspace(a)?;
    let site =
        Site::open(&ws, None).map_err(|e| refuse(format!("workspace {e}"), "run ns doctor"))?;
    let file = record_path(&site, &a.file)?;
    let bytes = if is_plain_file(&file) {
        fs::read(&file).ok()
    } else {
        None
    };
    let reads = bytes
        .as_ref()
        .is_some_and(|b| std::str::from_utf8(b).is_ok_and(|t| !t.trim().is_empty()));
    if reads {
        return Ok(format!(
            "ok record {} reads as text; nothing to repair\n",
            a.file
        ));
    }
    let mut out = String::new();
    // What is there is kept first, byte for byte, before anything else is written.
    if let Some(bytes) = bytes.as_ref().filter(|b| !b.is_empty()) {
        let kept = PathBuf::from(format!("{}.damaged-{}", file.display(), clock::epoch_now()));
        if kept.is_named() {
            return Err(refuse(
                format!("record {} is already there", kept.display()),
                "run this again in a moment",
            ));
        }
        write::replace_bytes(&kept, bytes).map_err(|e| {
            refuse(
                format!(
                    "record the damaged bytes could not be kept at {}: {e}",
                    kept.display()
                ),
                "free space or fix the folder's permissions; nothing was changed",
            )
        })?;
        put!(
            out,
            "ok record the bytes that were there are kept at {}\n",
            kept.display()
        );
    } else {
        put!(out, "ok record {} is not there, or holds nothing\n", a.file);
    }
    put_back(a, &file, &surviving(&site, &file), out)
}

/// Put a record back from the copies that survive: the one there is, or none when there is
/// none or they disagree. `out` is what was said so far.
fn put_back(
    a: &Args,
    file: &Path,
    copies: &[(String, String)],
    mut out: String,
) -> Result<String, Stop> {
    match copies {
        [] => {
            print!("{out}");
            Err(refuse(
                format!("record {} has no surviving copy in Git", a.file),
                "restore it from a backup, or write it again from what you know; nothing was put back, and nothing is assumed about what it held",
            ))
        }
        [(source, text)] => {
            if let Some(dir) = file.parent() {
                fs::create_dir_all(dir).map_err(|e| {
                    refuse(
                        format!("record the folder {} was not made: {e}", dir.display()),
                        "fix the folder's permissions",
                    )
                })?;
            }
            write::replace(file, text).map_err(|e| {
                refuse(
                    format!("record {} was not written: {e}", a.file),
                    "fix the folder's permissions and run this again; the kept bytes are untouched",
                )
            })?;
            let back = fs::read_to_string(file).is_ok_and(|now| now == *text);
            if !back {
                return Err(refuse(
                    format!("record {} does not read back as written", a.file),
                    "check the disk, then run this again",
                ));
            }
            put!(out, "ok record {} is put back from {source} and reads back; anything written after that is only in the kept bytes: compare the two\n",
                a.file
            );
            Ok(out)
        }
        several => {
            for (n, (source, text)) in several.iter().enumerate() {
                let candidate = PathBuf::from(format!("{}.candidate-{}", file.display(), n + 1));
                write::replace(&candidate, text).map_err(|e| {
                    refuse(
                        format!("record {} was not written: {e}", candidate.display()),
                        "fix the folder's permissions",
                    )
                })?;
                put!(
                    out,
                    "ok record {} is the version from {source}\n",
                    candidate.display()
                );
            }
            put!(out, "ok record the surviving versions of {} disagree, so none was put back: read them, keep the right one as {}, and delete the others\n",
                a.file, a.file
            );
            print!("{out}");
            Err(Stop::Choose)
        }
    }
}

fn hooks(a: &Args) -> Result<String, Stop> {
    if a.host.is_empty() {
        return Err(Stop::Usage("hooks needs --host".into()));
    }
    let (mut host, mut connection) = (String::new(), String::new());
    super::take_place(&a.host, &mut host, &mut connection);
    let account = serde_json::json!({ "connection": connection });
    match crate::app::agents::install_plugin(&host, &account) {
        Ok(agent) => {
            let of_account = agent["connections"]
                .as_array()
                .and_then(|all| all.iter().find(|c| c["id"] == account["connection"]))
                .map(|c| &c["account"]["plugin"])
                .filter(|plugin| plugin.is_object());
            let plugin = of_account.unwrap_or(&agent["plugin"]);
            let hooks = plugin["hooks"].as_str().unwrap_or("unknown").to_owned();
            let hint = plugin["hooksHint"].as_str().unwrap_or("").to_owned();
            let mut out = format!(
                "ok hooks the plugin is installed for {}; its hooks read {hooks}\n",
                a.host
            );
            if hooks != "on" && !hint.is_empty() {
                put!(out, "ok hooks {hint}\n");
            }
            Ok(out)
        }
        Err(
            crate::app::agents::AgentError::Invalid(_, why)
            | crate::app::agents::AgentError::Failed(why),
        ) => Err(refuse(
            format!("hooks {why}"),
            "install the plugin from the host's own guide, then run ns doctor",
        )),
    }
}

/// `ns repair archive|record|hooks ...`.
pub fn run(args: &[String]) -> u8 {
    let done = parse(args).and_then(|a| match a.action.as_str() {
        "archive" => archive(&a),
        "record" => record(&a),
        "hooks" => hooks(&a),
        said => Err(Stop::Usage(super::no_action(said, &ACTIONS))),
    });
    match done {
        Ok(text) => {
            print!("{text}");
            0
        }
        Err(Stop::Usage(message)) => {
            if !message.is_empty() {
                eprintln!("{PREFIX}: {message}");
            }
            USAGE_EXIT
        }
        Err(Stop::Refuse(what, repair)) => {
            println!("refuse {what}\nrepair {repair}");
            REFUSED
        }
        Err(Stop::Choose) => CHOOSE,
        Err(Stop::Incomplete) => INCOMPLETE,
    }
}
