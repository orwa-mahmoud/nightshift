//! Moving a waiting plan's folder into the live shifts, once, checked before and after.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use crate::checkout::work_target;
use crate::planning::plans::Waiting;
use crate::planning::starting;
use crate::planning::starting::Held;
use crate::project::folder_move;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::project::work_mode::WorkMode;
use crate::record::trail;
use crate::shift::shift_log;
use crate::shift::shifts;
use crate::system::clock;
use crate::system::lock::{PidLock, SHORT_WAIT};
use nightshift_domain::agent_identity::Seat;
use nightshift_domain::layout::SHIFTS_FOLDER;
use nightshift_domain::punch::shift_name;

use super::offer::may_move;
use super::{ok, warn, Opts, Run};
use crate::casting;
use crate::verbs::fresh_session::ChosenAgent;

/// The phase name that runs the preflight without writing anything, before the plan moves.
pub(super) const DRY_RUN: &str = "dry-run";

/// The site lock a plan's folder is moved under.
pub(super) fn move_lock(site: &Site) -> Result<PidLock, u8> {
    crate::verbs::hold_records(site, SHORT_WAIT)
}

/// The free folder under `shifts/` a shift called `name` takes, and the shift's own name.
fn free_folder(site: &Site, name: &str) -> Result<(PathBuf, String), u8> {
    let dest = shifts::destination(site, &clock::today(), name).map_err(|e| {
        crate::verbs::refuse(
            &format!("shift no folder can be chosen for it: {e}"),
            Some(&format!(
                "check that {}/{SHIFTS_FOLDER} is a plain folder, then run this again",
                site.records_name()
            )),
        )
    })?;
    let shift = dest
        .file_name()
        .map_or_default(|n| n.to_string_lossy().into_owned());
    Ok((dest, shift))
}

/// Refuses, before anything moves, a plan with an open item whose line names a repository the
/// workspace does not work in.
fn repositories_named(site: &Site, list: &str) -> Result<(), u8> {
    let Ok(chosen) = crate::checkout::repositories::selected(site) else {
        // Why they cannot be read is said with the branch.
        return Ok(());
    };
    let wrong: Vec<String> = nightshift_domain::plan_records::plan("", list, None)
        .items
        .iter()
        .filter(|i| i.is_open_work())
        .filter_map(|i| {
            let why = nightshift_domain::repositories::scope(&i.body, &chosen).err()?;
            Some(format!("item {}: {why}", i.number))
        })
        .collect();
    if wrong.is_empty() {
        return Ok(());
    }
    for why in wrong {
        println!("refuse repositories {why}");
    }
    println!("repair change the Repositories line of each item named, then run this again; the plan stays where it waits");
    Err(1)
}

/// Refuses, before anything moves, a shift whose worktree cannot start on the branch asked for, or a
/// workspace's whose plan `list` names a repository's gate wrongly.
pub(super) fn worktree_ready(site: &Site, o: &Opts, list: &str) -> Result<(), u8> {
    let wrong = match work_target::work_mode(site) {
        Some(WorkMode::Workspace) => {
            crate::verbs::integrate::gates_named(site, list)?;
            repositories_named(site, list)?;
            crate::verbs::start_preflight::unready(site, &o.host, &o.branch, list)
        }
        Some(WorkMode::Repository) => {
            crate::verbs::start_preflight::unready_alone(site, &o.host, &o.branch, list)
        }
        _ => Vec::new(),
    };
    if wrong.is_empty() {
        return Ok(());
    }
    for why in wrong {
        println!("refuse branch {why}");
    }
    println!("repair settle each one, then run this again; nothing was moved or started");
    Err(1)
}

/// The shift a waiting plan became, the plan as it was read, and the start lock it was made under.
pub(super) struct Begun {
    pub(super) shift: String,
    pub(super) snapshot: String,
    pub(super) held: Held,
}

