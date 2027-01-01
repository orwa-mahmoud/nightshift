//! One module per verb. Each takes its arguments and returns its exit status; output and messages
//! go to stdout and stderr exactly as the recorded contract fixtures hold them.

mod agents;
pub(crate) mod archive_final;
pub(crate) mod archive_receipts;
mod ask_agent;
mod ask_owner;
mod asked;
mod attest;
mod catalog;
mod catalog_index;
mod character;
pub mod clean;
mod clear_leftovers;
mod competition;
mod computer_use;
mod continuity_handoff;
mod conversation;
mod decide;
pub(crate) mod delete_shift;
mod doctor;
mod draft;
mod evidence;
mod evidence_compare;
mod evidence_unavailable;
pub mod experience;
mod export_support;
mod extend;
mod files;
pub(crate) mod fresh_offer;
pub(crate) mod fresh_session;
mod history_rules;
mod hosts;
mod integrate;
mod link_workspace;
mod migrate_left;
mod migrate_state;
mod morning_receipt;
pub(crate) mod name_branch;
mod normalize_output;
mod pages;
mod park_needs;
mod path;
mod person;
mod plan;
mod plan_item;
mod plan_new;
mod plan_room;
mod plan_settings;
mod preflight_needs;
mod profile_review;
mod projects;
mod provision;
mod punch_list;
mod recall;
mod record_agents;
mod records_folder;
mod release_worktrees;
pub(crate) mod repair;
mod repair_leftovers;
mod repair_older;
pub(crate) mod replaced;
pub(crate) mod retain_history;
mod review;
mod review_findings;
mod room;
mod sample_projects;
mod scaffold;
mod schedule;
mod schedule_path;
mod schedule_records;
mod schedule_tasks;
mod see_off;
mod send_message;
mod set_rule;
mod settle_stop;
mod setup_project;
pub mod share;
mod shift_estimate;
mod shift_policy;
mod sign_ask;
mod snag;
mod start_agent;
pub(crate) mod start_preflight;
pub(crate) mod start_shift;
pub(crate) mod start_watchman;
mod status;
mod stop;
pub mod stop_shift;
mod templates;
mod tick;
mod time_states;
mod untrack;
mod wait_agents;
mod work_mode;
mod work_target;
mod worker_done;

pub use ask_owner::KEYS as ASK_OWNER_KEYS;

use std::path::Path;

use nightshift_domain::layout::records_in;

use crate::project::site::Site;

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

/// Where a help text names the project's records folder.
const RECORDS: &str = "{records}";

/// The help text `usage` as it is printed: `{records}` is the records folder of the project it is
/// asked in.
fn help(usage: &str) -> String {
    use crate::project::workspace::{project_of, records_name, workspace_root};
    let records = workspace_root(&project_of(&host_project())).map_or_else(
        |_| nightshift_domain::layout::STATE_FOLDER.to_owned(),
        |workspace| records_name(&workspace),
    );
    ["/canonical", "."]
        .into_iter()
        .fold(usage.to_owned(), |text, folder| {
            text.replace(
                &format!("{folder}/{RECORDS}"),
                &records_in(folder, &records),
            )
        })
        .replace(RECORDS, &records)
}

/// What is refused, and what puts it right, when the folders of a project cannot be told.
pub(crate) fn unusable(error: &crate::project::workspace::WorkspaceError) -> (String, String) {
    let told = crate::project::workspace::explained(error);
    (format!("workspace {}", told.wrong.text), told.fix.text)
}

/// What is refused, and what puts it right, when the record `file` is there and cannot be read.
fn unreadable(file: &std::path::Path, e: &std::io::Error) -> (String, &'static str) {
    (
        format!("file {} cannot be read: {e}", file.display()),
        "save it again as UTF-8 text, then run this again",
    )
}

/// The repair of a refusal whose record in the project of `site` could not be written.
fn write_again(site: &crate::project::site::Site) -> String {
    format!(
        "{}, then run this again",
        crate::project::workspace::check_writable(site.workspace())
    )
}

