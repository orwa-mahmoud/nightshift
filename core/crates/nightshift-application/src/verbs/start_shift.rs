//! `ns start-shift`: start a named plan as a shift of its own, in this conversation or in the
//! background. One verdict per line; a refusal is followed by its repair.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use nightshift_domain::assignment_places::{Misread, Place, Placed};
use nightshift_domain::fits;
use nightshift_domain::layout::SHIFTS_FOLDER;
use nightshift_domain::naming::slug;
use nightshift_domain::normal_form::composed;
use nightshift_domain::person::Actor;
use nightshift_domain::plan::owner_template;
use nightshift_domain::plan_records::HostSeat;
use nightshift_domain::punch::{shift_name, ItemState};
use nightshift_domain::rule_effect;
use nightshift_domain::shift_choices::Choices;
use nightshift_domain::worker_choice::launch_choice;
use nightshift_infra::branches::Branches;
use nightshift_infra::deadline::{self, Ask};
use nightshift_infra::fence::{self, Occupant};
use nightshift_infra::host_adapter::{hooks_state, HooksState};
use nightshift_infra::installs::{self, Integration};
use nightshift_infra::person::{self, Nameless};
use nightshift_infra::plan_choice;
use nightshift_infra::plans::Waiting;
use nightshift_infra::prompt::Prompt;
use nightshift_infra::said::Said;
use nightshift_infra::site::Site;
use nightshift_infra::starting::{self, Busy, Held};
use nightshift_infra::state_dir::is_plain_file;
use nightshift_infra::work_mode::WorkMode;
use nightshift_infra::{
    archive, cast, checkouts, clock, folder_move, git, hosts, migrate, plan_record, plans, records,
    resources, rules_check, scaffold, shared_text, shift_branch, shift_history, shift_log,
    shift_records, shifts, trail, usage, work_target, worker, workspace,
};

use super::start_agent::CHOICE_REPAIR;
use crate::casting::{self, Casting};

const USAGE: &str = include_str!("../../usage/start-shift.txt");

/// What the caller asked for.
#[derive(Default)]
struct Opts {
    project: PathBuf,
    plan: String,
    /// The live shift to go on with, by its own name.
    shift: String,
    background: bool,
    host: String,
    settings: String,
    branch: String,
    /// How the Coordinator should name the branch, in the owner's words.
    instruction: String,
    model: String,
    effort: String,
    /// When the shift is to end, as its owner says now.
    length: Option<Ask>,
    extra: Vec<String>,
}

fn usage_error(message: &str) -> u8 {
    eprintln!("start-shift: {message}");
    2
}

fn parse(args: &[String]) -> Result<Opts, u8> {
    let mut o = Opts {
        project: super::host_project(),
        ..Opts::default()
    };
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        let slot = match a {
            "--model" => Some(&mut o.model),
            "--effort" => Some(&mut o.effort),
            "--plan" => Some(&mut o.plan),
            "--shift" => Some(&mut o.shift),
            "--host" => Some(&mut o.host),
            "--settings" => Some(&mut o.settings),
            "--branch" => Some(&mut o.branch),
            "--branch-instruction" => Some(&mut o.instruction),
            _ => None,
        };
        if let Some(slot) = slot {
            let Some(v) = args.get(i + 1) else {
                return Err(usage_error(&format!("{a} needs a value")));
            };
            v.clone_into(slot);
            i += 2;
            continue;
        }
        match a {
            "--project" => {
                let Some(v) = args.get(i + 1) else {
                    return Err(usage_error("--project needs a value"));
                };
                o.project = PathBuf::from(v);
                i += 2;
            }
            "--hours" | "--until" => {
                let Some(v) = args.get(i + 1) else {
                    return Err(usage_error(&format!("{a} needs a value")));
                };
                let length = super::extend::length_of(a, v).map_err(|e| usage_error(&e))?;
                if o.length.replace(length).is_some() {
                    return Err(usage_error("give --hours or --until, once"));
                }
                i += 2;
            }
            "--background" => {
                o.background = true;
                i += 1;
            }
            "--" => {
                o.extra = args[i + 1..].to_vec();
                break;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return Err(2);
            }
            _ => return Err(usage_error(&format!("unknown argument: {a}"))),
        }
    }
    o.plan = o.plan.replace(['\r', '\n'], "");
    match (o.plan.trim().is_empty(), o.shift.is_empty()) {
        (true, true) => return Err(usage_error("--plan or --shift is required")),
        _ if !o.branch.is_empty() && !o.instruction.trim().is_empty() => {
            return Err(usage_error(
                "give --branch or --branch-instruction: a name is used as written",
            ));
        }
        (false, false) => return Err(usage_error("pass --plan or --shift, not both")),
        _ => {}
    }
    if !o.host.is_empty() && !hosts::known(&o.host) {
        return Err(usage_error(&no_coordinator(&o)));
    }
    Ok(o)
}

/// Why the agent `--host` names coordinates no shift of the project, with the agents that can.
fn no_coordinator(o: &Opts) -> String {
    workspace::workspace_root(&o.project)
        .ok()
        .and_then(|ws| Site::open(&ws, None).ok())
        .and_then(|site| cast::cannot_be(&site, cast::rules_role(Place::Coordinator), &o.host))
        .unwrap_or_else(|| super::unknown_host(&o.host))
}

/// A refusal: the verdict, its repair, and the exit status 1.
fn ok(line: &str) {
    println!("ok {line}");
}

fn warn(line: &str) {
    println!("warn {line}");
}

fn first_line(path: &Path) -> String {
    path.is_file()
        .then(|| records::first_line(path))
        .flatten()
        .unwrap_or_default()
}

fn write_line(path: &Path, value: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(path, format!("{value}\n"))
}

/// One shell word, as bash's `%q` writes it.
fn quoted(arg: &str) -> String {
    if arg.is_empty() {
        return "''".to_owned();
    }
    arg.chars().fold(String::new(), |mut out, c| {
        if !(c.is_ascii_alphanumeric() || "_./:=@%+,-".contains(c)) {
            out.push('\\');
        }
        out.push(c);
        out
    })
}

struct Run<'a> {
    o: &'a Opts,
    site: Site,
    name: String,
    key: String,
    /// The folder the plan waited in, when this Start moved it into the shift.
    moved_from: Option<PathBuf>,
    /// The plan as this Start read it and moved it.
    snapshot: String,
}

