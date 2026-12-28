//! Starting the watchman: reading its arguments, opening the project's site, the knobs it runs by, and arming it on the host.

use crate::system::fs::OnDisk as _;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::crew::cast;
use crate::host::prompt::Prompt;
use crate::project::site::Site;
use crate::project::workspace::{choice, records_folder, records_name};
use crate::receipt::computer_use;
use crate::shift::shift_end::rule;
use crate::shift::shift_log;
use crate::shift::watch;
use crate::shift::watch::Growth;
use nightshift_domain::state_kind::{refuse_message, StateKind};

use super::host::WatchHost;
use super::watch_loop;
use super::watched::{detail, Watch};

fn usage_error(message: &str) -> ExitCode {
    eprintln!("watchman: {message}");
    ExitCode::from(1)
}

/// The command line: every flag is optional but the host.
#[derive(Default)]
struct Args {
    host: String,
    project: PathBuf,
    run: Option<String>,
    given: Given,
    max_wakes: u64,
}

/// What the command line says of the watch: it answers before the rules for as long as the watch lasts.
#[derive(Default)]
pub(super) struct Given {
    pub interval: Option<String>,
    pub agent: Option<String>,
}

fn parse(args: &[String]) -> Result<Args, ExitCode> {
    let mut a = Args {
        project: crate::system::env::current_dir().unwrap_or_default(),
        ..Args::default()
    };
    let mut i = 0;
    while i < args.len() {
        let value = || {
            args.get(i + 1)
                .cloned()
                .ok_or_else(|| usage_error(&format!("{} needs a value", args[i])))
        };
        match args[i].as_str() {
            "--host" => a.host = value()?,
            "--project" => a.project = PathBuf::from(value()?),
            "--shift" => a.run = Some(value()?),
            "--interval" => a.given.interval = Some(value()?),
            "--agent" => a.given.agent = Some(value()?),
            "--max-wakes" => {
                a.max_wakes = value()?
                    .parse()
                    .map_err(|_| usage_error("--max-wakes takes whole wakes"))?;
            }
            other => return Err(usage_error(&format!("unknown argument: {other}"))),
        }
        i += 2;
    }
    Ok(a)
}

/// The watchman adapters of the hosts the plugin ships, by host name.
pub(crate) fn shipped() -> Vec<(&'static str, crate::host_registry::WatchmanFactory)> {
    vec![
        ("claude", || Box::new(super::claude::Claude)),
        ("codex", || Box::new(super::codex::Codex::default())),
        ("cursor", || Box::new(super::cursor::Cursor::default())),
        ("antigravity", || {
            Box::new(super::antigravity::Antigravity::default())
        }),
    ]
}

fn host_for(name: &str) -> Option<Box<dyn WatchHost>> {
    crate::host_registry::watchman(name)
}

/// `ns watchman --host <host> [--project DIR] [--shift NAME] [--interval MIN] [--agent CMD]
/// [--max-wakes N]`.
pub fn run(args: &[String]) -> u8 {
    match start(args) {
        Ok(code) | Err(code) => code,
    }
}

fn exit_code(code: ExitCode) -> u8 {
    u8::from(code != ExitCode::SUCCESS)
}

/// The site the watch runs on, refused when its state is not one this copy reads.
fn open_site(project: &Path, run: Option<String>) -> Result<(PathBuf, Site), u8> {
    let Ok(project) = crate::system::fs::resolved(project) else {
        eprintln!("watchman: cannot cd to {}", project.display());
        return Err(1);
    };
    if let Err(e) = choice(&project) {
        eprintln!("watchman: {e}");
        return Err(1);
    }
    if !records_folder(&project).holds_folder() {
        eprintln!(
            "watchman: no {} at {}",
            records_name(&project),
            project.display()
        );
        return Err(1);
    }
    let Ok(site) = Site::open(&project, run.or_else(crate::verbs::named_shift)) else {
        eprintln!("watchman: the layout table cannot be read");
        return Err(1);
    };
    let kind = crate::project::state_dir::kind(&project);
    if matches!(kind, StateKind::Malformed | StateKind::Future) {
        watch::note(
            &site,
            "unsupported-state",
            if kind == StateKind::Future {
                "future"
            } else {
                "malformed"
            },
        );
        eprintln!("watchman: {}", refuse_message(kind));
        return Err(1);
    }
    Ok((project, site))
}

