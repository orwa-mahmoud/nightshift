//! The pre-tool guard, for every host. Mechanical safety from explicit owner policy: the plan
//! room, the shift's control files, rules file and lease, a spent hard budget, the tool-deny list
//! and the command rules. The plan room holds the conversation that opened it, and every other rule
//! the conversation that works the shift; any other conversation in the project is never refused.
//! The guard is hardening, not a sandbox.

use crate::system::fs::OnDisk as _;
use std::path::Path;

use crate::crew::helpers;
use crate::crew::subagent_work;
use crate::host::hardhat::Guard;
use crate::host::hardhat_command::{self, Knobs};
use crate::host::hook_io;
use crate::host::hosts;
use crate::host::open_calls;
use crate::host::ownership::{self, Mode, Verdict};
use crate::host::pulse;
use crate::planning::plan_room;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::rules::owner_request as proof;
use crate::shift::fence;
use crate::shift::lease;
use crate::shift::shift_log;
use crate::shift::shift_records;
use nightshift_domain::hardhat_heredoc::scrub;
use nightshift_domain::hardhat_powershell::as_shell;
use nightshift_domain::owner_request::{self, Shell};
use nightshift_domain::state_kind::{refuse_message, StateKind};

use super::Hook;

/// The answer to a call whose payload is not a JSON object: no guard can see what it would do.
const UNREADABLE_DENY: &str = "BLOCKED: the hook payload is unreadable while a shift is active. Retry after the host can provide valid hook JSON.";
const UNREADABLE_LOG: &str =
    "hardhat: the host sent a hook payload that is not a JSON object, and the call was refused";
const CONTROL_DENY: &str = "BLOCKED: shift control files are owner-owned while the night is armed. Do not delete or forge .shift-armed, .ended, STOP, .shift-session, work-target, work-mode, shift-policy.json, shift-defaults.json, or deadline, and do not delete the punch list. Park the need in {lot} and keep working.";

/// What the guard answers.
enum Answer {
    Deny(String),
    Allow,
}

struct Call<'a> {
    hook: &'a Hook,
    tool: &'a str,
    cmd: &'a str,
    raw: &'a str,
    session: &'a str,
    scrubbed: String,
}

/// The command of a shell tool as the guard reads it. A tool that names `PowerShell` runs nothing
/// else.
fn read_as_shell(tool: &str, cmd: &str) -> String {
    if tool == "PowerShell" {
        scrub(&as_shell(cmd))
    } else {
        scrub(cmd)
    }
}

pub(super) fn shell_tool(host: &str, tool: &str) -> bool {
    hook_io::listed(host, "SHELL_TOOLS", tool)
}

/// Start's distinctive binding probe, on a shell tool.
fn binding_probe(host: &str, tool: &str, cmd: &str) -> bool {
    shell_tool(host, tool)
        && (cmd == ": nightshift-binding-probe" || cmd == "$null = 'nightshift-binding-probe'")
}

fn plan_probe(host: &str, tool: &str, cmd: &str) -> bool {
    shell_tool(host, tool)
        && (cmd == ": nightshift-plan-probe" || cmd == "$null = 'nightshift-plan-probe'")
}

/// The shift the site resolves is armed, not ended, and has open boxes, a standing stop-work order,
/// or every box ticked but what the clock-out gate holds it for; with several shifts and none
/// selected, any of them.
fn run_active(site: &Site) -> bool {
    let (Some(ended), Some(punch), Some(armed), Some(stop)) = (
        site.path("ended"),
        site.path("punch-list"),
        site.path("armed"),
        site.path("stop"),
    ) else {
        return false;
    };
    if is_plain_file(&ended) || !armed.holds_file() || !punch.holds_file() {
        return false;
    }
    if is_plain_file(&stop) {
        return true;
    }
    crate::shift::punch_file::count(&punch, ' ').is_none_or(|n| n > 0)
        || crate::shift::closing::done_shift_held(site)
}

fn active(site: &Site) -> bool {
    if site.keeps_shifts() && site.selected_shift().is_none() {
        return nightshift_domain::layout::shifts(site.state())
            .iter()
            .any(|r| run_active(&site.for_shift(r)));
    }
    run_active(site)
}

fn payload_unreadable(raw: &str) -> bool {
    raw.is_empty() || !serde_json::from_str::<serde_json::Value>(raw).is_ok_and(|v| v.is_object())
}

