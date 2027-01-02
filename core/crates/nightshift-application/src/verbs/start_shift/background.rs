//! The preflight's phases, and the worker and watchman of a background start.

use crate::system::fs;
use std::fmt::Write as _;
use std::path::Path;

use crate::checkout::work_target;
use crate::crew::cast;
use crate::crew::resources;
use crate::crew::worker;
use crate::host::host_adapter::{hooks_state, HooksState};
use crate::host::hosts;
use crate::host::prompt::Prompt;
use crate::installed::installs;
use crate::installed::installs::Integration;
use crate::project::site::Site;
use crate::record::said::Said;
use crate::rules::rules_check;
use crate::shift::deadline;
use crate::shift::deadline::Ask;
use crate::shift::shift_log;
use nightshift_domain::agent_line::IN_BACKGROUND;
use nightshift_domain::punch;

use super::moving::asked;
use super::place::lasts;
use super::{ok, quoted, warn, Opts, Run};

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

/// The refusal of a start whose shift the Start preflight refuses.
pub(super) fn not_started() -> u8 {
    crate::verbs::refuse(
        "preflight the shift was not started",
        Some("fix what the preflight named, then run this again"),
    )
}

pub(super) fn phases(r: &Run, until: Option<i64>) -> Result<(), u8> {
    let Some(preflight) = r.phase("preflight") else {
        return Err(not_started());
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
        return Err(crate::verbs::refuse(
            "snapshot the shift's policy could not be recorded",
            Some("run ns doctor, then run this again"),
        ));
    }
    if r.phase("worktree").is_none() {
        return Err(crate::verbs::refuse(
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
        quoted(&crate::verbs::place(&o.host, &o.connection))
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
        return Err(crate::verbs::refuse(
            &format!("armed could not write {}", armed.display()),
            Some(&crate::verbs::write_again(site)),
        ));
    }
    let disarm = || {
        if let Err(e) = fs::remove_file(&armed) {
            eprintln!("start-shift: {} was not removed: {e}", armed.display());
        }
    };
    let out = site.path("worker-output").unwrap_or_default();
    let exe = crate::system::env::current_exe().unwrap_or_default();
    let mut env = vec![(resources::INDEX.to_owned(), "0".to_owned())];
    env.extend(o.environment.iter().cloned());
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
        env: &env,
        connection: &o.connection,
    };
    let pid = match worker::start_background(site, &spec) {
        Ok(pid) => pid,
        Err(e) => {
            disarm();
            let (why, repair) = e.words(&o.host, program);
            shift_log::note(site, &format!("no worker was started: {why}"));
            return Err(crate::verbs::refuse(
                &format!("worker {why}"),
                Some(&format!("{repair}, then run this again")),
            ));
        }
    };
    if !crate::crew::worker::stays_up(pid) {
        disarm();
        let said = worker::cli_text_from(&out, worker::output_from(site));
        return Err(crate::verbs::refuse(
            &format!("worker the {} CLI exited at once: {said}", o.host),
            Some(&crate::verbs::cli_repair(&o.host, &said, &retry_run(o))),
        ));
    }
    Ok(pid)
}

/// Park the needs the shift denies, then start the shift's headless worker and its watchman.
pub(super) fn background(r: &Run) -> Result<(), u8> {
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
        crate::system::env::var("NIGHTSHIFT_FRESH_PROMPT")
            .ok()
            .as_deref(),
    );
    let prompt = site.for_shift(&r.name).expand(&fresh);
    if prompt.is_empty() {
        return Err(crate::verbs::refuse(
            &format!(
                "rules freshRevivalPrompt is missing from {}",
                site.name("rules")
            ),
            Some("run Setup again, then run this again"),
        ));
    }
    let prompt = cast::told(
        site,
        with_opening(worker::coordinator_prompt(site, &prompt)),
    );
    let (scope, program) = crate::verbs::host_ready(site, &asked(o), "then run this again")?;
    let Ok(work) = work_target::work_target(site) else {
        return Err(crate::verbs::refuse(
            "worktree the folder the shift would work in cannot be found",
            Some("run ns doctor, then run this again"),
        ));
    };
    park_the_needs(site)?;
    // The worker's own session names its host: an agent it starts may run on another one.
    crate::system::env::remove_var(hosts::HOST_ENV);
    // The person's click signs this start; the worker it launches must not inherit that click.
    let held_act = crate::system::env::var(crate::attestation::APP_ACT).ok();
    crate::system::env::remove_var(crate::attestation::APP_ACT);
    let launched = launch(r, &program, &project_env, &scope, &prompt, &work);
    if let Some(act) = held_act {
        crate::system::env::set_var(crate::attestation::APP_ACT, act);
    }
    let pid = launched?;
    if let Err(e) = shift_log::append(site, &format!("shift {} {IN_BACKGROUND}{pid})", r.name)) {
        eprintln!("start-shift: the shift log was not written: {e}");
    }
    ok(&format!("worker started for {} (pid {pid})", r.name));
    let is_owners = !worker::owner_agent(site).is_empty();
    if let Some(said) = prompt.held_back(&program).filter(|_| is_owners) {
        ok(&format!("private {said}"));
    }
    r.record_start()?;
    watchman(r);
    Ok(())
}