impl Run<'_> {
    fn ns(&self) -> &Path {
        self.site.state().root()
    }

    /// One Start preflight phase for this shift, its verdicts relayed. `None` on a refusal.
    fn phase(&self, name: &str) -> Option<String> {
        let exe = std::env::current_exe().ok()?;
        let mut cmd = Command::new(exe);
        cmd.arg("start-preflight")
            .arg("--project")
            .arg(self.site.workspace());
        if name == "preflight" {
            cmd.args(["--host", &self.o.host]);
        } else if name == DRY_RUN {
            cmd.args(["--host", &self.o.host, "--dry-run"]);
        } else {
            cmd.args(["--phase", name]);
        }
        let out = cmd
            .env("NIGHTSHIFT_SHIFT", &self.name)
            .env(starting::HELD_BY, std::process::id().to_string())
            .stdin(Stdio::null())
            .output()
            .ok()?;
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        // The dry run before the move says nothing the shift's own preflight repeats after it, unless
        // it refuses.
        let kinds: &[&str] = if name != DRY_RUN {
            &["warn ", "refuse ", "explain ", "repair "]
        } else if out.status.success() {
            &[]
        } else {
            &["refuse ", "explain ", "repair "]
        };
        for line in text.lines() {
            let relayed = kinds.iter().any(|p| line.starts_with(p))
                || (name == "worktree" && line.starts_with("ok worktree "))
                || (name == "snapshot" && line.starts_with("ok character "))
                || (name == "preflight" && line.starts_with("ok resume "));
            if relayed {
                println!("{line}");
            }
        }
        out.status.success().then_some(text)
    }

    /// Whether the plan's record says this shift was started.
    fn start_recorded(&self) -> bool {
        self.site.path("shift-plan-record").is_some_and(|f| {
            fs::read_to_string(f).is_ok_and(|t| {
                t.lines()
                    .any(|l| plan_record::started_shift(l) == Some(self.name.as_str()))
            })
        })
    }

    /// Whether the shift was worked before, so this Start goes on with it.
    fn goes_on(&self) -> bool {
        self.start_recorded() || fence::site_paused(&self.site) || usage::mark_count(&self.site) > 0
    }

    /// The plan's record, which moved with it, names who started this shift and from which
    /// revision. A record an earlier layout staged outside the plan's folder joins it first.
    fn record_start(&self) {
        if self.start_recorded() {
            return;
        }
        let who = person::acting(&self.site, "").unwrap_or_else(|nameless| {
            if nameless != Nameless::Nobody {
                warn(&nameless.what());
            }
            Actor::new(plan_record::UNKNOWN, "")
        });
        let record = match plan_record::take(&self.site, &self.key) {
            Ok(record) => record,
            Err(e) => {
                warn(&format!(
                    "record the record {}/{}.md staged for this plan could not join {}: {e}",
                    self.site.name("plan-records"),
                    self.key,
                    self.site.name("shift-plan-record")
                ));
                let Some(record) = self.site.path("shift-plan-record") else {
                    return;
                };
                record
            }
        };
        let extras = [plan_record::shift_field(&self.name)];
        if plan_record::append(&record, &self.snapshot, "started", &who, &extras).is_ok() {
            ok(&format!("record started by {who}"));
        } else {
            warn(&format!(
                "record the start could not be written to {}",
                super::shown(&self.site, &record)
            ));
        }
    }
}

/// The phase name that runs the preflight without writing anything, before the plan moves.
const DRY_RUN: &str = "dry-run";

/// Where Start finds the plan it was asked for.
enum Located {
    /// Waiting in its own folder under `plans/`.
    Waiting(Waiting),
    /// Already moved into this live shift, by an earlier Start of this clone.
    Started(String),
}

/// The site lock a plan's folder is moved under.
fn move_lock(site: &Site) -> Result<nightshift_infra::lock::PidLock, u8> {
    site.path("lock")
        .and_then(|l| nightshift_infra::lock::PidLock::acquire(&l, LOCK_TRIES))
        .ok_or_else(|| {
            super::refuse(
                "lock another change to the records holds the site lock",
                Some("run this again in a moment"),
            )
        })
}

/// Finish or roll back any move an earlier Start left part way, so every plan is in one place. A
/// journal is only settled under the site lock: until then its move may still be under way.
fn recover_moves(site: &Site) -> Result<(), u8> {
    let Some(journals) = site.path("moves") else {
        return Ok(());
    };
    if fs::read_dir(&journals).map_or(true, |mut e| e.next().is_none()) {
        return Ok(());
    }
    let _held = move_lock(site)?;
    match folder_move::recover(&journals) {
        Ok(done) => {
            for r in done {
                match r {
                    folder_move::Recovered::Finished(to) => {
                        ok(&format!(
                            "move finished the interrupted move into {}",
                            to.display()
                        ));
                    }
                    folder_move::Recovered::RolledBack(from) => ok(&format!(
                        "move rolled back the interrupted move; the plan stays at {}",
                        from.display()
                    )),
                    folder_move::Recovered::Conflict { from, to } => {
                        return Err(super::refuse(
                            &format!(
                                "move an interrupted move left two different copies: {} and {}",
                                from.display(),
                                to.display()
                            ),
                            Some("compare them, keep the one to start and move the other aside, then run this again"),
                        ));
                    }
                }
            }
            Ok(())
        }
        Err(e) => Err(super::refuse(
            &format!("move an interrupted move could not be settled: {e}"),
            Some(&super::write_again(site)),
        )),
    }
}

/// The plan `o.plan` names: waiting in `plans/`, else the live shift it already became, found by
/// its identity, or by its name when only one live shift has it.
fn locate(site: &Site, o: &Opts) -> Result<Located, u8> {
    recover_moves(site)?;
    if let Some(w) = plans::find(site, &o.plan) {
        return Ok(Located::Waiting(w));
    }
    if let Some(shift) = plans::started(site, &o.plan) {
        return started_here(site, shift);
    }
    match live_copies(site, &o.plan).as_slice() {
        [] => Err(super::refuse(
            &format!("plan {}", plans::no_plan(site, &o.plan)),
            Some("name one of them, or write one in the plan room"),
        )),
        [only] => Ok(Located::Started(only.clone())),
        // A title is no identity: which of them goes on is for the owner to say.
        several => Err(super::refuse(
            &format!(
                "plan {} names several live shifts: {}",
                o.plan,
                several.join(", ")
            ),
            Some("name the one to go on with: ns start-shift --shift NAME"),
        )),
    }
}

/// The live shift `shift`, to go on with; one that another clone started is refused.
fn started_here(site: &Site, shift: String) -> Result<Located, u8> {
    if shifts::from_another_clone(site, &shift) {
        return Err(super::refuse(
            &format!("shift {}", shifts::started_elsewhere(&shift)),
            Some(shifts::INSTEAD),
        ));
    }
    Ok(Located::Started(shift))
}

/// The live shifts of this clone started from the plan `name`, else those that may be: those with
/// work left, else the finished ones.
fn live_copies(site: &Site, name: &str) -> Vec<String> {
    let ns = site.state().root();
    let (mut started, mut maybe) = (Vec::new(), Vec::new());
    for r in nightshift_domain::layout::shifts(site.state()) {
        let Some(rel) = nightshift_domain::layout::shift_dir(site.state(), &r) else {
            continue;
        };
        let f = ns.join(&rel).join("punch-list.md");
        if !is_plain_file(&f) || shifts::from_another_clone(site, &r) {
            continue;
        }
        let title = shift_name(&fs::read_to_string(&f).unwrap_or_default());
        match plans::was(site, &r, &title, name) {
            Some(plans::Was::ThatPlan) => started.push(r),
            Some(plans::Was::MaybeThatPlan) => maybe.push(r),
            None => {}
        }
    }
    let found = if started.is_empty() { maybe } else { started };
    let (left, done): (Vec<String>, Vec<String>) = found
        .into_iter()
        .partition(|r| !shift_history::done(&site.for_shift(r)));
    if left.is_empty() {
        done
    } else {
        left
    }
}

