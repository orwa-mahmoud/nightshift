//! `ns start-shift`: start a named plan as a shift of its own, in this conversation or in the
//! background. One verdict per line; a refusal is followed by its repair.

mod background;
mod branch;
mod find;
mod moving;
mod occupied;
mod offer;
mod place;
mod seat;

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use crate::system::process::{Command, Run as _, Stdio};
use std::path::{Path, PathBuf};

use crate::attestation;
use crate::crew::cast;
use crate::host::hosts;
use crate::planning::plan_choice;
use crate::planning::plan_record;
use crate::planning::starting;
use crate::project::person;
use crate::project::person::Nameless;
use crate::project::site::Site;
use crate::project::workspace;
use crate::record::migrate;
use crate::record::records;
use crate::rules::rules_check;
use crate::rules::rules_loader;
use crate::shift::deadline::Ask;
use crate::shift::shift_branch;
use crate::shift::shifts;
use nightshift_domain::assignment_places::Place;
use nightshift_domain::attestation::{Role, PLAN_STARTED};
use nightshift_domain::naming::slug;
use nightshift_domain::person::Actor;
use nightshift_domain::punch::count_boxes;
use nightshift_domain::shift_choices::Choices;
use nightshift_domain::worker_choice::launch_choice;

use super::fresh_session::ChosenAgent;
use super::quoted;
use super::start_agent::CHOICE_REPAIR;
use background::{background, phases};
use branch::choices;
use find::{find, Located};
use moving::{begin, DRY_RUN};
use occupied::{at_work, going_on};
use offer::may_go_on;
use place::{lasts, place, until};
use seat::chosen;

pub(crate) use background::unarmed;
pub(crate) use seat::goes_on_with;

const USAGE: &str = include_str!("../../usage/start-shift.txt");

