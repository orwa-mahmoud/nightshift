//! `ns start-shift`: start a named plan as a shift of its own, in this conversation or in the
//! background. One verdict per line; a refusal is followed by its repair.

mod background;
mod branch;
mod find;
mod moving;
mod occupied;
mod place;
mod seat;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use nightshift_domain::assignment_places::Place;
use nightshift_domain::naming::slug;
use nightshift_domain::person::Actor;
use nightshift_domain::worker_choice::launch_choice;
use nightshift_infra::deadline::Ask;
use nightshift_infra::person::Nameless;
use nightshift_infra::site::Site;
use nightshift_infra::{
    cast, fence, hosts, migrate, person, plan_record, records, rules_check, shift_branch, starting,
    usage, workspace,
};

use super::start_agent::CHOICE_REPAIR;
use background::{background, phases};
use branch::choices;
use find::{find, Located};
use moving::{begin, DRY_RUN};
use occupied::{at_work, going_on};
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