/// The live shift in the folder `name`, as the disk writes it.
fn live_shift(site: &Site, name: &str) -> Option<String> {
    nightshift_domain::layout::shifts(site.state())
        .into_iter()
        .find(|s| composed(s) == composed(name))
}

/// The live shift `--shift` names.
fn named(site: &Site, o: &Opts) -> Result<Located, u8> {
    recover_moves(site)?;
    let is_shift = |s: &String| site.layout().agent_field(s, "parent").is_none();
    if let Some(shift) = live_shift(site, &o.shift).filter(is_shift) {
        return started_here(site, shift);
    }
    let live = nightshift_domain::layout::shifts(site.state());
    Err(super::refuse(
        &format!(
            "shift {}",
            fits::LIVE_SHIFT.refusal(&o.shift, live.into_iter().filter(is_shift))
        ),
        Some("name one of them with --shift, or a waiting plan with --plan"),
    ))
}

/// A finished shift is done: nothing starts it again, and its plan worked afresh is another shift.
fn not_finished(site: &Site, shift: &str) -> Result<(), u8> {
    if !shift_history::done(&site.for_shift(shift)) {
        return Ok(());
    }
    Err(super::refuse(
        &format!("shift {shift} is finished, every item of it done"),
        Some("to do the work again, write a plan for it: it starts as a shift of its own. File this one with Archive"),
    ))
}