/// `prompt`, then how Start goes on in a conversation: with the nightshift skill, which a worker told
/// only of its punch list may never open, then what runs before the first item, the project put on
/// the list and the bind phase, after the probe the worker's first shell call is. The skill goes by
/// the name a host lists it under. Claude Code then hands the worker all of it; Codex names the file
/// for the worker to open. So the file is named too, for a host that lists none or only names the
/// file, to be read in a call of its own, since a file read beside others can come back cut short.
/// Only a worker this start launches is told them; a revival's prompt goes without. `prompt` alone
/// when the plugin's folder is not known.
fn with_opening(prompt: String) -> String {
    let Some(root) = crate::installed::plugin::root() else {
        return prompt;
    };
    let root = root.display();
    let ns = format!("\"{root}/runtime/ns\"");
    format!("{prompt} Load the nightshift:nightshift skill first and follow it. Where this host lists no skill of that name, or lists it as a file to open, read the whole of \"{root}/skills/nightshift/SKILL.md\" instead, in a call of its own. Before the first item, run {ns} projects add, then {ns} start-preflight --phase bind, each as a shell call of its own. When the bind refuses, stop there, and do not start the shift again. A warn line is no refusal: go on to the first item, whatever the explain line after it says.")
}

/// Park each need an open item's elevation is denied for, as `ns park-needs` does, and list the
/// gapped items in the shift log, as Start does in a conversation before any item work.
fn park_the_needs(site: &Site) -> Result<(), u8> {
    let gaps = crate::rules::preflight_needs::assess(site).gaps();
    if gaps.is_empty() {
        return Ok(());
    }
    let added = crate::verbs::park_needs::park(site).map_err(|why| {
        crate::verbs::refuse(
            &format!("parking-lot {why}"),
            Some("fix what it names, then run this again"),
        )
    })?;
    for need in &added {
        ok(&format!("parked {}: {}", need.category, need.item));
    }
    let gapped: Vec<String> = gaps
        .iter()
        .map(|(category, title)| format!("{} ({category})", punch::without_id(title)))
        .collect();
    let line = format!("parked for a denied elevation: {}", gapped.join("; "));
    if let Err(e) = shift_log::append(site, &line) {
        eprintln!("start-shift: the shift log was not written: {e}");
    }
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
        Some(crate::verbs::start_watchman::not_armed(why.to_owned()))
    })
}

fn watchman(r: &Run) {
    match crate::verbs::start_watchman::arm(&r.site, &r.o.host) {
        Ok(said) => ok(&said),
        Err(why) => {
            let [opens, because] = UNARMED;
            warn(&format!("{opens}{}{because}{why}", r.name));
            println!(
                "repair run ns start-watchman --host {} --shift {}",
                r.o.host, r.name
            );
        }
    }
}
