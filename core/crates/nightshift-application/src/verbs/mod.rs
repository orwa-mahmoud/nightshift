//! One module per verb. Each takes its arguments and returns its exit status; output and messages
//! go to stdout and stderr exactly as the recorded contract fixtures hold them.

mod agents;
pub(crate) mod archive_final;
pub(crate) mod archive_receipts;
mod ask_owner;
mod attest;
mod catalog;
mod catalog_index;
mod character;
pub mod clean;
mod competition;
mod continuity_handoff;
mod decide;
mod doctor;
mod draft;
mod evidence;
mod evidence_archive;
mod evidence_compare;
mod evidence_unavailable;
pub mod experience;
mod export_support;
mod extend;
mod files;
mod hosts;
mod integrate;
mod link_workspace;
mod migrate_state;
mod morning_receipt;
pub(crate) mod name_branch;
mod normalize_output;
mod pages;
mod park_needs;
mod path;
mod plan;
mod plan_item;
mod plan_new;
mod plan_room;
mod plan_settings;
mod preflight_needs;
mod projects;
mod provision;
mod punch_list;
mod recall;
mod release_worktrees;
pub(crate) mod repair;
mod repair_leftovers;
mod repair_older;
pub(crate) mod replaced;
mod retain_history;
mod review;
mod review_findings;
mod room;
mod sample_projects;
mod scaffold;
mod schedule;
mod schedule_path;
mod schedule_records;
mod schedule_tasks;
mod send_message;
mod set_rule;
mod setup_project;
pub mod share;
mod shift_estimate;
mod shift_policy;
mod snag;
mod start_agent;
pub(crate) mod start_preflight;
pub(crate) mod start_shift;
pub(crate) mod start_watchman;
mod status;
mod stop_shift;
mod tick;
mod time_states;
mod wait_agents;
mod work_mode;
mod work_target;
mod worker_done;

/// A verb's entry point.
pub type Verb = fn(&[String]) -> u8;

/// `ns version`: the version this core was built as. `ns version --contract`: the digest of the
/// app contract compiled into it, which the screens it serves were built for.
fn version(args: &[String]) -> u8 {
    match args {
        [] => println!("{}", crate::CORE_VERSION),
        [flag] if flag == "--contract" => println!("{}", crate::app::contract::digest()),
        [extra, ..] => {
            eprintln!("ns version: takes --contract or nothing, got {extra}");
            return 2;
        }
    }
    0
}

/// The verb a conversation waits for its agents with.
pub(crate) const WAIT_AGENTS: &str = "wait-agents";

/// Every verb this binary answers, by the name `ns` takes.
const VERBS: &[(&str, Verb)] = &[
    ("archive-receipts", archive_receipts::run),
    ("agents", agents::run),
    ("competition", competition::run),
    ("dispute", attest::run_dispute),
    ("keys", attest::run_keys),
    ("sign", attest::run_sign),
    ("verify", attest::run_verify),
    ("catalog", catalog::run),
    ("catalog-index", catalog_index::run),
    ("character", character::run),
    ("clean", clean::run),
    ("continuity-handoff", continuity_handoff::run),
    ("custom-done", worker_done::run_custom),
    ("ask-owner", ask_owner::run),
    ("decide", decide::run),
    ("doctor", doctor::run),
    ("draft", draft::run),
    ("snag", snag::run),
    ("evidence", evidence::run),
    ("evidence-archive", evidence_archive::run),
    ("evidence-compare", evidence_compare::run),
    ("evidence-unavailable", evidence_unavailable::run),
    ("export-support", export_support::run),
    ("extend", extend::run),
    ("files", files::run),
    ("hook", crate::hooks::run),
    ("hosts", hosts::run),
    ("integrate", integrate::run),
    ("link-workspace", link_workspace::run),
    ("migrate-state", migrate_state::run),
    ("morning-receipt", morning_receipt::run),
    ("pages", pages::run),
    ("normalize-output", normalize_output::run),
    ("park-needs", park_needs::run),
    ("path", path::run),
    ("plan", plan::run),
    ("plan-enter", plan_room::run_enter),
    ("plan-exit", plan_room::run_exit),
    ("plan-item", plan_item::run),
    ("plan-new", plan_new::run),
    ("plan-record", plan_room::run_record),
    ("plan-settings", plan_settings::run),
    ("plan-write", plan_room::run_write),
    ("preflight-needs", preflight_needs::run),
    ("projects", projects::run),
    ("provision", provision::run),
    ("provision-recover", provision::run_recover),
    ("punch-list", punch_list::run),
    ("purge-workspace", stop_shift::run_purge),
    ("reset-shift", stop_shift::run_reset),
    ("retain-history", retain_history::run),
    ("sample-projects", sample_projects::run),
    ("scaffold", scaffold::run),
    ("schedule", schedule::run),
    ("recall", recall::run),
    ("name-branch", name_branch::run),
    ("release-worktrees", release_worktrees::run),
    ("repair", repair::run),
    ("set-rule", set_rule::run),
    ("setup-project", setup_project::run),
    ("experience", experience::run),
    ("review", review::run),
    ("room", room::run),
    ("send-message", send_message::run),
    ("share", share::run),
    ("shift-estimate", shift_estimate::run),
    ("shift-policy", shift_policy::run),
    ("start-agent", start_agent::run),
    ("start-preflight", start_preflight::run),
    ("start-shift", start_shift::run),
    ("start-watchman", start_watchman::run),
    ("status", status::run),
    ("tick", tick::run),
    ("time-states", time_states::run),
    ("version", version),
    ("stop-shift", stop_shift::run_stop),
    (WAIT_AGENTS, wait_agents::run),
    ("watchman", crate::watchman::run),
    ("work-mode", work_mode::run),
    ("work-target", work_target::run),
    ("worker-done", worker_done::run),
];