/// `file` as a message names it: a record of `site` from the workspace, any other file in full.
fn shown(site: &crate::project::site::Site, file: &std::path::Path) -> String {
    file.strip_prefix(site.state().root()).map_or_else(
        |_| file.display().to_string(),
        |rel| {
            format!(
                "{}/{}",
                site.records_name(),
                crate::project::paths::shown(rel)
            )
        },
    )
}

/// The verb a conversation waits for its agents with.
pub(crate) const WAIT_AGENTS: &str = "wait-agents";

/// Every verb this binary answers, by the name `ns` takes.
/// A verb with its own help text, which `--help` prints.
macro_rules! verb {
    ($name:literal, $run:path) => {
        (
            $name,
            $run,
            include_str!(concat!("../../usage/", $name, ".txt")),
        )
    };
}

const VERBS: &[(&str, Verb, &str)] = &[
    verb!("archive-receipts", archive_receipts::run),
    verb!("agents", agents::run),
    verb!("competition", competition::run),
    verb!("dispute", attest::run_dispute),
    verb!("keys", attest::run_keys),
    verb!("sign", attest::run_sign),
    verb!("sign-ask", sign_ask::run),
    verb!("verify", attest::run_verify),
    verb!("catalog", catalog::run),
    verb!("catalog-index", catalog_index::run),
    verb!("character", character::run),
    verb!("clean", clean::run),
    verb!("computer-use", computer_use::run),
    verb!("continuity-handoff", continuity_handoff::run),
    verb!("conversation", conversation::run),
    verb!("ask-agent", ask_agent::run),
    verb!("ask-owner", ask_owner::run),
    verb!("record-agents", record_agents::run),
    verb!("decide", decide::run),
    verb!("delete-shift", delete_shift::run),
    verb!("doctor", doctor::run),
    verb!("draft", draft::run),
    verb!("snag", snag::run),
    verb!("evidence-unavailable", evidence_unavailable::run),
    verb!("export-support", export_support::run),
    verb!("extend", extend::run),
    verb!("files", files::run),
    verb!("history-rules", history_rules::run),
    verb!("hosts", hosts::run),
    verb!("integrate", integrate::run),
    verb!("migrate-state", migrate_state::run),
    verb!("morning-receipt", morning_receipt::run),
    verb!("pages", pages::run),
    verb!("normalize-output", normalize_output::run),
    verb!("park-needs", park_needs::run),
    verb!("path", path::run),
    verb!("person", person::run),
    verb!("plan", plan::run),
    verb!("plan-enter", plan_room::run_enter),
    verb!("plan-exit", plan_room::run_exit),
    verb!("plan-item", plan_item::run),
    verb!("plan-new", plan_new::run),
    verb!("plan-record", plan_room::run_record),
    verb!("plan-settings", plan_settings::run),
    verb!("plan-write", plan_room::run_write),
    verb!("preflight-needs", preflight_needs::run),
    verb!("profile-review", profile_review::run),
    verb!("projects", projects::run),
    verb!("provision", provision::run),
    verb!("provision-recover", provision::run_recover),
    verb!("punch-list", punch_list::run),
    verb!("purge-workspace", stop_shift::run_purge),
    verb!("reset-shift", stop_shift::run_reset),
    verb!("retain-history", retain_history::run),
    verb!("sample-projects", sample_projects::run),
    verb!("scaffold", scaffold::run),
    verb!("schedule", schedule::run),
    verb!("recall", recall::run),
    verb!("records-folder", records_folder::run),
    verb!("name-branch", name_branch::run),
    verb!("release-worktrees", release_worktrees::run),
    verb!("repair", repair::run),
    verb!("set-rule", set_rule::run),
    verb!("setup-project", setup_project::run),
    verb!("experience", experience::run),
    verb!("review", review::run),
    verb!("room", room::run),
    verb!("send-message", send_message::run),
    verb!("share", share::run),
    verb!("untrack", untrack::run),
    verb!("shift-estimate", shift_estimate::run),
    verb!("shift-policy", shift_policy::run),
    verb!("start-agent", start_agent::run),
    verb!("start-preflight", start_preflight::run),
    verb!("start-shift", start_shift::run),
    verb!("start-watchman", start_watchman::run),
    verb!("status", status::run),
    verb!("tick", tick::run),
    verb!("templates", templates::run),
    verb!("time-states", time_states::run),
    verb!("stop-shift", stop_shift::run_stop),
    verb!("wait-agents", wait_agents::run),
    verb!("work-mode", work_mode::run),
    verb!("work-target", work_target::run),
    // What Nightshift runs itself, and what takes no arguments.
    ("computer-use-sample", computer_use::run_sample, ""),
    ("custom-done", worker_done::run_custom, ""),
    ("evidence", evidence::run, ""),
    ("evidence-compare", evidence_compare::run, ""),
    ("hook", crate::hooks::run, ""),
    ("link-workspace", link_workspace::run, ""),
    (crate::leftovers::VERB, clear_leftovers::run, ""),
    (crate::shift::leaving::VERB, see_off::run, ""),
    (crate::shift::gate_usage::SETTLE_STOP, settle_stop::run, ""),
    ("version", version, ""),
    ("watchman", crate::watchman::run, ""),
    ("worker-done", worker_done::run, ""),
];

