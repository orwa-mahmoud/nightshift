//! The agent's own process: the program its host runs, started, declared and told to the shift.

use crate::system::fs::OnDisk as _;
use std::path::Path;

use crate::crew::cast;
use crate::crew::resources;
use crate::crew::review_steps;
use crate::crew::subagent_work;
use crate::crew::worker;
use crate::host::hosts;
use crate::host::prompt::Prompt;
use crate::host::usage;
use crate::project::site::Site;
use crate::shift::control;
use crate::shift::gate_usage;
use crate::shift::recovery;
use nightshift_domain::agent_identity::Seat;
use nightshift_domain::agent_line;
use nightshift_domain::shift_records::AgentRole;

use super::options::Opts;
use super::{ok, Agent};

/// Start the agent's worker: a custom one from the rules, or the host's headless CLI.
pub(super) fn launch(
    h: &Agent,
    custom: Option<&worker::Custom>,
    work: &Path,
    (scope, program): (&str, &str),
    connection: &[(String, String)],
) -> Result<u32, u8> {
    let o = h.o;
    let exe = crate::system::env::current_exe().unwrap_or_default();
    let parent = h.parent.selected_shift().unwrap_or_default();
    let prompt = cast::prompt(&h.site, h.prompt()).map_err(|why| {
        let left = h.withdraw(work);
        crate::verbs::refuse(
            &format!("character {why}"),
            Some(&format!("run this again; {left}")),
        )
    })?;
    let mut env: Vec<(String, String)> = h
        .serves()
        .map(|index| (resources::INDEX.to_owned(), index.to_string()))
        .into_iter()
        .collect();
    env.extend(connection.iter().cloned());
    // The log keeps why, since nothing else is left of an agent that never ran.
    let refused = |why: &str, repair: &str| {
        h.log(&agent_line::line(
            &h.name,
            &format!("could not be started: {why}"),
        ));
        let left = h.withdraw(work);
        crate::verbs::refuse(&format!("worker {why}"), Some(&format!("{repair}; {left}")))
    };
    if let Some(c) = custom {
        let pid =
            worker::custom_launch(&h.site, &exe, c, work, &prompt, &parent, &env).map_err(|e| {
                refused(
                    &format!("the custom agent {} could not be started: {e}", c.name),
                    &format!("check that {} is on PATH and can run", c.bin),
                )
            })?;
        tell_held_back(&prompt, &c.name);
        return Ok(pid);
    }
    let project_env = hosts::field(&o.host, "PROJECT_ENV").unwrap_or_default();
    let project_env = project_env.split_whitespace().next().unwrap_or("");
    let out = h.site.path("worker-output").unwrap_or_default();
    let spec = worker::Spec {
        ns: &exe,
        host: &o.host,
        work,
        project_env,
        output: &out,
        scope,
        prompt: &prompt,
        model: &h.model,
        effort: &h.effort,
        extra: &o.extra,
        env: &env,
        connection: &o.connection,
    };
    let pid = worker::start_background(&h.site, &spec).map_err(|e| {
        let (why, repair) = e.words(&o.host, program);
        refused(&why, &repair)
    })?;
    if !worker::owner_agent(&h.site).is_empty() {
        tell_held_back(&prompt, program);
    }
    Ok(pid)
}

/// Say what `program`, which takes its prompt as an argument, was not given there.
fn tell_held_back(prompt: &Prompt, program: &str) {
    if let Some(said) = prompt.held_back(program) {
        ok(&format!("private {said}"));
    }
}

/// Close the records of an agent whose worker is gone, its records and worktrees kept.
fn agents_close(h: &Agent) {
    if let Err(e) = control::agent_close(&h.parent, &h.name) {
        eprintln!("start-agent: {} was not closed: {e}", h.words());
    }
}

/// A host CLI that exits at once never worked the item: it is cleared and refused.
fn settle(h: &Agent, pid: u32, before: &[Option<String>]) -> Result<(), u8> {
    if crate::crew::worker::stays_up(pid) {
        return Ok(());
    }
    let out = h.site.path("worker-output").unwrap_or_default();
    // One started again adds to the output of its earlier launch, which is not what ended this one.
    let from = worker::output_from(&h.site);
    let msg = worker::cli_text_from(&out, from);
    let (why, said) =
        crate::crew::agents::leaving(1, &crate::crew::agents::last_words_from(&out, from));
    crate::crew::agents::left(&h.site, why, said);
    h.log(&agent_line::line(
        &h.name,
        &format!("exited at once: {msg}"),
    ));
    let verdict = format!("worker the {} CLI exited at once: {msg}", h.o.host);
    review_steps::over(&h.site, true);
    if !h.resume && h.holds() != before {
        // It worked before it left: the next start goes on from what it made.
        if let Err(why) = resources::release(&h.site) {
            eprintln!("start-agent: {why}");
        }
        agents_close(h);
        return Err(crate::verbs::refuse(
            &verdict,
            Some(&format!(
                "what it made is kept in its worktree; go on from it with {}",
                h.retry()
            )),
        ));
    }
    if h.resume {
        h.undo();
        return Err(crate::verbs::refuse(
            &verdict,
            Some(&format!(
                "the worktree and branch were left as they are; {}",
                crate::verbs::cli_repair(&h.o.host, &msg, &h.retry())
            )),
        ));
    }
    h.undo();
    let punch = h
        .parent
        .path("punch-list")
        .and_then(|p| crate::shift::punch_file::read(&p).ok())
        .unwrap_or_default();
    let retry = crate::verbs::cli_repair(&h.o.host, &msg, &h.retry());
    let asked = |said: &str| Some(said.to_owned()).filter(|s| !s.is_empty());
    let was = Seat {
        host: h.o.host.clone(),
        connection: asked(&h.o.connection),
        model: asked(&h.model),
        effort: asked(&h.effort),
    };
    let repair = crate::crew::agents::taken_over_by(&punch, &h.o.item, &was)
        .filter(|_| !h.role.reads_only())
        .map_or_else(
            || retry.clone(),
            |fallback| format!("hand the item to its fallback: {fallback}; or {retry}"),
        );
    Err(crate::verbs::refuse(&verdict, Some(&repair)))
}

