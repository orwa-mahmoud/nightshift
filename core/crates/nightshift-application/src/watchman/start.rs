//! Starting the watchman: reading its arguments, opening the project's site, the knobs it runs by, and arming it on the host.

use std::cell::RefCell;

use super::{
    refuse_message, rule, shift_log, watch, watch_loop, ExitCode, Growth, Path, PathBuf, Site,
    StateKind, Watch, WatchHost,
};
use nightshift_infra::prompt::Prompt;
use nightshift_infra::{cast, computer_use};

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
    interval: Option<String>,
    agent: Option<String>,
    max_wakes: u64,
}

fn parse(args: &[String]) -> Result<Args, ExitCode> {
    let mut a = Args {
        project: std::env::current_dir().unwrap_or_default(),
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
            "--interval" => a.interval = Some(value()?),
            "--agent" => a.agent = Some(value()?),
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
    let Ok(project) = nightshift_infra::paths::resolved(project) else {
        eprintln!("watchman: cannot cd to {}", project.display());
        return Err(1);
    };
    if !project
        .join(nightshift_domain::layout::STATE_FOLDER)
        .is_dir()
    {
        eprintln!("watchman: no .nightshift at {}", project.display());
        return Err(1);
    }
    let Ok(site) = Site::open(&project, run.or_else(crate::verbs::named_shift)) else {
        eprintln!("watchman: the layout table cannot be read");
        return Err(1);
    };
    let kind = nightshift_infra::state_dir::kind(&project);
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

/// What the rules say the watch runs with.
struct Knobs {
    interval_min: u64,
    agent: String,
    agent_is_default: bool,
    retry_spacing: String,
    prompt_resume: Prompt,
    prompt_fresh: Prompt,
}

/// The knobs from the command line and the rules; a rule the watch cannot arm without is refused,
/// with the note and the line that say which.
fn knobs(
    site: &Site,
    project: &Path,
    interval: Option<String>,
    agent: Option<String>,
) -> Result<Knobs, u8> {
    let interval = interval.unwrap_or_else(|| rule(site, "watchMinutes", "NIGHTSHIFT_WATCH"));
    let Ok(interval_min) = interval.parse::<u64>() else {
        watch::note(site, "unreadable-rules", "watchMinutes");
        eprintln!("watchman: watchMinutes missing or not whole minutes — {} absent or incomplete; {SETUP_HINT}", site.name("rules"));
        return Err(1);
    };
    let (agent, agent_is_default) = if let Some(a) = agent {
        (a, false)
    } else {
        let named = rule(site, "watchAgent", "NIGHTSHIFT_WATCH_AGENT");
        let default = named.is_empty();
        (named, default)
    };
    let expand = |t: &str| {
        nightshift_domain::layout::expand_injected(
            site.table(),
            &project.display().to_string(),
            nightshift_domain::layout::layout_version(site.state()),
            &site.selected_shift().unwrap_or_default(),
            t,
        )
    };
    let ordered = |key, env| {
        nightshift_infra::worker::coordinator_prompt(site, &expand(&rule(site, key, env)))
    };
    let resumed = |prompt: String| {
        if prompt.is_empty() {
            prompt
        } else {
            prompt + &cast::reminder(site)
        }
    };
    let k = Knobs {
        interval_min,
        agent,
        agent_is_default,
        retry_spacing: rule(site, "watchRetrySeconds", "NIGHTSHIFT_WATCH_RETRY"),
        prompt_resume: resumed(ordered("revivalPrompt", "NIGHTSHIFT_REVIVAL_PROMPT")).into(),
        // A session started fresh is told who it acts as; one that goes on was told already.
        prompt_fresh: cast::told(
            site,
            ordered("freshRevivalPrompt", "NIGHTSHIFT_FRESH_PROMPT"),
        ),
    };
    for (key, value) in [
        ("watchRetrySeconds", &k.retry_spacing),
        ("revivalPrompt", &k.prompt_resume.text),
        ("freshRevivalPrompt", &k.prompt_fresh.text),
    ] {
        if value.is_empty() {
            watch::note(site, "unreadable-rules", key);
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
            return Err(1);
        }
    }
    Ok(k)
}

fn start(args: &[String]) -> Result<u8, u8> {
    let a = parse(args).map_err(exit_code)?;
    let Some(host) = nightshift_infra::hosts::names()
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
    let root = nightshift_infra::plugin::root().unwrap_or_default();
    let owner = nightshift_infra::hosts::installing_host(&root);
    if owner != "any" && owner != host {
        return Ok(0);
    }
    let (project, site) = open_site(&a.project, a.run)?;
    // The watch runs from its workspace, so it holds no other folder open for as long as it lives.
    if let Err(e) = std::env::set_current_dir(&project) {
        eprintln!("watchman: cannot cd to {}: {e}", project.display());
        return Err(1);
    }
    let k = knobs(&site, &project, a.interval, a.agent)?;
    if k.interval_min == 0 {
        return Ok(0);
    }
    let work_target =
        nightshift_infra::work_target::work_target(&site).unwrap_or_else(|_| project.clone());
    let (Some(tick), Some(pidfile)) = (site.path("watchman-tick"), site.path("watchman")) else {
        eprintln!("watchman: this layout keeps no watchman records");
        return Err(1);
    };
    let mut w = Watch {
        host,
        notify: rule(&site, "notifyCommand", "NIGHTSHIFT_NOTIFY_CMD"),
        site,
        project,
        work_target,
        interval_min: k.interval_min,
        agent: k.agent,
        agent_is_default: k.agent_is_default,
        max_wakes: a.max_wakes,
        retry_spacing: k.retry_spacing,
        prompt_resume: k.prompt_resume,
        prompt_fresh_base: k.prompt_fresh.clone(),
        prompt_fresh: k.prompt_fresh,
        tick,
        pidfile,
        program: std::env::current_exe().unwrap_or_default(),
        root,
        started: nightshift_infra::clock::epoch_now(),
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
        if let Err(e) = std::fs::remove_file(&w.pidfile) {
            eprintln!("nightshift: {} was not removed: {e}", w.pidfile.display());
        }
    }
    Ok(code)
}