/// Every verb's name, in table order.
pub fn names() -> impl Iterator<Item = &'static str> {
    VERBS.iter().map(|(n, _, _)| *n)
}

/// Every command a person can give `ns`: the verbs, and the three answered outside the table.
pub fn commands() -> impl Iterator<Item = &'static str> {
    names().chain([
        crate::UI_VERB,
        crate::INSTALL_CORE_VERB,
        crate::INSTALL_UI_VERB,
    ])
}

/// That no command is named `said`, and the ones like it.
pub fn no_command(said: &str) -> String {
    use nightshift_domain::fits::{alike, VERB};
    VERB.refusal(said, alike(said, &commands().collect::<Vec<_>>(), '-'))
}

/// What the verb called `name` is for: the first sentence of its help text, empty for a verb that
/// has none.
pub fn about(name: &str) -> String {
    let text = VERBS
        .iter()
        .find(|(n, _, _)| *n == name)
        .map_or_default(|(_, _, usage)| *usage);
    let opening = text.split("\n\n").next().unwrap_or_default();
    let said = opening.split_once(" — ").map_or_default(|(_, said)| said);
    let said = nightshift_domain::line_ends::one_line(said);
    said.split_once(". ")
        .map_or(said.as_str(), |(first, _)| first)
        .trim_end_matches('.')
        .to_owned()
}

/// The verb called `name`.
pub fn find(name: &str) -> Option<Verb> {
    VERBS
        .iter()
        .find(|(n, _, _)| *n == name)
        .map(|(_, v, _)| *v)
}

/// The project a verb acts on when no `--project` is given: the host's project folder, else the
/// working folder.
pub fn default_project() -> std::path::PathBuf {
    host_project()
}

/// The shift a command for `project` is about: the one `NIGHTSHIFT_SHIFT` names or the only one there
/// is, else the one this conversation works on.
fn shift_here(project: &Path) -> Option<Site> {
    let workspace = crate::project::workspace::workspace_root(project).ok()?;
    let named = crate::system::env::var("NIGHTSHIFT_SHIFT").ok();
    let site = Site::open(&workspace, named.filter(|name| !name.is_empty())).ok()?;
    if site.selected_shift().is_some() {
        return Some(site);
    }
    let (_, session) = crate::host::host_adapter::conversation_here()?;
    site.of_conversation(&session)
}

/// The record a person or an agent calls `name`, relative to the records folder: a name may open
/// with that folder's own.
fn record_named<'a>(site: &crate::project::site::Site, name: &'a str) -> &'a str {
    let name = site.below_records(name);
    name.strip_prefix(nightshift_domain::layout::STATE_FOLDER)
        .and_then(|rest| rest.strip_prefix('/'))
        .unwrap_or(name)
}