/// Every verb's name, in table order.
pub fn names() -> impl Iterator<Item = &'static str> {
    VERBS.iter().map(|(n, _)| *n)
}

/// The verb called `name`.
pub fn find(name: &str) -> Option<Verb> {
    VERBS.iter().find(|(n, _)| *n == name).map(|(_, v)| *v)
}

/// The project a verb acts on when no `--project` is given: the host's project folder, else the
/// working folder.
pub fn default_project() -> std::path::PathBuf {
    host_project()
}

/// The project a registered host's environment names, else the working folder.
pub fn host_project() -> std::path::PathBuf {
    nightshift_infra::hosts::bound_project()
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_default())
}

/// Whether `p` is itself a link, not followed.
pub fn is_link(p: &std::path::Path) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink())
}

/// The exact change of an armed shift that `call`, one of the owner's two commands, asks for in
/// `workspace`; `None` when it reaches no armed shift and needs no request.
///
/// # Errors
/// Why the command could not make it.
pub fn owner_change(
    call: &[String],
    workspace: &std::path::Path,
) -> Result<Option<nightshift_domain::owner_request::Proposal>, String> {
    use nightshift_domain::owner_request::{EXTEND, SET_RULE};
    match call.split_first() {
        Some((verb, args)) if verb == EXTEND => extend::asked(args, workspace).map(Some),
        Some((verb, args)) if verb == SET_RULE => set_rule::asked(args, workspace),
        _ => Ok(None),
    }
}

/// The changes a call of `ns ask-owner` with `args` asks for, each as the call of `ns set-rule` that
/// makes it.
///
/// # Errors
/// They cannot be read.
pub fn ask_owner_changes(args: &[String]) -> Result<Vec<Vec<String>>, String> {
    ask_owner::changes(args)
}

/// The shift the caller names, as `NIGHTSHIFT_SHIFT`.
pub fn named_shift() -> Option<String> {
    std::env::var("NIGHTSHIFT_SHIFT").ok()
}

/// Checks that `named` is one of the shifts `site` keeps; the error names it and lists the shifts
/// there are.
pub fn known_shift(site: &nightshift_infra::site::Site, named: &str) -> Result<(), String> {
    let known = nightshift_domain::layout::shift_name_ok(named)
        && nightshift_domain::layout::shift_dir(site.state(), named)
            .is_some_and(|d| site.state().root().join(d).is_dir());
    if known {
        return Ok(());
    }
    let all = site.planned_shifts();
    let list = if all.is_empty() {
        "none".to_owned()
    } else {
        all.join(" ")
    };
    Err(format!("there is no shift named {named}; shifts: {list}"))
}

/// The launch scope and the program of the agent of `host` that coordinates the shift of `site`, once
/// that host can run one; else a refusal that says what keeps it from it, with `instead` as what to
/// do then.
fn host_ready(
    site: &nightshift_infra::site::Site,
    host: &str,
    instead: &str,
) -> Result<(String, String), u8> {
    use nightshift_domain::assignment_resolve::Unready;
    use nightshift_infra::{plugin, recovery, worker};
    let scope = recovery::effective_scope(site, host);
    let Some(why) = worker::unready(site, host, plugin::root().as_deref()) else {
        return match worker::program(site, host, &scope) {
            Ok(program) => Ok((scope, program)),
            Err(why) => Err(refuse(&format!("worker {why}"), Some(instead))),
        };
    };
    let repair = match &why {
        Unready::NotInstalled(_) => format!("install and sign in to the {host} CLI"),
        Unready::NoPlugin(_) => {
            format!("install or update Nightshift in {host}, or choose another agent")
        }
        Unready::NoLaunch(_) => recovery::repair(site, &scope),
    };
    Err(refuse(
        &format!("worker {why}"),
        Some(&format!("{}, {instead}", repair.trim_end_matches('.'))),
    ))
}

/// The repair of an agent's program that ended as it was started: it takes a command line, so the
/// app leaves it out.
pub(crate) const CLI_OPTION: &str =
    "read the message and the CLI's --help, add the option after --, and retry";

/// Print a refused verdict and, when there is one, the repair that follows it; the exit status a
/// refusal returns.
fn refuse(verdict: &str, repair: Option<&str>) -> u8 {
    println!("refuse {verdict}");
    if let Some(r) = repair {
        println!("repair {r}");
    }
    1
}

/// How the Coordinator goes on while an agent of `shift` is still at work: it never waits in its turn.
fn once_it_ended(shift: &str, then: &str) -> String {
    format!(
        "it ends by itself: go on with another item, or run `ns wait-agents --shift {shift}` in the background and end the turn; {then} once it has ended"
    )
}

/// What a `--host` that names no registered host is told, with the hosts there are.
fn unknown_host() -> String {
    let names = nightshift_infra::hosts::names()
        .iter()
        .fold(String::new(), |s, n| s + n + " ");
    format!("--host must name a host in hosts/: {names}")
}