/// The host program an agent of the shift `parent` runs, at the launch scope; a custom agent has
/// none.
pub(super) fn host_program(
    parent: &Site,
    o: &Opts,
    custom: Option<&worker::Custom>,
) -> Result<(String, String), u8> {
    Ok(if custom.is_some() {
        (String::new(), String::new())
    } else {
        let scope = recovery::effective_scope(parent, &o.host);
        let program = match worker::program(parent, &o.host, &scope) {
            Ok(p) => p,
            Err(e) => {
                return Err(crate::verbs::refuse(
                    &format!("worker {e}"),
                    Some("work the item in the shift itself"),
                ));
            }
        };
        if program.is_empty() || crate::system::process::on_path(&program).is_none() {
            let missing = crate::host::cli::missing(&o.host)
                .unwrap_or_else(|| format!("{program} is not installed or not on PATH"));
            return Err(crate::verbs::refuse(
                &format!("worker {missing}"),
                Some(&format!(
                    "install and sign in to the {} CLI, or name its program with ns hosts {} --program <full path>, or work the item in the shift itself",
                    o.host, o.host
                )),
            ));
        }
        (scope, program)
    })
}

/// Count the agent's work from here: the time since an earlier end of it is nobody's work.
pub(super) fn arm_usage(h: &Agent) -> std::io::Result<()> {
    if usage::mark_count(&h.site) == 0 {
        gate_usage::mark_arm(&h.site, &[])?;
    } else {
        usage::mark(&h.site, "", "resume", None, None, None)?;
    }
    usage::set_active(&h.site, Some(&h.label))
}

/// A subagent of the coordinator's own session works the item: it is the agent's worker, recorded
/// as one, with nothing launched.
pub(super) fn declare(h: &Agent, work: &Path) -> Result<(), u8> {
    let o = h.o;
    let declared = subagent_work::Declared {
        id: &o.subagent,
        host: &o.host,
        model: &h.model,
        effort: &h.effort,
    };
    if let Err(why) = subagent_work::declare(&h.site, &h.parent, &h.label, &declared) {
        return Err(crate::verbs::refuse(
            &format!("subagent {} was not recorded: {why}", o.subagent),
            Some(&crate::verbs::write_again(&h.site)),
        ));
    }
    let verb = if h.resume {
        agent_line::RESUMED
    } else {
        agent_line::STARTED
    };
    h.log(&agent_line::line(
        &h.name,
        &format!(
            "{verb} (subagent {}, {} {}) · {}",
            o.subagent,
            h.at(),
            work.display(),
            h.who_acts()
        ),
    ));
    ok(&format!(
        "subagent {} is {} in {}",
        o.subagent,
        h.words(),
        work.display()
    ));
    if !h.acts.is_empty() {
        ok(&format!(
            "character it works {}: have the subagent run `{} --shift {}` first and work as that says",
            h.acts,
            cast::command(),
            h.name
        ));
    }
    let ends = crate::shift::keep_folder::said(&h.site);
    if !ends.is_empty() {
        ok(&format!("tell subagent {}: {ends}", o.subagent));
    }
    if let AgentRole::Judge(number) = h.role {
        // It was started before it was declared, so whoever started it passes its orders on.
        ok(&format!(
            "tell subagent {}: {}",
            o.subagent,
            crate::crew::judging::orders(&h.parent, &h.shift(), &o.item, number)
        ));
    }
    Ok(())
}

/// A stop order that arrived while the worker started reaches it now; a host CLI that exited at
/// once is refused; a started worker is logged.
pub(super) fn finish(
    h: &Agent,
    custom: bool,
    pid: u32,
    work: &Path,
    before: &[Option<String>],
) -> Result<(), u8> {
    let stopped = h.parent.path("stop").is_some_and(|s| s.is_there())
        || h.site.path("stop").is_some_and(|s| s.is_there());
    if stopped {
        if let Err(e) = control::agent_stop(&h.parent, &h.name, "stopped with its shift") {
            eprintln!("start-agent: {e}");
        }
        // The stop may have torn down its shift's resources before these were prepared.
        if let Err(why) = resources::release(&h.site) {
            eprintln!("start-agent: {why}");
        }
        return Err(crate::verbs::refuse(
            &format!(
                "stop a stop-work order arrived while {} was starting, so it was stopped",
                h.words()
            ),
            Some("start the shift again before handing items out"),
        ));
    }
    let verb = if h.resume {
        agent_line::RESUMED
    } else {
        agent_line::STARTED
    };
    // Written before the worker has settled: one that leaves at once has still held the item.
    h.log(&agent_line::line(
        &h.name,
        &format!(
            "{verb} (pid {pid}, {} {}) · {}",
            h.at(),
            work.display(),
            h.who_acts()
        ),
    ));
    if !custom {
        settle(h, pid, before)?;
    }
    ok(&format!(
        "worker started for {} (pid {pid}) in {}",
        h.words(),
        work.display()
    ));
    if h.resume {
        ok(&format!("resumed {} in its worktree", h.words()));
    }
    Ok(())
}