fn refuse_unreadable(site: &Site) -> String {
    let logged = shift_log::text(site).contains(UNREADABLE_LOG);
    if !logged {
        if let Err(e) = shift_log::append(site, UNREADABLE_LOG) {
            eprintln!("nightshift: the shift log was not written: {e}");
        }
    }
    UNREADABLE_DENY.into()
}

/// The owner's emergency commands, run through the plugin's own launcher on this workspace: stop,
/// reset and purge (purge only with its confirmation path).
fn trusted_shift_control(cmd: &str, plugin: &Path, workspace: &Path) -> bool {
    // PowerShell calls a quoted path with `&`, and runs what stands in brackets.
    let called = cmd.strip_prefix("& ");
    if called.is_some_and(|c| c.contains(['(', '{', '@'])) {
        return false;
    }
    let cmd = called.unwrap_or(cmd);
    if cmd.is_empty() || cmd.contains(['\n', '\r', ';', '&', '|', '`', '$', '<', '>']) {
        return false;
    }
    let Some(tokens) = nightshift_domain::hardhat_text::split_tokens(cmd) else {
        return false;
    };
    // The launcher and a verb, at the least.
    if tokens.len() < 2 {
        return false;
    }
    let at = usize::from(matches!(
        tokens[0].as_str(),
        "bash" | "sh" | "/bin/bash" | "/usr/bin/bash"
    ));
    let Some(verb) = launcher_verb(&tokens[at..], plugin) else {
        return false;
    };
    let Some((project, confirm)) = control_flags(&tokens[at + 2..]) else {
        return false;
    };
    // Without --project the dispatcher acts on this conversation's own workspace.
    let project = if project.is_empty() {
        workspace.display().to_string()
    } else {
        project
    };
    is_workspace(&project, workspace) && (verb != "purge-workspace" || !confirm.is_empty())
}

/// A plain file named by a path with a folder in it, its folder's links resolved.
fn regular_file(p: &str) -> Option<std::path::PathBuf> {
    let path = Path::new(p);
    if !is_plain_file(path) || !p.contains(std::path::is_separator) {
        return None;
    }
    Some(
        crate::system::fs::resolved(path.parent()?)
            .ok()?
            .join(path.file_name()?),
    )
}

/// The plugin's own launchers: the one of every shell, and native Windows' own.
const LAUNCHERS: [&str; 2] = ["runtime/ns", "runtime/windows/ns.ps1"];

/// Whether `word` is the path of one of the plugin's own launchers.
fn is_launcher(word: &str, plugin: &Path) -> bool {
    let Ok(plugin) = crate::system::fs::resolved(plugin) else {
        return false;
    };
    regular_file(word).is_some_and(|launcher| {
        LAUNCHERS.iter().any(|own| {
            regular_file(&plugin.join(own).display().to_string()).as_ref() == Some(&launcher)
        })
    })
}

/// The shift-control verb `tokens` run, when the first is the plugin's own launcher and the
/// second one of its emergency verbs.
fn launcher_verb<'a>(tokens: &'a [String], plugin: &Path) -> Option<&'a str> {
    if !is_launcher(tokens.first()?, plugin) {
        return None;
    }
    tokens
        .get(1)
        .map(String::as_str)
        .filter(|v| ["stop-shift", "reset-shift", "purge-workspace"].contains(v))
}

/// The project and the confirmation path a shift-control verb's flags name, each empty when
/// not named; `None` for a flag it does not take or one without its value.
fn control_flags(flags: &[String]) -> Option<(String, String)> {
    let (mut project, mut confirm) = (String::new(), String::new());
    for pair in flags.chunks(2) {
        let [tok, value] = pair else {
            return None;
        };
        match tok.as_str() {
            "--project" => project.clone_from(value),
            "--shift" | "--reason" => {}
            "--confirm-path" => confirm.clone_from(value),
            _ => return None,
        }
    }
    Some((project, confirm))
}

/// Whether the absolute `project`, followed through its link when it has one, is `workspace`.
fn is_workspace(project: &str, workspace: &Path) -> bool {
    if !nightshift_domain::path_text::is_absolute(project) {
        return false;
    }
    let Ok(own) = crate::project::workspace::workspace_root(Path::new(project)) else {
        return false;
    };
    crate::system::fs::resolved(workspace).is_ok_and(|w| own == w)
}

fn plan_room_message(host: &str, site: &Site) -> String {
    format!("BLOCKED: the plan room is open, so nothing is implemented in this conversation. Tell the owner they are in the plan room and that this change was not made. Here you read, explore and write the plan into {}. To build, the owner leaves the plan room: they type {}, or approve the plan and type {}.", plan_room::place_name(site), hosts::typed_skill(host, "plan-exit"), hosts::typed_skill(host, "start"))
}