const SETUP_HINT: &str = "run Setup again (/nightshift:setup on Claude Code; ask Nightshift to set up on Codex or Cursor)";

/// The rule that says how often the watch looks.
const WATCH_MINUTES: &str = "watchMinutes";

/// What the watch runs with.
struct Knobs {
    interval_min: u64,
    agent: String,
    agent_is_default: bool,
    retry_spacing: String,
    orders: Orders,
    notify: String,
}

/// The owner's orders to a session the watch brings back, as the rules give them.
#[derive(PartialEq, Eq)]
pub(super) struct Orders {
    resume: String,
    fresh: String,
}

/// The knobs from the command line and the rules, as they stand now.
///
/// # Errors
/// The rule the watch cannot run without that is missing or is not what it takes.
fn read(site: &Site, given: &Given) -> Result<Knobs, &'static str> {
    let interval = given
        .interval
        .clone()
        .unwrap_or_else(|| rule(site, WATCH_MINUTES, "NIGHTSHIFT_WATCH"));
    let interval_min = interval.parse::<u64>().map_err(|_| WATCH_MINUTES)?;
    let (agent, agent_is_default) = if let Some(a) = &given.agent {
        (a.clone(), false)
    } else {
        let named = rule(site, "watchAgent", "NIGHTSHIFT_WATCH_AGENT");
        let default = named.is_empty();
        (named, default)
    };
    let k = Knobs {
        interval_min,
        agent,
        agent_is_default,
        retry_spacing: rule(site, "watchRetrySeconds", "NIGHTSHIFT_WATCH_RETRY"),
        orders: Orders {
            resume: rule(site, "revivalPrompt", "NIGHTSHIFT_REVIVAL_PROMPT"),
            fresh: rule(site, "freshRevivalPrompt", "NIGHTSHIFT_FRESH_PROMPT"),
        },
        notify: rule(site, "notifyCommand", "NIGHTSHIFT_NOTIFY_CMD"),
    };
    for (key, value) in [
        ("watchRetrySeconds", &k.retry_spacing),
        ("revivalPrompt", &k.orders.resume),
        ("freshRevivalPrompt", &k.orders.fresh),
    ] {
        if value.is_empty() {
            return Err(key);
        }
    }
    Ok(k)
}

/// The prompts `orders` come to: for a session that goes on, and for one started fresh.
fn prompts(site: &Site, orders: &Orders) -> (Prompt, Prompt) {
    let ordered = |order: &str| crate::crew::worker::coordinator_prompt(site, &site.expand(order));
    let resume = ordered(&orders.resume) + &cast::reminder(site);
    // A session started fresh is told who it acts as; one that goes on was told already.
    (resume.into(), cast::told(site, ordered(&orders.fresh)))
}

/// The knobs a watch arms with; a rule it cannot arm without is refused, with the note and the line
/// that say which.
fn knobs(site: &Site, given: &Given) -> Result<Knobs, u8> {
    read(site, given).map_err(|key| {
        watch::note(site, "unreadable-rules", key);
        if key == WATCH_MINUTES {
            eprintln!("watchman: watchMinutes missing or not whole minutes — {} absent or incomplete; {SETUP_HINT}", site.name("rules"));
            return 1;
        }
        eprintln!(
            "watchman: {key} missing — {} absent or incomplete; {SETUP_HINT}",
            site.name("rules")
        );
        if let Err(e) = shift_log::append(
            site,
            &format!("watchman: rules.json is missing {key} — cannot arm; {SETUP_HINT}"),
        ) {
            eprintln!("nightshift: the shift log was not written: {e}");
        }
        1
    })
}