/// What the caller asked for.
#[derive(Default)]
struct Opts {
    project: PathBuf,
    plan: String,
    /// The live shift to go on with, by its own name.
    shift: String,
    background: bool,
    /// Go on here, however big the conversation is, without offering a fresh session.
    no_offer: bool,
    /// Prepare the shift for a later start, with no offer: Schedule's own flag.
    for_later: bool,
    host: String,
    /// The provider connection of that host; empty for its default one.
    connection: String,
    /// What the worker's environment gains for that connection.
    environment: Vec<(String, String)>,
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
            "--host" => {
                let Some(v) = args.get(i + 1) else {
                    return Err(usage_error("--host needs a value"));
                };
                super::take_place(v, &mut o.host, &mut o.connection);
                i += 2;
            }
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
            "--no-offer" => {
                o.no_offer = true;
                i += 1;
            }
            "--for-later" => {
                o.for_later = true;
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
    if o.for_later && o.no_offer {
        return Err(usage_error("give --for-later or --no-offer, not both"));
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

fn ok(line: &str) {
    println!("ok {line}");
}

fn warn(line: &str) {
    println!("warn {line}");
}

fn first_line(path: &Path) -> String {
    path.holds_file()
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

    /// The shift's site as its worker reads it once this start goes on: with the member settings the
    /// start names, which the shift records only then.
    fn as_started(&self) -> Site {
        self.site.for_start(&self.o.settings)
    }

    /// One Start preflight phase for this shift: whether it passed, and what it printed.
    fn preflight(&self, name: &str) -> Option<(bool, String)> {
        let exe = crate::system::env::current_exe().ok()?;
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
            .env(
                starting::HELD_BY,
                crate::system::env::process_id().to_string(),
            )
            .stdin(Stdio::null())
            .output()
            .ok()?;
        let text = crate::system::process::all_it_said(&out);
        Some((out.status.success(), text))
    }

    /// One Start preflight phase for this shift, its verdicts relayed. `None` on a refusal.
    fn phase(&self, name: &str) -> Option<String> {
        let (passed, text) = self.preflight(name)?;
        // The dry run before the move says nothing the shift's own preflight repeats after it, unless
        // it refuses.
        let kinds: &[&str] = if name != DRY_RUN {
            &["warn ", "refuse ", "explain ", "repair "]
        } else if passed {
            &[]
        } else {
            &["refuse ", "explain ", "repair "]
        };
        for line in text.lines() {
            let relayed = kinds.iter().any(|p| line.starts_with(p))
                || (name == "worktree" && line.starts_with("ok worktree "))
                || (name == "snapshot" && line.starts_with("ok character "))
                || (name == "preflight"
                    && ["ok resume ", "ok pulled ", "ok may-do "]
                        .iter()
                        .any(|p| line.starts_with(p)))
                || (name == "worktree"
                    && ["ok record ", "ok keep "]
                        .iter()
                        .any(|p| line.starts_with(p)));
            if relayed {
                println!("{line}");
            }
        }
        passed.then_some(text)
    }

    /// Whether the Start preflight would let this shift start, asked without a write or a word. The
    /// end this start gives the shift, from the command or from its plan, is kept only once it goes
    /// on, so it answers a refusal for want of a deadline here.
    fn may_start(&self) -> bool {
        let Some((passed, text)) = self.preflight(DRY_RUN) else {
            return false;
        };
        let refused: Vec<&str> = text
            .lines()
            .filter(|line| line.starts_with("refuse "))
            .collect();
        let is_given_an_end =
            self.o.length.is_some() || self.plans_hours(&self.plans_choices()).is_some();
        let lacks_only_an_end =
            matches!(refused[..], [only] if only.starts_with("refuse deadline "));
        passed || (is_given_an_end && lacks_only_an_end)
    }

    /// Whether the plan's record says this shift was started.
    fn start_recorded(&self) -> bool {
        plan_record::start_recorded(&self.site, &self.name)
    }

    /// Whether the shift was worked before, so this Start goes on with it.
    fn goes_on(&self) -> bool {
        shifts::goes_on(&self.site, &self.name)
    }

    /// The choices the plan makes for its shift: what its own rules file keeps, over what its text
    /// says. A file that cannot be read gives none here; the start refuses it once it goes on.
    fn plans_choices(&self) -> Choices {
        let held = rules_loader::shift_file_path(&self.site)
            .and_then(|file| plan_choice::read_rules(&file).ok())
            .unwrap_or_default();
        Choices::from_rules(&held).or(Choices::of(&self.snapshot))
    }

    /// How many hours the plan's `choices` give the shift. Its length is the shift's first one: a
    /// shift that goes on keeps what is left of it, or what its owner said since.
    fn plans_hours(&self, choices: &Choices) -> Option<u64> {
        let hours = choices.hours.filter(|h| *h > 0);
        hours.filter(|_| self.o.length.is_none() && !self.goes_on())
    }

    /// The plan's record, which moved with it, names who started this shift and from which
    /// revision. A record an earlier layout staged outside the plan's folder joins it first.
    fn record_start(&self) -> Result<(), u8> {
        if self.start_recorded() {
            return Ok(());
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
                    return Ok(());
                };
                record
            }
        };
        let extras = [plan_record::shift_field(&self.name)];
        // As the shift has it now, which is what a signature of the start binds to: moving a plan
        // writes its new folder into its contract.
        let started = crate::shift::punch_file::text(&self.site);
        if plan_record::append(&record, &started, plan_record::STARTED, &who, &extras).is_ok() {
            ok(&format!("record started by {who}"));
            self.sign_start()
        } else {
            warn(&format!(
                "record the start could not be written to {}",
                super::shown(&self.site, &record)
            ));
            Ok(())
        }
    }

    /// Sign the start that was just recorded. A signature that cannot be made is a warning beside
    /// it, except when the rules require the person's own.
    fn sign_start(&self) -> Result<(), u8> {
        let req = attestation::request(
            PLAN_STARTED,
            &format!("plan:{}", self.key),
            "started",
            Role::Executed,
        );
        let did = attestation::did_of_call(&self.site, &req, false);
        match attestation::after_verb(&self.site, did.clone(), req.clone()) {
            Ok(done) => {
                attestation::tell(&done);
                if let Some(w) = done.warning {
                    warn(&w);
                }
                // A shift worked in this conversation begins at once: no work waits for a signature.
                let act = format!("the plan “{}” starts as it stands", self.key);
                if let Some(line) = Some(())
                    .filter(|()| self.o.background)
                    .and_then(|()| attestation::ask_after(&self.site, &did, &req, &act))
                {
                    println!("{line}");
                }
                Ok(())
            }
            Err(why) => Err(super::refuse(
                &why,
                Some("the start is saved; sign it with your own key, then run ns verify"),
            )),
        }
    }
}

fn opening(o: &Opts) -> Result<Site, u8> {
    if !o.model.is_empty() || !o.effort.is_empty() {
        if let Err(e) = launch_choice(
            &crate::host::hosts::spelling(&o.host),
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
    let link = ns.is_link();
    let site = (!link && ns.holds_folder())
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
                "refuse settings the settings {} cannot be selected for this shift",
                o.settings
            );
            for p in problems {
                println!("explain {p}");
            }
            println!("repair choose settings that are there (--settings), or fix the file, then run this again");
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

/// Refuse the start of the plan `key` when the rules want it signed and this call cannot sign it.
fn may_sign(site: &Site, key: &str) -> Result<(), u8> {
    let req = attestation::request(
        PLAN_STARTED,
        &format!("plan:{key}"),
        "started",
        Role::Executed,
    );
    let did = attestation::did_of_call(site, &req, false);
    attestation::before_verb(site, &did, PLAN_STARTED).map_err(|why| {
        super::refuse(
            &why,
            Some("click it in the app, confirm it in a terminal, or answer yes in the chat"),
        )
    })
}

fn start(o: &Opts, agent: Option<&ChosenAgent>) -> Result<(), u8> {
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
                if let Some(b) = begin(&site, o, &w, agent)? {
                    break (b.shift, w.key.clone(), Some(w.dir), b.snapshot, b.held);
                }
            }
            Located::Started(shift) => {
                let (key, text, held) = going_on(&site, &shift)?;
                break (shift, key, None, text, held);
            }
        }
    };
    if !plan_record::start_recorded(&site.for_shift(&run), &run) {
        may_sign(&site, &key)?;
    }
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
    // A plan this start moved was past the offer before it moved, and a shift with no open item has
    // nothing to start in a fresh session.
    if r.moved_from.is_none() && count_boxes(&r.snapshot, ' ') > 0 {
        may_go_on(&r, agent)?;
    }
    match choices(&r, live.as_deref()) {
        Err(0) => return Ok(()),
        Err(code) => return Err(code),
        Ok(()) => {}
    }
    place(&r)?;
    let until = until(o)?;
    lasts(&r, until)?;
    phases(&r, until)?;
    if !o.background {
        r.record_start()?;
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

/// `ns start-shift --project DIR (--plan NAME | --shift NAME) [--host HOST] [--background] [--no-offer] [--for-later] [--settings NAME]
/// [--branch NAME | --branch-instruction TEXT] [--model NAME] [--effort LEVEL] [-- CLI-arg...]`.
pub fn run(args: &[String]) -> u8 {
    let (o, agent) = match parse(args).and_then(chosen) {
        Ok(start) => start,
        Err(code) => return code,
    };
    match start(&o, agent.as_ref()) {
        Ok(()) => 0,
        Err(code) => code,
    }
}