fn block_message(site: &Site, list: &str, entry: &str) -> String {
    format!("BLOCKED: the plan room blocks this: it matches `{entry}` in planRoom.{list}, the owner's list in {}. The change was not made. Keep planning; the owner edits that list to allow it.", site.name("rules"))
}

/// Whether the call runs the command that enters this project's plan room. The room binds to the
/// conversation once the command has run.
pub(super) fn enters_plan_room(host: &str, site: &Site, tool: &str, cmd: &str) -> bool {
    let verb = "plan-enter";
    shell_tool(host, tool)
        && cmd.contains(verb)
        && owner_request::arguments(&scrub(cmd), verb)
            .is_some_and(|given| names_workspace(&given, site.workspace()))
}

/// Whether the conversation `session` is working the armed shift, so no plan room may hold it.
pub(super) fn works_shift(site: &Site, session: &str) -> bool {
    !session.is_empty() && active(site) && session == shift_records::session_line(site, 1)
}

/// The refusal of a conversation that works the shift and would enter the plan room. A room its
/// `probe` opened is closed again.
fn refuse_shift_conversation(c: &Call<'_>, site: &Site, probe: bool) -> Answer {
    if probe {
        if let Err(e) = plan_room::withdraw(site, c.session) {
            eprintln!("nightshift: the plan room was not withdrawn: {e}");
        }
    }
    Answer::Deny("BLOCKED: this conversation is working the shift, so it cannot enter the plan room, and the plan room was not opened. Plan in another conversation, or stop the shift first.".into())
}

/// Whether the call starts a shift of this project.
fn starts_shift(c: &Call<'_>, site: &Site) -> bool {
    shell_tool(c.hook.host, c.tool)
        && ["start-shift", "start-preflight"].iter().any(|verb| {
            c.cmd.contains(verb)
                && owner_request::arguments(&c.scrubbed, verb)
                    .is_some_and(|given| names_workspace(&given, site.workspace()))
        })
}

/// What the plan room says to this call: `Some(Deny)`, `Some(Allow)` for a probe that bound the
/// room, `None` to carry on. A room holds the conversation that opened it and no other, whether or
/// not a shift is armed.
fn plan_room(c: &Call<'_>, site: &Site, guard: &Guard<'_>) -> Option<Answer> {
    let host = c.hook.host;
    let holds = plan_room::holds(site, c.session);
    let probe = c.hook.input.agent_id.is_empty()
        && plan_probe(host, c.tool, c.cmd)
        && plan_room::is_waiting(site);
    let enters = probe || enters_plan_room(host, site, c.tool, c.cmd);
    if enters && !holds && works_shift(site, c.session) {
        return Some(refuse_shift_conversation(c, site, probe));
    }
    if probe && plan_room::bind(site, c.session, host) {
        return Some(Answer::Allow);
    }
    if !holds {
        return None;
    }
    let exit = hosts::typed_skill(host, "plan-exit");
    let start = hosts::typed_skill(host, "start");
    if !guard.only_reads(c.tool, c.cmd) && guard.targets_plan_room(c.tool, c.raw, &c.scrubbed) {
        return Some(Answer::Deny(format!("BLOCKED: the plan room marker is the owner's. Only the owner leaves the plan room, with {exit} or by typing {start}.")));
    }
    if starts_shift(c, site) {
        return Some(Answer::Deny(format!("BLOCKED: this conversation is in the plan room, so it starts no shift. The owner leaves the room and starts in one step by typing {start}, or leaves it with {exit}.")));
    }
    plan_room_denial(c, site, guard).map(Answer::Deny)
}

fn plan_room_denial(c: &Call<'_>, site: &Site, guard: &Guard<'_>) -> Option<String> {
    let host = c.hook.host;
    if hook_io::listed(host, "WRITE_TOOLS", c.tool) {
        return match guard.plan_write_inside(c.tool, c.raw, &c.scrubbed) {
            Some(true) => None,
            _ => Some(plan_room_message(host, site)),
        };
    }
    if shell_tool(host, c.tool) {
        if guard.rules_targeted(&c.scrubbed) {
            return Some(format!("BLOCKED: the plan room keeps {} to the owner: it holds the room's block lists. Read it with the file-reading tool if the plan needs it; changing it is the owner's.", site.name("rules")));
        }
        return match plan_room::blocked_command(site, &c.scrubbed) {
            Ok(Some(entry)) => Some(block_message(site, "blockedCommands", &entry)),
            Ok(None) => None,
            Err(plan_room::ListError::Unreadable(why)) => Some(format!("BLOCKED: the plan room cannot read its command list: {why}. Fix {} or run Setup again.", site.name("rules"))),
        };
    }
    match plan_room::blocked_tool(site, c.tool) {
        Ok(Some(entry)) => Some(block_message(site, "blockedTools", &entry)),
        Ok(None) => None,
        Err(plan_room::ListError::Unreadable(why)) => Some(format!(
            "BLOCKED: the plan room cannot read its tool list: {why}. Fix {} or run Setup again.",
            site.name("rules")
        )),
    }
}