/// The start lock of the site's shift, after any other Start of it is through.
pub(super) fn start_lock(site: &Site) -> Result<Held, u8> {
    starting::hold(site).map_err(|busy| {
        let (why, repair) = busy.told(&site.selected_shift().unwrap_or_default());
        crate::verbs::refuse(&why, Some(&repair))
    })
}

/// Refuses, before anything moves, a background start on an agent that cannot be started, and says
/// what of the plan `w`, whose text is `list`, cannot work as it is written: a Builder, Reviewer or
/// Judge whose agent cannot run, a line nobody can read, a way of finding a winner that finds none.
fn agents_ready(site: &Site, o: &Opts, w: &Waiting, list: &str) -> Result<(), u8> {
    if o.background {
        crate::verbs::host_ready(
            site,
            &asked(o),
            "then run this again; the plan stays where it waits",
        )?;
    }
    for why in casting::ahead(site, &w.key, list, &asked(o)).map_err(|why| unread(&why))? {
        warn(&format!("plan {why}"));
    }
    Ok(())
}

/// The agent the command asks for, once the plan's own line has filled in what it leaves out.
pub(super) fn asked(o: &Opts) -> Seat {
    let some = |v: &String| Some(v.clone()).filter(|v| !v.is_empty());
    Seat {
        host: o.host.clone(),
        connection: some(&o.connection),
        model: some(&o.model),
        effort: some(&o.effort),
    }
}

pub(super) fn unread(why: &str) -> u8 {
    crate::verbs::refuse(
        &format!("character {why}"),
        Some("fix what it names, then run this again"),
    )
}

/// Moves the waiting plan's whole folder into `shifts/`, once, and returns the shift's name and
/// the plan as it was read. The preflight runs first, without writing, on the revision read; the
/// move then runs under the site lock, only while the plan still reads as it did, and is checked
/// afterwards, so a concurrent edit is never lost. `None` when another Start moved it meanwhile: a
/// second Start finds the shift instead.
pub(super) fn begin(
    site: &Site,
    o: &Opts,
    w: &Waiting,
    agent: Option<&ChosenAgent>,
) -> Result<Option<Begun>, u8> {
    let list = w.list(site);
    let read = || {
        crate::shift::punch_file::read(&list)
            .ok()
            .filter(|_| is_plain_file(&list))
    };
    let Some(snapshot) = read() else {
        if !w.dir.holds_folder() {
            return Ok(None);
        }
        if let Some(damage) = crate::shift::punch_file::unread(&list) {
            return Err(crate::verbs::refuse(
                &format!("plan {} cannot be read: {}", list.display(), damage.why),
                Some(damage.repair),
            ));
        }
        return Err(crate::verbs::refuse(
            &format!("plan could not read {}", list.display()),
            Some("check that the plan is readable, then run this again"),
        ));
    };
    if !nightshift_domain::punch::items(&snapshot)
        .iter()
        .enumerate()
        .any(|(nth, item)| nightshift_domain::punch::item_is_open_work(&snapshot, nth, item))
    {
        return Err(crate::verbs::refuse(
            &format!(
                "plan the plan {} has no open item, so it stays where it waits",
                o.plan
            ),
            Some("add an item to the plan, then run this again"),
        ));
    }
    worktree_ready(site, o, &snapshot)?;
    let unmoved = site.of_project();
    let name = shift_name(&snapshot);
    let name = if name.is_empty() { w.key.clone() } else { name };
    let (_, shift) = free_folder(site, &name)?;
    let waiting = site.for_waiting(&shift, &w.dir);
    agents_ready(&waiting, o, w, &snapshot)?;
    let probe = Run {
        o,
        site: waiting,
        name: shift,
        key: w.key.clone(),
        moved_from: None,
        snapshot: snapshot.clone(),
    };
    may_move(&probe, &unmoved, agent)?;
    let _held = move_lock(site)?;
    if !w.dir.holds_folder() {
        return Ok(None);
    }
    if read().as_deref() != Some(snapshot.as_str()) {
        return Err(crate::verbs::refuse(
            &format!(
                "plan the plan {} changed while Start read it; nothing moved",
                o.plan
            ),
            Some("run this again to start the plan as it reads now"),
        ));
    }
    move_plan(site, o, w, &name, snapshot).map(Some)
}