/// The project a registered host's environment names, else the working folder.
pub fn host_project() -> std::path::PathBuf {
    crate::host::hosts::bound_project()
        .unwrap_or_else(|| crate::system::env::current_dir().unwrap_or_default())
}

/// The exact change of an armed shift that `call`, one of the owner's commands, asks for in
/// `workspace`; `None` when it reaches no armed shift and needs no request.
///
/// # Errors
/// Why the command could not make it.
pub fn owner_change(
    call: &[String],
    workspace: &std::path::Path,
) -> Result<Option<nightshift_domain::owner_request::Proposal>, String> {
    use nightshift_domain::owner_request::{EXTEND, PROFILE_REVIEW, SET_RULE};
    match call.split_first() {
        Some((verb, args)) if verb == EXTEND => extend::asked(args, workspace).map(Some),
        Some((verb, args)) if verb == SET_RULE => set_rule::asked(args, workspace),
        Some((verb, args)) if verb == PROFILE_REVIEW => profile_review::asked(args, workspace),
        _ => Ok(None),
    }
}

/// Whether `call`, one of the owner's commands, changes a plan that waits and nothing of a shift.
#[must_use]
pub fn changes_a_plan(call: &[String]) -> bool {
    use nightshift_domain::owner_request::{PROFILE_REVIEW, SET_RULE};
    call.split_first().is_some_and(|(verb, args)| {
        (verb == SET_RULE && set_rule::of_a_plan(args))
            || (verb == PROFILE_REVIEW && profile_review::of_a_plan(args))
    })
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
    crate::system::env::var("NIGHTSHIFT_SHIFT").ok()
}

/// The project at `project` read as the shift the caller names, or as the project itself when it
/// names none; `None` when it has no records that can be read.
fn named_or_project(project: &Path) -> Option<Site> {
    let named = named_shift().filter(|name| !name.is_empty());
    let site = Site::open(project, named.clone()).ok()?;
    Some(if named.is_some() {
        site
    } else {
        site.of_project()
    })
}

/// Prints what a verb did, and its exit status.
fn printed(out: &str) -> u8 {
    print!("{out}");
    0
}

/// Checks the shift a command that reads one was given, in a workspace that keeps shifts.
///
/// # Errors
/// There is no shift of that name, and the shifts there are.
fn check_shift(site: &crate::project::site::Site) -> Result<(), String> {
    match site.layout().named_shift {
        Some(name) if !name.is_empty() && site.keeps_shifts() => site.known_shift(name),
        _ => Ok(()),
    }
}

/// Takes the place `--host` names: a host, and one of its connections after a `/`.
fn take_place(word: &str, host: &mut String, connection: &mut String) {
    match nightshift_domain::agent_identity::Seat::on(word) {
        Some(seat) => {
            *host = seat.host;
            *connection = seat.connection.unwrap_or_default();
        }
        // No place at all: the check of the host names what was written.
        None => word.clone_into(host),
    }
}

/// `host` and its `connection`, as `--host` takes them.
fn place(host: &str, connection: &str) -> String {
    if connection.is_empty() {
        host.to_owned()
    } else {
        format!("{host}/{connection}")
    }
}

/// Work on `connection` of `host` from here on, in its account's settings folder when it is one, and
/// answer with what a worker's environment gains for it. An empty one is the host's default: named
/// when the person chose an account or a connection of their own for that, else left to the host.
///
/// # Errors
/// The host has no such connection, or it cannot be used, and what to do.
fn take_on(host: &str, connection: &mut String) -> Result<Vec<(String, String)>, String> {
    use crate::app::agents;
    use crate::crew::agents_config;
    if connection.is_empty() {
        let chosen = agents_config::read()?
            .host(host)
            .and_then(|note| note.default_connection.clone());
        if let Some(own) = chosen.and_then(|id| agents_config::told(host, &id)) {
            *connection = own;
        }
    }
    crate::host::accounts::take_on(host, connection);
    if connection.is_empty() {
        return Ok(Vec::new());
    }
    agents::environment_for(host, Some(connection.as_str()))
}