/// The loop guard's refusal of this request, for the session that owns a live shift whose rules
/// set a stopping threshold. Every other case lets the request through.
fn repeated(hook: &Hook) -> Option<String> {
    let workspace = hook.workspace()?;
    if !super::live_or_planning(&workspace) {
        return None;
    }
    let site = hook.site(&workspace)?;
    let session = hook.input.session_id.as_str();
    if !pulse::owner_ok(&site, session) {
        return None;
    }
    crate::host::loop_guard::refuse(&site, hook.host, session, &hook.input.raw)
}

pub fn run(hook: &Hook) -> u8 {
    let answer = match decide(hook) {
        Answer::Allow => repeated(hook).map_or(Answer::Allow, Answer::Deny),
        denied @ Answer::Deny(_) => denied,
    };
    if let Answer::Deny(reason) = answer {
        // A refusal names state files by their full path in this workspace.
        let reason = hook
            .workspace()
            .and_then(|w| Site::open(&w, crate::verbs::named_shift()).ok())
            .map_or(reason.clone(), |site| {
                site.for_session(&hook.input.session_id).expand(&reason)
            });
        Hook::say(&hook_io::deny(hook.host, &reason));
    } else {
        begun(hook);
    }
    0
}

/// What the call runs, as it is safe to show: its command, or the tool's name.
fn shown_call(hook: &Hook) -> String {
    let input = &hook.input;
    if shell_tool(hook.host, &input.tool) && !input.command.trim().is_empty() {
        nightshift_domain::observed::describe(&input.command)
    } else {
        input.tool.clone()
    }
}

/// The record and the pulse of a call that begins, so the time it runs is told from a session that
/// sits still. A subagent's call is its own conversation's, and beats the pulse of the item it works.
fn begun(hook: &Hook) {
    let site = hook.workspace().and_then(|w| hook.site(&w));
    let Some(site) = site.filter(active) else {
        return;
    };
    let (id, who) = super::call(hook);
    if !pulse::holds(&site, who.session) {
        return;
    }
    let beaten = match subagent_work::agent_of(&site, who.agent).filter(|_| !who.agent.is_empty()) {
        Some(agent) => pulse::begin(
            &site.for_shift(&agent),
            &nightshift_domain::subagent::session(who.agent),
        ),
        None => pulse::begin(&site, who.session),
    };
    if let Err(e) = beaten.and(open_calls::begin(&site, id, who, &shown_call(hook))) {
        eprintln!("nightshift: this call was not recorded: {e}");
    }
    if shell_tool(hook.host, &hook.input.tool) {
        let run = subagent_work::agent_of(&site, who.agent).filter(|_| !who.agent.is_empty());
        let run = run.map_or_else(|| site.clone(), |agent| site.for_shift(&agent));
        let call = helpers::Call {
            id,
            command: &hook.input.command,
        };
        if let Err(e) = helpers::begun(&run, call) {
            eprintln!("nightshift: the agent this command asks was not recorded: {e}");
        }
    }
}