/// The free folder under `shifts/` a shift called `name` takes, and the shift's own name.
fn free_folder(site: &Site, name: &str) -> Result<(PathBuf, String), u8> {
    let dest = shifts::destination(site, &clock::today(), name).map_err(|e| {
        super::refuse(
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
    let Ok(chosen) = nightshift_infra::repositories::selected(site) else {
        // Why they cannot be read is said with the branch.
        return Ok(());
    };
    let wrong: Vec<String> = nightshift_domain::plan_records::plan("", list, None)
        .items
        .iter()
        .filter(|i| i.state == ItemState::Open)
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
fn worktree_ready(site: &Site, o: &Opts, list: &str) -> Result<(), u8> {
    let wrong = match work_target::work_mode(site) {
        Some(WorkMode::Workspace) => {
            super::integrate::gates_named(site, list)?;
            repositories_named(site, list)?;
            super::start_preflight::unready(site, &o.host, &o.branch, list)
        }
        Some(WorkMode::Repository) => {
            super::start_preflight::unready_alone(site, &o.host, &o.branch, list)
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
struct Begun {
    shift: String,
    snapshot: String,
    held: Held,
}

/// The start lock of the site's shift, after any other Start of it is through.
fn start_lock(site: &Site) -> Result<Held, u8> {
    starting::hold(site).map_err(|Busy(pid)| {
        super::refuse(
            &format!(
                "start another Start of {} is under way (process {pid})",
                site.selected_shift().unwrap_or_default()
            ),
            Some(&format!(
                "run this again once it is through; if it hangs, end process {pid} first"
            )),
        )
    })
}

/// Refuses, before anything moves, a background start on an agent that cannot be started, and says
/// what of the plan `w`, whose text is `list`, cannot work as it is written: a Builder, Reviewer or
/// Judge whose agent cannot run, a line nobody can read, a way of finding a winner that finds none.
fn agents_ready(site: &Site, o: &Opts, w: &Waiting, list: &str) -> Result<(), u8> {
    if o.background {
        super::host_ready(
            site,
            &o.host,
            "then run this again; the plan stays where it waits",
        )?;
    }
    for why in casting::ahead(site, &w.key, list, &asked(o)).map_err(|why| unread(&why))? {
        warn(&format!("plan {why}"));
    }
    Ok(())
}

/// The agent the command asks for, once the plan's own line has filled in what it leaves out.
fn asked(o: &Opts) -> HostSeat {
    let some = |v: &String| Some(v.clone()).filter(|v| !v.is_empty());
    HostSeat {
        host: o.host.clone(),
        model: some(&o.model),
        effort: some(&o.effort),
    }
}

fn unread(why: &str) -> u8 {
    super::refuse(
        &format!("character {why}"),
        Some("fix what it names, then run this again"),
    )
}

/// Moves the waiting plan's whole folder into `shifts/`, once, and returns the shift's name and
/// the plan as it was read. The preflight runs first, without writing, on the revision read; the
/// move then runs under the site lock, only while the plan still reads as it did, and is checked
/// afterwards, so a concurrent edit is never lost. `None` when another Start moved it meanwhile: a
/// second Start finds the shift instead.
fn begin(site: &Site, o: &Opts, w: &Waiting) -> Result<Option<Begun>, u8> {
    let list = w.list(site);
    let read = || {
        fs::read_to_string(&list)
            .ok()
            .filter(|_| is_plain_file(&list))
    };
    let Some(snapshot) = read() else {
        if !w.dir.is_dir() {
            return Ok(None);
        }
        return Err(super::refuse(
            &format!("plan could not read {}", list.display()),
            Some("check that the plan is readable, then run this again"),
        ));
    };
    if !nightshift_domain::punch::items(&snapshot)
        .iter()
        .any(|item| item.state == ItemState::Open)
    {
        return Err(super::refuse(
            &format!(
                "plan {} has no open item, so it stays where it waits",
                o.plan
            ),
            Some("add an item to the plan, then run this again"),
        ));
    }
    worktree_ready(site, o, &snapshot)?;
    agents_ready(&site.for_shift(""), o, w, &snapshot)?;
    let name = shift_name(&snapshot);
    let name = if name.is_empty() { w.key.clone() } else { name };
    let (_, shift) = free_folder(site, &name)?;
    let probe = Run {
        o,
        site: site.for_shift(&shift),
        name: shift,
        key: w.key.clone(),
        moved_from: None,
        snapshot: snapshot.clone(),
    };
    if probe.phase(DRY_RUN).is_none() {
        return Err(super::refuse(
            "preflight the plan was not started and stays where it waits",
            Some("fix what the preflight named, then run this again"),
        ));
    }
    let _held = move_lock(site)?;
    if !w.dir.is_dir() {
        return Ok(None);
    }
    if read().as_deref() != Some(snapshot.as_str()) {
        return Err(super::refuse(
            &format!("plan {} changed while Start read it; nothing moved", o.plan),
            Some("run this again to start the plan as it reads now"),
        ));
    }
    // Chosen again under the lock: another plan of this title may have taken the first choice.
    let (dest, shift) = free_folder(site, &name)?;
    w.leave_folder(site).map_err(|e| {
        super::refuse(
            &format!("plan could not give {} its identity: {e}", w.dir.display()),
            Some(&super::write_again(site)),
        )
    })?;
    // Held before the shift can be found, so no other Start prepares it half made.
    let held = start_lock(&site.for_shift(&shift))?;
    let journals = site.path("moves").ok_or_else(|| {
        super::refuse(
            "layout this layout keeps no journal for moving a plan",
            Some("run ns doctor, then run this again"),
        )
    })?;
    let moved = folder_move::move_folder(&w.dir, &dest, &journals).map_err(|e| {
        super::refuse(
            &format!(
                "move {} could not move to {}: {e}",
                w.dir.display(),
                dest.display()
            ),
            Some(&super::write_again(site)),
        )
    })?;
    settled(o, w, &list, &dest, &snapshot)?;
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
    Ok(Some(Begun {
        shift,
        snapshot,
        held,
    }))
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
    let moved_list = dest.join(
        list.strip_prefix(&w.dir)
            .unwrap_or_else(|_| Path::new("punch-list.md")),
    );
    if fs::read_to_string(&moved_list).ok().as_deref() != Some(snapshot) {
        let back = fs::rename(dest, &w.dir);
        return Err(super::refuse(
            &format!(
                "plan {} changed while it moved; {}",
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
    if fs::symlink_metadata(&id).is_err() && fs::write(&id, "unknown\n").is_err() {
        warn(&format!("shift could not write {}", id.display()));
    }
    Ok(())
}

/// How many times the site lock is tried before Start is refused.
const LOCK_TRIES: u32 = 20;

/// The background worker that works the shift already, by its process, when this Start asked for
/// one: it has nothing left to start. Refuses any other Start of a shift somebody works, and one of
/// a shift whose worker was told to stop and has not left yet, naming who it is.
fn at_work(r: &Run) -> Result<Option<String>, u8> {
    let name = &r.name;
    let Some(by) = fence::occupant(&r.site) else {
        return Ok(None);
    };
    let paused = fence::site_paused(&r.site);
    if let (Occupant::Worker(pid), false, true) = (&by, paused, r.o.background) {
        return Ok(Some(pid.clone()));
    }
    let works = by.works(name);
    let what = match (&by, paused) {
        (Occupant::Worker(pid), true) if !r.site.is_live() => {
            format!("worker process {pid} has not left {name} yet")
        }
        (Occupant::Worker(pid), true) => {
            format!("worker process {pid} still works {name}, which was told to stop")
        }
        (_, true) => format!("session {works}: it was told to stop, and its turn goes on"),
        (_, false) => format!("session {works}"),
    };
    Err(super::refuse(&what, Some(&by.gives_way(&r.site))))
}

/// What this Start asked of a shift whose worker goes on as it was started, each in words.
fn not_applied(r: &Run) -> Vec<String> {
    let (o, site) = (r.o, &r.site);
    let mut out = Vec::new();
    let runs_on = shift_records::session_host(site);
    let settings = first_line(&site.path("member-settings").unwrap_or_default());
    for (what, asked, has) in [
        ("host", &o.host, runs_on),
        ("model", &o.model, shift_records::launch_model(site)),
        ("effort", &o.effort, shift_records::launch_effort(site)),
        ("settings", &o.settings, settings),
    ] {
        if !asked.is_empty() && *asked != has {
            let has = if has.is_empty() {
                "what it was started with".to_owned()
            } else {
                has
            };
            out.push(format!(
                "{what} {asked} was not applied: the worker keeps {has}"
            ));
        }
    }
    if !o.extra.is_empty() {
        out.push(format!(
            "arguments {} were not applied: the worker keeps what it was started with",
            o.extra.join(" ")
        ));
    }
    out
}

/// Says that the length asked for changed nothing, and what does.
fn length_kept(r: &Run) -> Result<(), u8> {
    let Some(at) = until(r)? else {
        return Ok(());
    };
    let now = deadline::in_force(&r.site);
    if now == Some(at) {
        return Ok(());
    }
    warn(&format!(
        "length the shift was not given the end {}: a worker is at work, and it {}",
        deadline::spoken(at),
        now.map_or_else(
            || "goes on without one".to_owned(),
            |now| format!("still ends at {}", deadline::spoken(now))
        )
    ));
    if now.is_some_and(|now| at > now) {
        println!(
            "repair move its end with ns extend --project \"{}\" --shift {} --until {at}",
            r.site.workspace().display(),
            r.name
        );
    } else {
        println!("repair {}", started_anew(r));
    }
    Ok(())
}

/// How a shift at work takes what only a Start gives.
fn started_anew(r: &Run) -> String {
    format!(
        "pause it with ns stop-shift --project \"{}\" --shift {}, and start it this way once its worker has left",
        r.site.workspace().display(),
        r.name
    )
}

fn opening(o: &Opts) -> Result<Site, u8> {
    if !o.model.is_empty() || !o.effort.is_empty() {
        if let Err(e) = launch_choice(
            &nightshift_infra::hosts::spelling(&o.host),
            &o.model,
            &o.effort,
            &o.extra,
        ) {
            return Err(super::refuse(&format!("worker {e}"), Some(CHOICE_REPAIR)));
        }
    }
    let ws = workspace::workspace_root(&o.project).map_err(|e| {
        let (what, repair) = super::unusable(&e);
        super::refuse(&what, Some(&repair))
    })?;
    let ns = workspace::records_folder(&ws);
    let link = fs::symlink_metadata(&ns).is_ok_and(|m| m.file_type().is_symlink());
    let site = (!link && ns.is_dir())
        .then(|| Site::open(&ws, None).ok())
        .flatten();
    let Some(site) = site else {
        return Err(super::refuse(
            &format!("workspace {}", workspace::no_records(&ws)),
            Some("run Setup in the project first"),
        ));
    };
    match migrate::due(&site) {
        Ok(None) => {}
        Ok(Some(why)) | Err(why) => {
            return Err(super::refuse(&format!("layout {why}"), None));
        }
    }
    if !o.settings.is_empty() {
        let problems = rules_check::member_problems(&site, &o.settings);
        if !problems.is_empty() {
            println!(
                "refuse settings {} cannot be selected for this shift",
                o.settings
            );
            for p in problems {
                println!("explain {p}");
            }
            println!("repair name one that is there with --settings, or fix the file, then run this again");
            return Err(1);
        }
    }
    if !o.branch.is_empty() {
        let wrong = super::name_branch::name_problem(&o.branch).map_err(|why| {
            super::refuse(
                &format!("branch {why}"),
                Some("check that git runs, then run this again"),
            )
        })?;
        if let Some(wrong) = wrong {
            return Err(super::refuse(
                &format!("branch {}", wrong.of_name(&o.branch)),
                Some("pass another name, or leave --branch out and the Coordinator names it"),
            ));
        }
    }
    Ok(site)
}

/// The branch and the member settings the shift works with, kept with its runtime files.
fn choices(r: &Run, live: Option<&str>) -> Result<(), u8> {
    let o = r.o;
    let branch_file = r.site.path("shift-branch").unwrap_or_default();
    if let (Some(pid), false) = (live, o.branch.is_empty()) {
        same_branch(r, &branch_file, pid)?;
    }
    if let Some(pid) = live {
        ok(&format!(
            "worker already running for {} (pid {pid})",
            r.name
        ));
        let kept = not_applied(r);
        for what in &kept {
            warn(what);
        }
        if !kept.is_empty() {
            println!("repair {}", started_anew(r));
        }
        length_kept(r)?;
        return Err(0);
    }
    if o.branch.is_empty() || !kept_on(r)? {
        if !o.branch.is_empty() {
            if write_line(&branch_file, &o.branch).is_err() {
                return Err(super::refuse(
                    &format!("branch could not write {}", branch_file.display()),
                    Some(&super::write_again(&r.site)),
                ));
            }
            ok(&format!("branch {}", o.branch));
        }
        keep_choice(r)?;
    }
    let selected = member_settings(r)?;
    if !selected.is_empty() {
        ok(&format!(
            "settings settings/{selected}.json over the team's rules.json, for this shift"
        ));
    }
    Ok(())
}

/// Puts a shift that has a branch to work on onto the one asked for: it is that one, or it takes the
/// name while nothing is built on it. False for a shift that has none yet, whose worktree is still to
/// be made on it.
fn kept_on(r: &Run) -> Result<bool, u8> {
    let (site, name) = (&r.site, &r.o.branch);
    let unwritten =
        |why: String| super::refuse(&format!("branch {why}"), Some(&super::write_again(site)));
    let goes_on = |now: &str, why: &str| {
        super::refuse(
            &format!("branch this shift goes on on {now}, not on {name}: {why}"),
            Some("run this again without --branch"),
        )
    };
    let own = checkouts::recorded(site).map_err(unwritten)?;
    let Some(first) = own.first() else {
        if !r.goes_on() {
            return worktree_ready(site, r.o, &r.snapshot).map(|()| false);
        }
        let now = work_target::work_target(site)
            .ok()
            .and_then(|dir| git::branch(&dir))
            .unwrap_or_default();
        return if now == *name {
            Ok(false)
        } else {
            Err(goes_on(&now, "it works in the checkout itself"))
        };
    };
    let now = &first.worktree.branch;
    if own
        .iter()
        .all(|c| Branches::of(&c.worktree.checkout).same(&c.worktree.branch, name))
    {
        shift_branch::by_owner(site).map_err(|e| unwritten(e.to_string()))?;
        ok(&format!("branch {now} already done"));
        return Ok(true);
    }
    if let Some(why) = shift_branch::settled(site) {
        return Err(goes_on(now, &why));
    }
    if let Some(why) = super::name_branch::taken(&own, name) {
        return Err(goes_on(now, &why));
    }
    shift_branch::rename(site, name, shift_branch::NamedBy::Person).map_err(unwritten)?;
    ok(&format!("branch {name}, which was {now}"));
    Ok(true)
}

/// Keeps who names the shift's branch: the owner, who did, or the Coordinator.
fn keep_choice(r: &Run) -> Result<(), u8> {
    let o = r.o;
    let kept = if o.branch.is_empty() {
        shift_branch::by_coordinator(&r.site, &o.instruction)
    } else {
        shift_branch::by_owner(&r.site).map(|()| true)
    };
    match kept {
        Ok(true) => Ok(()),
        Ok(false) => {
            if !o.instruction.is_empty() {
                warn("branch this shift's branch has its name already, so the instruction changes nothing");
            }
            Ok(())
        }
        Err(e) => Err(super::refuse(
            &format!("branch how it is named could not be kept: {e}"),
            Some(&super::write_again(&r.site)),
        )),
    }
}

/// Checks that the branch asked for is the one the shift's live worker (`pid`) already works on,
/// as `branch_file` records it.
fn same_branch(r: &Run, branch_file: &Path, pid: &str) -> Result<(), u8> {
    let own = checkouts::recorded(&r.site).unwrap_or_default();
    let recorded = own
        .first()
        .map_or_else(|| first_line(branch_file), |c| c.worktree.branch.clone());
    let is_it = own.first().map_or(recorded == r.o.branch, |c| {
        Branches::of(&c.worktree.checkout).same(&recorded, &r.o.branch)
    });
    if is_it {
        return Ok(());
    }
    let shown = if recorded.is_empty() {
        "the current checkout branch".to_owned()
    } else {
        recorded
    };
    Err(super::refuse(
        &format!(
            "branch shift {} already works on {shown} (worker pid {pid})",
            r.name
        ),
        Some("start it again without --branch, or stop that worker first"),
    ))
}

/// The member settings the shift uses: the ones it recorded, or the ones asked for, recorded now.
/// Asking for others than the shift already uses is refused.
fn member_settings(r: &Run) -> Result<String, u8> {
    let o = r.o;
    let selection = r.site.path("member-settings").unwrap_or_default();
    let selected = first_line(&selection);
    if o.settings.is_empty() {
        return Ok(selected);
    }
    if !selected.is_empty() && selected != o.settings {
        return Err(super::refuse(
            &format!(
                "settings shift {} already uses settings/{selected}.json",
                r.name
            ),
            Some("start it again without --settings, or file that shift with Archive first"),
        ));
    }
    if selected.is_empty() && write_line(&selection, &o.settings).is_err() {
        return Err(super::refuse(
            &format!("settings could not write {}", selection.display()),
            Some(&super::write_again(&r.site)),
        ));
    }
    Ok(o.settings.clone())
}

/// The plan's punch list in the shift, the scaffold, and the shift's own worktree rule.
fn place(r: &Run) -> Result<(), u8> {
    place_punch_list(r)?;
    if let Err((_, message)) = scaffold::scaffold(&r.site, &[]) {
        let last = message.lines().last().unwrap_or("").to_owned();
        return Err(super::refuse(
            &format!("scaffold {last}"),
            Some(&super::write_again(&r.site)),
        ));
    }
    let text = r
        .site
        .path("punch-list")
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default();
    own_rules(r, &text)
}

/// The shift's folder inside the records, as the layout names it.
fn run_rel(r: &Run) -> String {
    nightshift_domain::layout::shift_dir(r.site.state(), &r.name)
        .unwrap_or_else(|| format!("{SHIFTS_FOLDER}/{}", r.name))
}

/// The plan as the shift's own punch list reads it, with the shift's own paths.
fn rendered(r: &Run, from: &Path) -> String {
    let ws = archive::written_home(&r.site, "punch-list");
    let rel = run_rel(r);
    let records = archive::written_records(&r.site, &ws);
    let folder = format!("{records}/{rel}");
    let text = owner_template(&r.snapshot, &ws, &records, Some(&folder));
    let text = trail::moved(&r.site, &text, from, &r.ns().join(&rel));
    match r.site.path("punch-list") {
        Some(list) => shared_text::kept(&r.site, &list, &text),
        None => text,
    }
}

/// Activates the plan that moved into the shift as its punch list, in place. A shift that already
/// holds its list keeps it as it is; another plan's punch list is refused.
fn place_punch_list(r: &Run) -> Result<(), u8> {
    let punch = r.site.path("punch-list").unwrap_or_default();
    let name = r.site.name("punch-list");
    if let Some(from) = &r.moved_from {
        let active = rendered(r, from);
        if active != r.snapshot {
            nightshift_infra::write::replace(&punch, &active).map_err(|e| {
                super::refuse(
                    &format!("punch-list could not write {name}: {e}"),
                    Some(&super::write_again(&r.site)),
                )
            })?;
        }
        ok(&format!("punch-list the plan is active as {name}"));
        return Ok(());
    }
    let held = fs::read_to_string(&punch).unwrap_or_default();
    if !is_plain_file(&punch) || slug(&shift_name(&held)) != r.key {
        return Err(super::refuse(
            &format!("shift {} already holds another punch list", r.name),
            Some("pick another plan name, or file that shift with Archive first"),
        ));
    }
    ok(&format!("punch-list {name} holds the plan"));
    Ok(())
}

/// Gives the shift its own rules: the plan's own rules file, which moved into the shift with it,
/// with what a plan written earlier says in lines of its own and, in repository mode, a worktree of
/// its own. A shift that goes on keeps its rules as they are. A length the plan chose becomes the
/// shift's deadline.
fn own_rules(r: &Run, text: &str) -> Result<(), u8> {
    let rules_rel = r
        .site
        .table()
        .path_at(nightshift_domain::layout::LAYOUT_VERSION, "rules")
        .map(str::to_owned);
    let Some(rules_rel) = rules_rel else {
        return Err(super::refuse(
            "rules this layout names no rules file",
            Some("run ns doctor, then run this again"),
        ));
    };
    let run_rules = r.ns().join(run_rel(r)).join(rules_rel);
    let held = plan_choice::read_rules(&run_rules).map_err(|why| {
        super::refuse(
            &format!("rules {why}"),
            Some("fix the file, then run this again"),
        )
    })?;
    let choices = Choices::from_rules(&held).or(Choices::of(text));
    // The plan's length is the shift's first one: a shift that goes on keeps what is left of it, or
    // what its owner said since.
    let hours = choices.hours.filter(|h| *h > 0);
    if let Some(hours) = hours.filter(|_| r.o.length.is_none() && !r.goes_on()) {
        give_deadline(r, hours)?;
    }
    if r.goes_on() && fs::symlink_metadata(&run_rules).is_ok() {
        return Ok(());
    }
    let mut rules = serde_json::Map::new();
    if work_target::work_mode(&r.site) != Some(WorkMode::Artifact) {
        rules.insert(
            "shift".to_owned(),
            serde_json::json!({ "isolation": rule_effect::of_a_plan("shift.isolation") }),
        );
    }
    choices.into_rules(&mut rules);
    // What the plan's own file says stands over what is worked out here.
    for (block, said) in &held {
        match (
            rules
                .get_mut(block)
                .and_then(serde_json::Value::as_object_mut),
            said,
        ) {
            (Some(worked), serde_json::Value::Object(said)) => worked.extend(said.clone()),
            _ => {
                rules.insert(block.clone(), said.clone());
            }
        }
    }
    if rules == held {
        return Ok(());
    }
    plan_choice::write_rules(&run_rules, &rules).map_err(|e| {
        super::refuse(
            &format!("rules could not write {}: {e}", run_rules.display()),
            Some(&super::write_again(&r.site)),
        )
    })
}

/// Sets the shift's quitting time `hours` from now, unless it already has one.
fn give_deadline(r: &Run, hours: u64) -> Result<(), u8> {
    let Some(file) = r.site.path("deadline") else {
        return Ok(());
    };
    if fs::symlink_metadata(&file).is_ok() && !fence::deadline_passed(&r.site) {
        return Ok(());
    }
    let until = nightshift_infra::clock::epoch_now()
        + i64::try_from(hours.saturating_mul(3600)).unwrap_or(i64::MAX);
    let made = file.parent().map_or(Ok(()), fs::create_dir_all);
    made.and_then(|()| nightshift_infra::write::replace(&file, &format!("{until}\n")))
        .map_err(|e| {
            super::refuse(
                &format!("deadline could not write {}: {e}", file.display()),
                Some(&super::write_again(&r.site)),
            )
        })?;
    ok(&format!("length the plan ends this shift after {hours}h"));
    Ok(())
}

/// When the shift is to end, as its owner says now: whole hours from this moment, or a time still
/// to come.
fn until(r: &Run) -> Result<Option<i64>, u8> {
    let now = clock::epoch_now();
    let to = match &r.o.length {
        None => return Ok(None),
        Some(Ask::Hours(n)) => n.checked_mul(3600).and_then(|s| now.checked_add(s)),
        Some(Ask::Until(at)) => Some(*at),
    };
    to.filter(|at| *at > now).map(Some).ok_or_else(|| {
        super::refuse(
            "length the shift cannot end at that time",
            Some("name a time still to come"),
        )
    })
}

/// Gives the shift the end its owner named, in place of any it had.
fn lasts(r: &Run, until: Option<i64>) -> Result<(), u8> {
    let Some(at) = until else {
        return Ok(());
    };
    deadline::give(&r.site, at)
        .map_err(|why| super::refuse(&format!("length {why}"), Some(&super::write_again(&r.site))))
}

/// Says so when nothing shows that `host` runs the hooks of its copy: the worker binds no
/// conversation that could tell, as a shift started from one does.
fn hooks_unseen(host: &str) {
    let Integration::Installed { root } = installs::integration(host) else {
        return;
    };
    if hooks_state(host, &root) != HooksState::On {
        let trust = hosts::field(host, "HOOKS_TRUST").unwrap_or_default();
        warn(&format!("hooks nothing shows that {host} runs Nightshift's hooks; without them no gate holds this shift and no guard protects it. {trust}"));
    }
}

fn phases(r: &Run, until: Option<i64>) -> Result<(), u8> {
    let Some(preflight) = r.phase("preflight") else {
        return Err(super::refuse(
            "preflight the shift was not started",
            Some("fix what the preflight named, then run this again"),
        ));
    };
    if r.o.background
        && preflight
            .lines()
            .any(|l| l.starts_with("warn permissions "))
    {
        warn("permissions in the background nobody can answer a prompt: the first one stops the worker at once");
    }
    if r.o.background {
        hooks_unseen(&r.o.host);
    }
    // The policy the shift ran with may be back only now.
    lasts(r, until)?;
    if let Some(at) = until {
        ok(&format!(
            "length the shift ends at {}",
            deadline::spoken(at)
        ));
    }
    if r.phase("snapshot").is_none() {
        return Err(super::refuse(
            "snapshot the shift's policy could not be recorded",
            Some("run ns doctor, then run this again"),
        ));
    }
    if r.phase("worktree").is_none() {
        return Err(super::refuse(
            "worktree the shift has no worktree",
            Some("fix what the worktree step named, then run this again"),
        ));
    }
    Ok(())
}

/// The command the coordinator runs again, with room after `--` for the option the CLI asked for.
fn retry_run(o: &Opts) -> String {
    let mut cmd = format!(
        "ns start-shift {} {} --host {}",
        if o.shift.is_empty() {
            "--plan"
        } else {
            "--shift"
        },
        quoted(if o.shift.is_empty() {
            &o.plan
        } else {
            &o.shift
        }),
        quoted(&o.host)
    );
    if o.background {
        cmd.push_str(" --background");
    }
    for (flag, v) in [
        ("--settings", &o.settings),
        ("--branch", &o.branch),
        ("--branch-instruction", &o.instruction),
        ("--model", &o.model),
        ("--effort", &o.effort),
    ] {
        if !v.is_empty() {
            cmd.push(' ');
            cmd.push_str(flag);
            cmd.push(' ');
            cmd.push_str(&quoted(v));
        }
    }
    match o.length {
        Some(Ask::Hours(n)) => put!(cmd, " --hours {n}"),
        Some(Ask::Until(at)) => put!(cmd, " --until {at}"),
        None => {}
    }
    cmd.push_str(" --");
    for arg in &o.extra {
        cmd.push(' ');
        cmd.push_str(&quoted(arg));
    }
    cmd
}

/// Arm the shift and start its worker; a worker that exits at once is refused with its message.
fn launch(
    r: &Run,
    program: &str,
    project_env: &str,
    scope: &str,
    prompt: &Prompt,
    work: &Path,
) -> Result<u32, u8> {
    let o = r.o;
    let site = &r.site;
    let armed = site.path("armed").unwrap_or_default();
    if fs::write(&armed, "").is_err() {
        return Err(super::refuse(
            &format!("armed could not write {}", armed.display()),
            Some(&super::write_again(site)),
        ));
    }
    let disarm = || {
        if let Err(e) = fs::remove_file(&armed) {
            eprintln!("start-shift: {} was not removed: {e}", armed.display());
        }
    };
    let out = site.path("worker-output").unwrap_or_default();
    let exe = std::env::current_exe().unwrap_or_default();
    // The record names the connection; an agent this worker starts may run on another one.
    let connection = std::env::var(worker::CONNECTION_ENV).unwrap_or_default();
    std::env::remove_var(worker::CONNECTION_ENV);
    let spec = worker::Spec {
        ns: &exe,
        host: &o.host,
        work,
        project_env,
        output: &out,
        scope,
        prompt,
        model: &o.model,
        effort: &o.effort,
        extra: &o.extra,
        env: &[(resources::INDEX.to_owned(), "0".to_owned())],
        connection: &connection,
    };
    let pid = match worker::start_background(site, &spec) {
        Ok(pid) => pid,
        Err(e) => {
            disarm();
            let (why, repair) = e.words(&o.host, program);
            shift_log::note(site, &format!("no worker was started: {why}"));
            return Err(super::refuse(
                &format!("worker {why}"),
                Some(&format!("{repair}, then run this again")),
            ));
        }
    };
    if !nightshift_infra::worker::stays_up(pid) {
        disarm();
        let said = worker::cli_text(&out);
        return Err(super::refuse(
            &format!("worker the {} CLI exited at once: {said}", o.host),
            Some(&super::cli_repair(&o.host, &said, &retry_run(o))),
        ));
    }
    Ok(pid)
}

/// Start the shift's headless worker and its watchman.
fn background(r: &Run) -> Result<(), u8> {
    let o = r.o;
    let site = &r.site;
    let project_env = hosts::field(&o.host, "PROJECT_ENV")
        .unwrap_or_default()
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_owned();
    let fresh = rules_check::rule(
        site,
        "freshRevivalPrompt",
        std::env::var("NIGHTSHIFT_FRESH_PROMPT").ok().as_deref(),
    );
    let prompt = site.for_shift(&r.name).expand(&fresh);
    if prompt.is_empty() {
        return Err(super::refuse(
            &format!(
                "rules freshRevivalPrompt is missing from {}",
                site.name("rules")
            ),
            Some("run Setup again, then run this again"),
        ));
    }
    let prompt = cast::told(site, worker::coordinator_prompt(site, &prompt));
    let (scope, program) = super::host_ready(site, &o.host, "then run this again")?;
    let Ok(work) = work_target::work_target(site) else {
        return Err(super::refuse(
            "worktree the folder the shift would work in cannot be found",
            Some("run ns doctor, then run this again"),
        ));
    };
    // The worker's own session names its host: an agent it starts may run on another one.
    std::env::remove_var(hosts::HOST_ENV);
    let pid = launch(r, &program, &project_env, &scope, &prompt, &work)?;
    if let Err(e) = shift_log::append(
        site,
        &format!("shift {} started in the background (pid {pid})", r.name),
    ) {
        eprintln!("start-shift: the shift log was not written: {e}");
    }
    ok(&format!("worker started for {} (pid {pid})", r.name));
    let is_owners = !worker::owner_agent(site).is_empty();
    if let Some(said) = prompt.held_back(&program).filter(|_| is_owners) {
        ok(&format!("private {said}"));
    }
    r.record_start();
    watchman(r);
    Ok(())
}

/// What a start says of a watchman that did not arm, around the shift's name.
const UNARMED: [&str; 2] = [
    "watchman did not arm for ",
    ", so nothing revives its worker if it dies: ",
];

/// Why the watchman of the shift a start started did not arm, from what the start printed; `None`
/// when it armed.
pub(crate) fn unarmed(said: &str) -> Option<Said> {
    let [opens, because] = UNARMED;
    said.lines().find_map(|line| {
        let (_shift, why) = line
            .strip_prefix("warn ")?
            .strip_prefix(opens)?
            .split_once(because)?;
        Some(super::start_watchman::not_armed(why.to_owned()))
    })
}

fn watchman(r: &Run) {
    match super::start_watchman::arm(&r.site, &r.o.host) {
        Ok(said) => ok(&said),
        Err(why) => {
            let [opens, because] = UNARMED;
            warn(&format!("{opens}{}{because}{why}", r.name));
            println!(
                "repair run NIGHTSHIFT_SHIFT={} ns start-watchman --host {}",
                r.name, r.o.host
            );
        }
    }
}

/// The punch list the start is about, and the site that keeps its characters: the waiting plan's,
/// or the started shift's own.
fn named_list(site: &Site, o: &Opts) -> Option<(Site, String)> {
    let read = |file: PathBuf| fs::read_to_string(file).ok();
    if let Some(text) = plans::list_of(site, &o.plan).and_then(read) {
        return Some((site.for_shift(""), text));
    }
    let shift = if o.shift.is_empty() {
        plans::started(site, &o.plan).or_else(|| {
            Some(live_copies(site, &o.plan))
                .filter(|c| c.len() == 1)?
                .pop()
        })?
    } else {
        live_shift(site, &o.shift)?
    };
    let own = site.for_shift(&shift);
    let text = own.path("punch-list").and_then(read)?;
    Some((own, text))
}

/// The agent a shift goes on with when nobody names another now: `said`, the one its list names, else
/// `ran`, the one that worked it. A list that names a host alone leaves that host the model and the
/// effort it worked on.
pub(crate) fn goes_on_with(said: Option<HostSeat>, ran: Option<HostSeat>) -> Option<HostSeat> {
    match (said, ran) {
        (Some(said), Some(ran))
            if said.model.is_none() && said.effort.is_none() && said.host == ran.host =>
        {
            Some(ran)
        }
        (said, ran) => said.or(ran),
    }
}

/// The start with the agent it runs on, the model and the effort the command names checked by what
/// that agent's host listed. Without a background worker nothing takes them, which is said.
fn chosen(o: Opts) -> Result<Opts, u8> {
    let names_model = !o.model.is_empty() || !o.effort.is_empty();
    let o = with_main(o)?;
    if !o.background && (names_model || !o.extra.is_empty()) {
        warn("worker --model, --effort and what follows -- are for a worker in the background, and this start has none: the conversation that works the shift keeps its own; add --background to start one with them");
    } else if names_model {
        super::check_model(&o.host, &o.model, &o.effort)
            .map_err(|why| super::refuse(&format!("worker {why}"), Some(CHOICE_REPAIR)))?;
    }
    Ok(o)
}

/// The start with the agent the plan's own `Main:` line comes to: the host, the model and the effort
/// the command leaves out. What the command does say wins.
fn with_main(mut o: Opts) -> Result<Opts, u8> {
    let site = opening(&o)?;
    let named = named_list(&site, &o);
    // A shift that goes on goes on where it was worked.
    let ran = named
        .as_ref()
        .and_then(|(own, _)| shift_records::coordinator_seat(own))
        .filter(|seat| hosts::known(&seat.host));
    let is_named = !o.host.is_empty();
    let is_found = named.is_some();
    let main = named.map(|(own, text)| {
        let (placed, misread) = cast::places_in(&own, &text);
        let misread = misread.into_iter().find(Misread::is_coordinators);
        (own, placed, misread)
    });
    let is_said = |placed: &[Placed]| {
        placed
            .iter()
            .any(|p| p.place == Place::Coordinator && !p.lines.is_empty())
    };
    let (own, placed) = match main {
        Some((_, _, Some(misread))) if !is_named => return Err(super::refuse(
            &format!("plan {misread}"),
            Some(
                "change that line of the plan, or name the agent with --host, then run this again",
            ),
        )),
        Some((own, placed, None)) if is_said(&placed) => (own, placed),
        _ if is_named => return Ok(o),
        _ => {
            let Some(ran) = ran else {
                if !is_found {
                    // A plan or a shift there is none of is what stands in the way, not its agent.
                    find(&site, &o)?;
                }
                return Err(usage_error(&format!(
                    "--host is required: the plan has no Main line. {}",
                    super::hosts_to_pass()
                )));
            };
            runs_on(&mut o, ran);
            return Ok(o);
        }
    };
    let casting = Casting::of(&own).map_err(|why| unread(&why))?;
    let named = asked(&o);
    let who = casting
        .coordinator(&placed, is_named.then_some(&named))
        .map_err(|why| unread(&why))?;
    let problems: Vec<String> = who.character_problems().map(ToString::to_string).collect();
    if !problems.is_empty() {
        return Err(super::refuse(
            &format!("character {}", problems.join("; ")),
            Some("change the plan's Main line, then run this again"),
        ));
    }
    let said = who.assignment();
    let Some(seat) = said.seat.clone() else {
        return Err(usage_error(&format!(
            "--host is required: the plan's Main line names no agent. {}",
            super::hosts_to_pass()
        )));
    };
    if !hosts::known(&seat.host) {
        return Err(usage_error(&format!(
            "the plan's Main line names {}, which cannot coordinate a shift. {}",
            seat.host,
            super::hosts_to_pass()
        )));
    }
    if !is_named {
        ok(&format!("main {said}"));
    }
    let ran = ran.filter(|_| !is_named);
    if let Some(seat) = goes_on_with(Some(seat), ran) {
        o.host = seat.host;
        o.model = seat.model.unwrap_or_default();
        o.effort = seat.effort.unwrap_or_default();
    }
    Ok(o)
}

/// The start on `seat`, with the model and the effort the command names over the seat's own.
fn runs_on(o: &mut Opts, seat: HostSeat) {
    o.host = seat.host;
    if o.model.is_empty() && o.effort.is_empty() {
        o.model = seat.model.unwrap_or_default();
        o.effort = seat.effort.unwrap_or_default();
    }
}

/// A shift whose items left are all stopped at their budget has nothing to work until its owner
/// opens one again.
fn something_to_do(shift: &str, list: &str) -> Result<(), u8> {
    let items = nightshift_domain::punch::items(list);
    let any = |state: ItemState| items.iter().any(|i| i.state == state);
    if any(ItemState::Open) || !any(ItemState::Stopped) {
        return Ok(());
    }
    Err(super::refuse(
        &format!("shift {shift} has no open item: every one left is stopped at its budget"),
        Some("raise the Budget line of an item and change its box back to `- [ ]`, then run this again"),
    ))
}

/// The plan or the shift the command names.
fn find(site: &Site, o: &Opts) -> Result<Located, u8> {
    if o.shift.is_empty() {
        locate(site, o)
    } else {
        named(site, o)
    }
}

/// How long Start waits for the worker of a paused shift to be gone, and how often it looks.
const LEAVES_WITHIN: Duration = Duration::from_secs(10);
const LOOKS_EVERY: Duration = Duration::from_millis(200);

/// Waits a short while for a worker that was told to stop, or has just ended the shift, to be gone.
/// One that stays longer is refused by [`at_work`].
fn let_leave(site: &Site) {
    let until = Instant::now() + LEAVES_WITHIN;
    while Instant::now() < until
        && fence::site_paused(site)
        && matches!(fence::occupant(site), Some(Occupant::Worker(_)))
    {
        std::thread::sleep(LOOKS_EVERY);
    }
}

/// A shift that was started before: the key of its plan, its punch list, and its start lock.
fn going_on(site: &Site, shift: &str) -> Result<(String, String, Held), u8> {
    let held = start_lock(&site.for_shift(shift))?;
    // Before the punch list is read: the worker may still write its last words there.
    let_leave(&site.for_shift(shift));
    not_finished(site, shift)?;
    let text = site
        .for_shift(shift)
        .path("punch-list")
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default();
    something_to_do(shift, &text)?;
    // Found by its identity or its name: the shift's own title is the plan's key, or is no key.
    Ok((slug(&shift_name(&text)), text, held))
}

fn start(o: &Opts) -> Result<(), u8> {
    let site = opening(o)?;
    if o.shift.is_empty() && slug(&o.plan).is_empty() {
        return Err(super::refuse(
            &format!("plan {} has no letters or digits to name it by", o.plan),
            None,
        ));
    }
    // Held until the shift is at work, or refused.
    let (run, key, moved_from, snapshot, _start) = loop {
        match find(&site, o)? {
            Located::Waiting(w) => {
                if let Some(b) = begin(&site, o, &w)? {
                    break (b.shift, w.key.clone(), Some(w.dir), b.snapshot, b.held);
                }
            }
            Located::Started(shift) => {
                let (key, text, held) = going_on(&site, &shift)?;
                break (shift, key, None, text, held);
            }
        }
    };
    let site = site.for_shift(&run);
    ok(&format!("shift {run}"));
    let r = Run {
        o,
        site,
        name: run,
        key,
        moved_from,
        snapshot,
    };
    let live = at_work(&r)?;
    match choices(&r, live.as_deref()) {
        Err(0) => return Ok(()),
        Err(code) => return Err(code),
        Ok(()) => {}
    }
    place(&r)?;
    let until = until(&r)?;
    lasts(&r, until)?;
    phases(&r, until)?;
    if !o.background {
        r.record_start();
        if let Some(ask) = shift_branch::ask(&r.site, "ns") {
            ok(&format!("branch-name {ask}"));
        }
        ok(&format!(
            "next run Start in this conversation with NIGHTSHIFT_SHIFT={}",
            r.name
        ));
        return Ok(());
    }
    background(&r)
}

/// `ns start-shift --project DIR (--plan NAME | --shift NAME) [--host HOST] [--background] [--settings NAME]
/// [--branch NAME | --branch-instruction TEXT] [--model NAME] [--effort LEVEL] [-- CLI-arg...]`.
pub fn run(args: &[String]) -> u8 {
    let o = match parse(args).and_then(chosen) {
        Ok(o) => o,
        Err(code) => return code,
    };
    match start(&o) {
        Ok(()) => 0,
        Err(code) => code,
    }
}