/// The launch scope and the program of the agent on `seat` that coordinates the shift of `site`, once
/// its host can run one; else a refusal that says what keeps it from it, with `instead` as what to
/// do then.
fn host_ready(
    site: &crate::project::site::Site,
    seat: &nightshift_domain::agent_identity::Seat,
    instead: &str,
) -> Result<(String, String), u8> {
    use crate::crew::worker;
    use crate::installed::plugin;
    use crate::shift::recovery;
    let host = seat.host.as_str();
    let scope = recovery::effective_scope(site, host);
    let Some(why) = worker::unready(site, seat, plugin::root().as_deref()) else {
        return match worker::program(site, host, &scope) {
            Ok(program) => Ok((scope, program)),
            Err(why) => Err(refuse(&format!("worker {why}"), Some(instead))),
        };
    };
    Err(refuse(
        &format!("worker {why}"),
        Some(&format!("{}, {instead}", made_ready(site, host, &why))),
    ))
}

/// What makes `host` able to run an agent of the shift of `site`, which it cannot for `why`.
fn made_ready(
    site: &crate::project::site::Site,
    host: &str,
    why: &nightshift_domain::assignment_resolve::Unready,
) -> String {
    use crate::shift::recovery;
    use nightshift_domain::assignment_resolve::Unready;
    let repair = match why {
        Unready::NotInstalled(_) => format!("install and sign in to the {host} CLI"),
        Unready::NoPlugin(_) => {
            format!("install or update Nightshift in {host}, or choose another agent")
        }
        Unready::NoLaunch(_) => recovery::repair(site, &recovery::effective_scope(site, host)),
    };
    repair.trim_end_matches('.').to_owned()
}

/// One shell word, as bash's `%q` writes it; one of several lines in single quotes, since a
/// backslash before the end of a line joins the lines.
fn quoted(arg: &str) -> String {
    if arg.is_empty() || arg.contains('\n') {
        return format!("'{}'", arg.replace('\'', "'\\''"));
    }
    arg.chars().fold(String::new(), |mut out, c| {
        if !(c.is_ascii_alphanumeric() || "_./:=@%+,-".contains(c)) {
            out.push('\\');
        }
        out.push(c);
        out
    })
}

/// The repairs of an agent's program that ended as it was started. Each takes a command line, so
/// the app leaves them out.
pub(crate) const CLI_REPAIRS: [&str; 2] = [CLI_OPTION, CLI_TRUST];
const CLI_OPTION: &str =
    "read the message and the CLI's --help, add the option after --, and retry";
const CLI_TRUST: &str = "if you trust the files of this project, run";

/// What to do about `host`'s program that ended as it was started and `said` why: run `again`,
/// which ends in the `--` its own options follow. The option that trusts a folder is known, and is
/// the person's to give.
fn cli_repair(host: &str, said: &str, again: &str) -> String {
    crate::host::hosts::trust_asked(host, said).map_or_else(
        || format!("{CLI_OPTION}: {again}"),
        |flag| format!("{CLI_TRUST}: {again} {flag}"),
    )
}

/// Print a refused verdict and, when there is one, the repair that follows it; the exit status a
/// refusal returns.
fn refuse(verdict: &str, repair: Option<&str>) -> u8 {
    println!("refuse {verdict}");
    if let Some(r) = repair {
        println!("repair {r}");
    }
    1
}

/// The records' lock, tried `tries` times, or the refusal already printed.
fn hold_records(
    site: &crate::project::site::Site,
    tries: u32,
) -> Result<crate::system::lock::PidLock, u8> {
    site.hold(tries).ok_or_else(|| {
        refuse(
            "lock another change to the records holds the site lock",
            Some("run this again in a moment"),
        )
    })
}