fn decide(hook: &Hook) -> Answer {
    let input = &hook.input;
    let workspace = match hook.guarded() {
        Ok(Some(workspace)) => workspace,
        Ok(None) => return Answer::Allow,
        Err(e) => return Answer::Deny(format!("BLOCKED: {e}")),
    };
    if !super::revival() && !super::live_or_planning(&workspace) {
        return Answer::Allow;
    }
    let Some(site) = hook.site(&workspace) else {
        return Answer::Allow;
    };
    // Reading the rules keeps their last good copy and parks a broken file's notice, as every
    // hook call does; each check below reads them for itself and refuses on a broken file.
    if site.path("rules").is_some_and(|r| r.holds_file()) {
        let _ = crate::rules::rules_loader::load(
            &site,
            crate::rules::rules_loader::Strictness::Lenient,
            &crate::record::decisions::ParkNotice,
        );
    }
    let call = Call {
        hook,
        tool: &input.tool,
        cmd: &input.command,
        raw: &input.raw,
        session: &input.session_id,
        scrubbed: read_as_shell(&input.tool, &input.command),
    };
    let stands_down = hook.adapter.stands_down(&site, &input.transcript);
    if !stands_down {
        super::note_copy(hook, &site);
    }
    let own = is_own(&call, &site);
    let kind = crate::project::state_dir::kind(&workspace);
    if matches!(kind, StateKind::Malformed | StateKind::Future) {
        return if own || plan_room::holds(&site, call.session) {
            Answer::Deny(format!("BLOCKED: {}", refuse_message(kind)))
        } else {
            Answer::Allow
        };
    }
    let guard = Guard::new(&site, &input.cwd, hook.host);
    if let Some(a) = plan_room(&call, &site, &guard) {
        return a;
    }
    if !active(&site) {
        return outside_shift(hook, &site);
    }
    if !own {
        return not_the_shifts(&call, &site, &workspace);
    }
    if let Some(a) = runtime_owned(&call, &site, &guard, &workspace) {
        return a;
    }
    if stands_down {
        return Answer::Allow;
    }
    owned(&call, &site, &guard)
}

/// Whether the shift's own side makes the call. A payload that cannot be read names no conversation,
/// so only the process that works a shift is known by it.
fn is_own(call: &Call<'_>, site: &Site) -> bool {
    let hook = call.hook;
    if payload_unreadable(call.raw) {
        return super::revival() || super::in_shifts_process(hook, site);
    }
    super::on_shift(hook, site, binding_probe(hook.host, call.tool, call.cmd))
}

/// The answer for a conversation that has no part in the shift: every call runs. Only the owner's two
/// commands, run on their own, are looked at, since they change the shift: one the owner asked for in
/// this conversation gets its pass, and any other hears here how to ask them, where the command
/// itself would only refuse.
fn not_the_shifts(call: &Call<'_>, site: &Site, workspace: &Path) -> Answer {
    let changes_shift = shell_tool(call.hook.host, call.tool)
        && matches!(owner_request::in_shell(call.cmd), Shell::Alone(_));
    changes_shift
        .then(|| owner_command(call, site, workspace))
        .flatten()
        .unwrap_or(Answer::Allow)
}

/// A call with no active shift is allowed, except from a recovered worker that no longer owns
/// an armed, unended shift with a punch list.
fn outside_shift(hook: &Hook, site: &Site) -> Answer {
    if !super::revival() {
        return Answer::Allow;
    }
    let nonce = crate::system::env::var("NIGHTSHIFT_LEASE_NONCE").unwrap_or_default();
    let generation = crate::system::env::var("NIGHTSHIFT_LEASE_GENERATION").unwrap_or_default();
    let owns = lease::load(site).is_some_and(|l| {
        l.host == hook.host
            && l.generation.to_string() == generation
            && l.nonce == nonce
            && !nonce.is_empty()
    });
    let (armed, punch, ended) = (
        site.path("armed"),
        site.path("punch-list"),
        site.path("ended"),
    );
    if !armed.is_some_and(|a| a.holds_file())
        || !punch.is_some_and(|p| p.holds_file())
        || ended.is_some_and(|e| is_plain_file(&e))
        || !owns
    {
        return Answer::Deny("BLOCKED: this recovered worker no longer owns an active shift. Do not continue after clock-out.".into());
    }
    Answer::Allow
}

/// The answer, during a shift, for a call whose payload cannot be read, one that reaches the
/// runtime-owned lease, or the owner's own shift control; `None` for every other call.
fn runtime_owned(
    call: &Call<'_>,
    site: &Site,
    guard: &Guard<'_>,
    workspace: &Path,
) -> Option<Answer> {
    let hook = call.hook;
    if payload_unreadable(call.raw) {
        return Some(Answer::Deny(refuse_unreadable(site)));
    }
    let shell = shell_tool(hook.host, call.tool);
    let lease_command = if shell {
        call.scrubbed.clone()
    } else {
        call.cmd.to_owned()
    };
    if guard.targets_lease(call.tool, call.raw, &lease_command) {
        return Some(Answer::Deny("BLOCKED: the process lease is runtime-owned, as is its mutex identity. Do not read, delete, or rewrite either file; issue STOP from another session if ownership must be reset.".into()));
    }
    let owners = if shell {
        owner_command(call, site, workspace)
    } else {
        owner_command_elsewhere(call)
    };
    if owners.is_some() {
        return owners;
    }
    let trusted = shell
        && hook
            .plugin_root
            .as_ref()
            .is_some_and(|root| trusted_shift_control(call.cmd, root, workspace));
    trusted.then_some(Answer::Allow)
}