/// Moves the plan `w`, read as `snapshot`, to the shift named after `name`, while the move lock is
/// held.
fn move_plan(
    site: &Site,
    o: &Opts,
    w: &Waiting,
    name: &str,
    snapshot: String,
) -> Result<Begun, u8> {
    // Chosen again under the lock: another plan of this title may have taken the first choice.
    let (dest, shift) = free_folder(site, name)?;
    w.leave_folder(site).map_err(|e| {
        crate::verbs::refuse(
            &format!("plan could not give {} its identity: {e}", w.dir.display()),
            Some(&crate::verbs::write_again(site)),
        )
    })?;
    let told = tell_changes(site, w);
    // Held before the shift can be found, so no other Start prepares it half made.
    let held = start_lock(&site.for_shift(&shift))?;
    let journals = site.path("moves").ok_or_else(|| {
        crate::verbs::refuse(
            "layout this layout keeps no journal for moving a plan",
            Some("run ns doctor, then run this again"),
        )
    })?;
    let moved = folder_move::move_folder(&w.dir, &dest, &journals).map_err(|e| {
        crate::verbs::refuse(
            &format!(
                "move {} could not move to {}: {e}",
                w.dir.display(),
                dest.display()
            ),
            Some(&crate::verbs::write_again(site)),
        )
    })?;
    settled(o, w, &w.list(site), &dest, &snapshot)?;
    let how = match moved {
        folder_move::Moved::Renamed => "",
        folder_move::Moved::Copied => ", copied and verified",
    };
    ok(&format!(
        "plan {} moved to {}/{SHIFTS_FOLDER}/{shift}{how}",
        w.key,
        site.records_name()
    ));
    links_follow(site, w, &shift);
    if let Some(line) = told {
        shift_log::note(&site.for_shift(&shift), &line);
    }
    Ok(Begun {
        shift,
        snapshot,
        held,
    })
}

/// Names what others changed of the rules and of the plan `w`, while the plan still has the path Git
/// knows it by.
fn tell_changes(site: &Site, w: &Waiting) -> Option<String> {
    match crate::verbs::share::changed_by_others(site, &w.folder(site), true) {
        Ok(line) => {
            if let Some(line) = &line {
                ok(line);
            }
            line
        }
        Err(why) => {
            warn(&why);
            None
        }
    }
}

/// Points the links to the plan `w` at the shift it became.
fn links_follow(site: &Site, w: &Waiting, shift: &str) {
    let now = format!("{SHIFTS_FOLDER}/{shift}");
    if let Err(why) = trail::refresh(site, &[(w.folder(site), now)]) {
        warn(&format!(
            "links the records that name this plan still point at its old place until ns pages runs: {why}"
        ));
    }
}

/// The moved folder at `dest` checked against the plan as it was read: a plan that changed while
/// it moved goes back where it waited and Start is refused, so no revision is lost. A shift that
/// starts gets its `.shift-id` record, its id not known yet.
fn settled(o: &Opts, w: &Waiting, list: &Path, dest: &Path, snapshot: &str) -> Result<(), u8> {
    let moved_list = dest.join(list.file_name().unwrap_or_default());
    if crate::shift::punch_file::read(&moved_list).ok().as_deref() != Some(snapshot) {
        let back = fs::rename(dest, &w.dir);
        return Err(crate::verbs::refuse(
            &format!(
                "plan the plan {} changed while it moved; {}",
                o.plan,
                if back.is_ok() {
                    "it is back where it waits"
                } else {
                    "it stays in the shift folder"
                }
            ),
            Some("run this again to start the plan as it reads now"),
        ));
    }
    let id = dest.join(".shift-id");
    if !id.is_named() && fs::write(&id, "unknown\n").is_err() {
        warn(&format!("shift could not write {}", id.display()));
    }
    Ok(())
}