/// Who acts in the project of `site`: `by` when the call names somebody, else the person who runs
/// it. The exit status of the refusal, already printed, when no name can go on the record.
fn acting(
    site: &crate::project::site::Site,
    by: &str,
) -> Result<nightshift_domain::person::Actor, u8> {
    crate::project::person::acting(site, by)
        .map_err(|nameless| refuse(&nameless.what(), Some(nameless.repair())))
}

/// How the Coordinator goes on while an agent of `shift` is still at work: it never waits in its turn.
fn once_it_ended(shift: &str, then: &str) -> String {
    format!(
        "it ends by itself: go on with another item, or run `ns wait-agents --shift {shift}` in the background and end the turn; {then} once it has ended"
    )
}

/// The hosts `--host` takes.
fn hosts_to_pass() -> String {
    format!(
        "--host takes one of {}",
        crate::host::hosts::names().join(", ")
    )
}

/// What a `--host` that names no registered host is told, with the hosts there are.
fn unknown_host(said: &str) -> String {
    if said.is_empty() {
        return format!("--host is required: {}", hosts_to_pass());
    }
    crate::host::hosts::no_host(said)
}

/// Checks the model and the effort a command gives an agent of `host` by what the host listed when
/// it was last asked. A model the host did not list is taken, and said to be unlisted.
///
/// # Errors
/// The host cannot be started with the two together, or it lists the model and that one does not
/// take the effort.
fn check_model(host: &str, model: &str, effort: &str) -> Result<(), String> {
    use crate::crew::offered_models::{standing, Standing};
    use crate::host::hosts;
    if hosts::known(host) {
        nightshift_domain::worker_choice::launch_choice(
            &hosts::spelling(host),
            model,
            effort,
            &[],
        )?;
    }
    match standing(host, model, effort) {
        Ok(Standing::Listed) => {}
        Ok(Standing::NoEffort(why)) => return Err(why),
        // Without a list the model is taken as it is.
        Ok(Standing::Unlisted(unlisted)) | Err(unlisted) => note(&unlisted),
    }
    Ok(())
}

/// Checks each agent `said` names for the project of `site`: its model and effort as
/// [`check_model`] does, its character and its skills by the ones there are.
///
/// # Errors
/// What one of them cannot be given, with the ones that fit.
fn check_seats<'a>(
    site: &crate::project::site::Site,
    said: impl IntoIterator<Item = &'a nightshift_domain::assignment::Assignment>,
) -> Result<(), String> {
    let said: Vec<_> = said.into_iter().collect();
    for seat in said.iter().filter_map(|one| one.seat.as_ref()) {
        check_model(
            &seat.host,
            seat.model.as_deref().unwrap_or_default(),
            seat.effort.as_deref().unwrap_or_default(),
        )?;
    }
    let mut shaped = said.iter().filter(|one| one.shapes_its_agent()).peekable();
    if shaped.peek().is_none() {
        return Ok(());
    }
    let casting = crate::casting::Casting::of(site)?;
    shaped.try_for_each(|one| casting.check_named(one))
}

/// What opens a line that tells the caller something and refuses nothing.
pub(crate) const NOTE: &str = "note: ";

/// Tells the caller `words` beside what the verb does.
fn note(words: &str) {
    eprintln!("{NOTE}{words}");
}

/// Says that `said` names none of the plans that wait, so what is added goes into a new plan of
/// that name; nothing while no plan waits, when the name can be no other plan's misspelled.
fn note_new_plan(site: &crate::project::site::Site, said: &str) {
    use crate::planning::plans;
    if plans::taking(site, said).is_none() && !plans::waiting(site).is_empty() {
        note(&format!(
            "{}. It goes into a new plan of that name",
            plans::no_plan(site, said)
        ));
    }
}

/// That `said` is none of the actions a verb takes, and the ones it does.
fn no_action(said: &str, actions: &[&str]) -> String {
    nightshift_domain::fits::ACTION.refusal(said, actions)
}