const RECORDS_FOLDER_DENY: &str = "BLOCKED: where a project keeps its records is the owner's to change, and never while a shift works. Park the need in {lot} and keep working. ns records-folder on its own only says which folder is in use.";
const STOPPED_DENY: &str = "BLOCKED: a stop-work order is in place for this shift, so nothing new starts. Only wrap-up runs: commit the work in hand as a wip: commit (git add, then git commit -m \"wip: ...\"), say in the item's receipt where it stands, and end your turn.";
const FORGED_DENY: &str = "BLOCKED: only the host runs the hook that keeps the owner's messages. A message an agent writes there is not the owner's, and changes nothing. Any other ns command has its verb written out, not held in a variable.";

/// The answer for one of the owner's two commands, which change the armed shift's rules or
/// deadline, or for a call that feeds the hook keeping the owner's messages; `None` for any other
/// call. A command the owner asked for gets its pass here, where the host says which conversation
/// and which agent makes the call; any other waits for their yes.
fn owner_command(c: &Call<'_>, site: &Site, workspace: &Path) -> Option<Answer> {
    // One that only reads or prints runs nothing it names.
    if nightshift_domain::hardhat_text::only_reads(c.cmd) {
        return None;
    }
    let call = match owner_request::in_shell(c.cmd) {
        Shell::Other => return None,
        Shell::Forged => return Some(Answer::Deny(FORGED_DENY.into())),
        Shell::Mixed => return Some(Answer::Deny("BLOCKED: ns extend, ns set-rule and ns profile-review change what the owner set for an armed shift, so each runs alone: one command, its values written out, with nothing before or after it. Name the shift with --shift.".into())),
        // A waiting plan changes under the rules any other command runs under.
        Shell::Alone(call) if crate::verbs::changes_a_plan(&call) => return None,
        Shell::Alone(call) => call,
    };
    // The command of another project finds no pass there and refuses itself.
    let words = nightshift_domain::hardhat_text::split_tokens(c.cmd).unwrap_or_default();
    if !names_workspace(&words, workspace) {
        return None;
    }
    let asked = match crate::verbs::owner_change(&call, workspace) {
        Ok(asked) => asked,
        Err(why) => {
            return Some(Answer::Deny(format!(
                "BLOCKED: {}: {why}. Nothing was changed.",
                call[0]
            )))
        }
    };
    if let Some(asked) = asked.filter(|a| !a.settled) {
        let input = &c.hook.input;
        let own = crate::rules::rule_change::of_shift(site).selected_shift();
        let caller = proof::Caller {
            session: c.session,
            agent: &input.agent_id,
            transcript: &input.transcript,
            shift: own.as_deref(),
        };
        match proof::pass(site, caller, &asked) {
            Ok(Ok(())) => {}
            Ok(Err(missing)) => {
                return Some(Answer::Deny(format!(
                    "BLOCKED: {}. Until it is theirs, park the need in {} and keep working.",
                    proof::refusal(&missing, &call, &asked.change),
                    site.name("parking-lot")
                )))
            }
            Err(e) => {
                return Some(Answer::Deny(format!(
                    "BLOCKED: the owner's request cannot be checked: {e}. Nothing was changed."
                )))
            }
        }
    }
    // Only the plugin's own launcher is let past the rules that follow.
    let ours = c.hook.plugin_root.as_ref().is_some_and(|root| {
        nightshift_domain::hardhat_text::split_tokens(c.cmd)
            .is_some_and(|t| t.iter().take(2).any(|word| is_launcher(word, root)))
    });
    ours.then_some(Answer::Allow)
}

/// The answer for a tool that is not the host's own shell and runs commands or types them into a
/// terminal, such as a server's: an owner command there runs where no conversation's proof reaches
/// it, so it is refused, as is one that feeds the hook keeping the owner's messages.
fn owner_command_elsewhere(c: &Call<'_>) -> Option<Answer> {
    if !owner_request::shell_like(c.tool) {
        return None;
    }
    let mut said = crate::host::hardhat::payload_texts(c.raw, c.hook.host);
    said.push(c.cmd.to_owned());
    let read: Vec<Shell> = said.iter().map(|t| owner_request::in_shell(t)).collect();
    if read.contains(&Shell::Forged) {
        return Some(Answer::Deny(FORGED_DENY.into()));
    }
    read.iter().any(|r| *r != Shell::Other).then(|| {
        Answer::Deny("BLOCKED: ns extend, ns set-rule and ns profile-review change what the owner set for an armed shift, so an agent runs them only with the host's own shell tool, where the owner's request is checked. Nothing was changed.".into())
    })
}