/// Read what the watch runs with again, so a rule changed while it runs holds from this look on. With
/// rules that cannot be read it goes on as it was. False once the rules turn the watch off.
pub(super) fn follow_rules(w: &mut Watch) -> bool {
    let k = match read(&w.site, &w.given) {
        Ok(k) => k,
        Err(key) => {
            detail(&format!(
                "watchman: {key} cannot be read now — the watch goes on as it was"
            ));
            return true;
        }
    };
    if k.interval_min == 0 {
        w.note("stand-down", "watchMinutes is 0");
        w.log("watchman: watchMinutes is 0 now — standing down");
        return false;
    }
    if k.interval_min != w.interval_min {
        w.log(&format!("watchman: looks every {}m now", k.interval_min));
    }
    if k.orders != w.orders {
        let (resume, fresh) = prompts(&w.site, &k.orders);
        w.prompt_resume_base = resume.clone();
        w.prompt_resume = resume;
        w.prompt_fresh_base = fresh.clone();
        w.prompt_fresh = fresh;
        w.orders = k.orders;
    }
    w.interval_min = k.interval_min;
    w.agent = k.agent;
    w.agent_is_default = k.agent_is_default;
    w.retry_spacing = k.retry_spacing;
    w.notify = k.notify;
    true
}

fn start(args: &[String]) -> Result<u8, u8> {
    let a = parse(args).map_err(exit_code)?;
    let Some(host) = crate::host::hosts::names()
        .into_iter()
        .find(|h| *h == a.host)
    else {
        eprintln!("watchman: no host named {}", a.host);
        return Err(1);
    };
    let Some(mut adapter) = host_for(host) else {
        eprintln!("watchman: {host} has no native watchman yet");
        return Err(1);
    };
    let root = crate::installed::plugin::root().unwrap_or_default();
    let owner = crate::host::hosts::installing_host(&root);
    if owner != "any" && owner != host {
        return Ok(0);
    }
    let (project, site) = open_site(&a.project, a.run)?;
    // The watch runs from its workspace, so it holds no other folder open for as long as it lives.
    if let Err(e) = crate::system::env::set_current_dir(&project) {
        eprintln!("watchman: cannot cd to {}: {e}", project.display());
        return Err(1);
    }
    let k = knobs(&site, &a.given)?;
    if k.interval_min == 0 {
        return Ok(0);
    }
    let (prompt_resume, prompt_fresh) = prompts(&site, &k.orders);
    let work_target =
        crate::checkout::work_target::work_target(&site).unwrap_or_else(|_| project.clone());
    let (Some(tick), Some(pidfile)) = (site.path("watchman-tick"), site.path("watchman")) else {
        eprintln!("watchman: this layout keeps no watchman records");
        return Err(1);
    };
    let mut w = Watch {
        host,
        notify: k.notify,
        site,
        project,
        work_target,
        interval_min: k.interval_min,
        agent: k.agent,
        agent_is_default: k.agent_is_default,
        max_wakes: a.max_wakes,
        retry_spacing: k.retry_spacing,
        prompt_resume_base: prompt_resume.clone(),
        prompt_resume,
        prompt_fresh_base: prompt_fresh.clone(),
        prompt_fresh,
        given: a.given,
        orders: k.orders,
        tick,
        pidfile,
        program: crate::system::env::current_exe().unwrap_or_default(),
        root,
        started: crate::system::clock::epoch_now(),
        recovery_refused: false,
        told: RefCell::default(),
        last_try: RefCell::default(),
        transcripts: PathBuf::new(),
        growth: Growth::default(),
    };
    adapter.setup(&mut w);
    if let Err(m) = watch::claim(&w.pidfile, &w.program, &w.root, host) {
        eprintln!("{m}");
        return Err(1);
    }
    // The watch waits for a session it brought back for as long as that one works.
    computer_use::keep_sampling(&w.site, &w.pidfile);
    let code = watch_loop(&mut w, adapter.as_mut());
    if watch::holds(&w.pidfile) {
        if let Err(e) = crate::system::fs::remove_file(&w.pidfile) {
            eprintln!("nightshift: {} was not removed: {e}", w.pidfile.display());
        }
    }
    Ok(code)
}