/// Whether the project the words of a command name, if they name one, is `workspace`.
fn names_workspace(tokens: &[String], workspace: &Path) -> bool {
    tokens
        .iter()
        .position(|t| t == "--project")
        .is_none_or(|i| {
            tokens
                .get(i + 1)
                .is_some_and(|p| is_workspace(p, workspace))
        })
}

/// How the owner's two commands are written, through this plugin's own launcher.
fn owner_commands(hook: &Hook) -> (String, String) {
    let ns = hook.plugin_root.as_ref().map_or_else(
        || "ns".to_owned(),
        |root| format!("\"{}\"", root.join("runtime/ns").display()),
    );
    (
        format!("{ns} {} --hours N (or --until TIME)", owner_request::EXTEND),
        format!(
            "{ns} {} RULE VALUE --scope shift (or project)",
            owner_request::SET_RULE
        ),
    )
}

/// Start's probe is also its compare-and-set result: a Start that could not bind `session`, or
/// lost the binding to `record`'s session, is denied.
fn lost_start(session: &str, record: &str) -> Option<Answer> {
    if session.is_empty() || record.is_empty() {
        return Some(Answer::Deny("BLOCKED: Start could not bind this session atomically. Issue STOP, inspect with Doctor, and retry Start.".into()));
    }
    if session != record {
        return Some(Answer::Deny("BLOCKED: another session already owns this shift. Reopen that conversation or issue STOP before running Start again.".into()));
    }
    None
}

/// The guard for a call that may be the shift's own: ownership, then every shift-scoped rule.
fn owned(c: &Call<'_>, site: &Site, guard: &Guard<'_>) -> Answer {
    let hook = c.hook;
    let caller = super::caller(hook, site);
    let probe = binding_probe(hook.host, c.tool, c.cmd);
    match ownership::unbound(site, &caller, Mode::Hardhat, probe) {
        Verdict::Pass => return Answer::Allow,
        Verdict::Refuse(m) => return Answer::Deny(m),
        Verdict::Owner => {}
    }
    // Only the binding tools write the record, so a passive read cannot steal the shift.
    if !ownership::session_present(site)
        && !c.session.is_empty()
        && hook_io::listed(hook.host, "BINDING_TOOLS", c.tool)
    {
        let session_host = hook.adapter.session_host(&hook.input.transcript);
        // A second first-writer losing the claim is not an error: the record already stands.
        let _ = ownership::session_claim(site, &caller, session_host);
    }
    let record = match ownership::rebind(site, &caller, Mode::Hardhat) {
        Ok(record) => record,
        Err(Verdict::Pass) => return Answer::Allow,
        Err(Verdict::Refuse(m)) => return Answer::Deny(m),
        Err(Verdict::Owner) => shift_records::session_line(site, 1),
    };
    if let Some(denied) = probe.then(|| lost_start(c.session, &record)).flatten() {
        return denied;
    }
    // A conversation the shift has moved away from is refused with a pointer to where it went.
    if hook.adapter.stale_origin(site, c.session) {
        if let Some(m) = hook.adapter.stale_origin_message(site, site.workspace()) {
            return Answer::Deny(m);
        }
    }
    match ownership::authorize(site, &caller, Mode::Hardhat, Some(&record)) {
        Verdict::Pass => return Answer::Allow,
        Verdict::Refuse(m) => return Answer::Deny(m),
        Verdict::Owner => {}
    }
    rules(c, site, guard)
}

/// The shift-scoped rules for the shift's own conversation.
fn rules(c: &Call<'_>, site: &Site, guard: &Guard<'_>) -> Answer {
    let hook = c.hook;
    let Ok(tool_rules) = hardhat_command::tool_rules(site) else {
        return Answer::Deny(unreadable_tool_rules(site));
    };
    if let Some(denial) = owner_files_denial(c, site, guard) {
        return Answer::Deny(denial);
    }
    if fence::site_paused(site) && !guard.restricted_allows(c.tool, c.raw, &c.scrubbed, "wrapup") {
        return Answer::Deny(STOPPED_DENY.into());
    }
    let deny_of = |tool: &str| {
        tool_rules
            .as_ref()
            .and_then(|r| r.iter().find(|(t, _)| t == tool))
            .map(|(_, m)| m.clone())
    };
    if let Some(answer) = question_answer(c, site, deny_of) {
        return answer;
    }
    if !c.tool.is_empty() {
        if let Some(m) = deny_of(c.tool).filter(|m| !m.is_empty()) {
            return Answer::Deny(m);
        }
    }
    if shell_tool(hook.host, c.tool) {
        let knobs = Knobs::read(site);
        if let Some(reason) =
            hardhat_command::command_reason(site, &knobs, &c.scrubbed, c.cmd, &hook.input.cwd)
        {
            return Answer::Deny(reason);
        }
    }
    Answer::Allow
}

/// Why the tool rules cannot run: the rules file cannot be read, or its `toolDeny` is not a JSON
/// object of string values.
fn unreadable_tool_rules(site: &Site) -> String {
    let why = match crate::rules::rules_check::check(site) {
        crate::rules::rules_check::Check::Broken(why) => why,
        _ => String::new(),
    };
    if why.is_empty() {
        format!("BLOCKED: toolDeny is not a JSON object of string values, so the tool rules cannot run. Fix {} or run Setup again (/nightshift:setup on Claude Code; ask Nightshift to set up on Codex).", site.name("rules"))
    } else {
        format!("BLOCKED: {} cannot be read ({why}), so the tool rules cannot run. Fix it or run Setup again (/nightshift:setup on Claude Code; ask Nightshift to set up on Codex).", site.name("rules"))
    }
}

/// Whether the call changes where a project keeps its records, in the host's own shell or in a tool
/// that runs commands.
fn changes_records_folder(c: &Call<'_>) -> bool {
    if shell_tool(c.hook.host, c.tool) {
        return owner_request::changes_records_folder(&c.scrubbed);
    }
    owner_request::shell_like(c.tool)
        && crate::host::hardhat::payload_texts(c.raw, c.hook.host)
            .iter()
            .any(|text| owner_request::changes_records_folder(text))
}

/// The denial for a call that reaches the owner's rules or control files, or that goes past
/// wrap-up once an item reached its hard budget.
fn owner_files_denial(c: &Call<'_>, site: &Site, guard: &Guard<'_>) -> Option<String> {
    if changes_records_folder(c) {
        return Some(RECORDS_FOLDER_DENY.replace("{lot}", &site.name("parking-lot")));
    }
    if guard.targets_rules(c.tool, c.raw, &c.scrubbed) {
        let (_, set_rule) = owner_commands(c.hook);
        return Some(format!("BLOCKED: the rules file is the owner's — the night does not rewrite its own rules. Park the need in {} and keep working. When the owner asks for the change in this conversation, run {set_rule} on its own.", site.name("parking-lot")));
    }
    if guard.targets_control(c.tool, c.raw, &c.scrubbed) {
        let (extend, set_rule) = owner_commands(c.hook);
        return Some(format!("{} When the owner asks in this conversation for a later deadline, run {extend} on its own; for another rule, {set_rule}.", CONTROL_DENY.replace("{lot}", &site.name("parking-lot"))));
    }
    let label = shift_records::budget_hard_open(site)?;
    (!guard.restricted_allows(c.tool, c.raw, &c.scrubbed, "wrapup")).then(|| format!("BLOCKED: {label} reached its hard budget. From the next tool call only wrap-up is allowed: commit the work in progress (git add, then git commit -m \"wip: ...\"), write the item's receipt, then close {label} as stopped: change its box to `- [-]` and add a `Stopped:` sub-bullet naming the limit, what was spent and the commit. Never tick it. Then move to the next item."))
}

/// The answer for a call to one of the host's question tools, by its `toolDeny` entry, which
/// every question tool must have; `None` for any other call.
fn question_answer(
    c: &Call<'_>,
    site: &Site,
    deny_of: impl Fn(&str) -> Option<String>,
) -> Option<Answer> {
    let hook = c.hook;
    let questions = hosts::field(hook.host, "QUESTION_TOOLS").unwrap_or_default();
    let question = questions.split_whitespace().find(|question| {
        c.tool == *question
            || (c.tool.is_empty() && hook_io::mentions_tool(hook.host, c.raw, question))
    })?;
    Some(match deny_of(question) {
        None => Answer::Deny(format!("BLOCKED: toolDeny is missing the required '{question}' entry. Add that exact host tool name to {} with a denial message, or use an empty string to allow it; run Setup again (/nightshift:setup on Claude Code; ask Nightshift to set up on Codex) to review the current template.", site.name("rules"))),
        Some(m) if !m.is_empty() => Answer::Deny(m),
        Some(_) => Answer::Allow,
    })
}
