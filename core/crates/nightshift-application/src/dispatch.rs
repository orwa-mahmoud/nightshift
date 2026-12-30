//! `ns dispatch <verb> [args…]`: how the plugin's launcher runs a verb for a skill. It names the
//! host, refuses a state-changing verb from a copy installed for another host, resolves the
//! workspace (a bound `NIGHTSHIFT_WORKSPACE` must agree with the derived one), selects the
//! shift this conversation is on, says which workspace a writing verb changes, and hands the verb the
//! workspace as `--project` when it takes one. `help` and `bind` answer here.

use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use crate::host::hosts;
use crate::project::site::Site;
use crate::project::workspace::{project_of, records_folder, workspace_root, WorkspaceError};
use crate::shift::shifts;

use crate::verbs;

/// The verbs that change something on disk: each says first which workspace it changes.
const WRITING: [&str; 47] = [
    "extend",
    "set-rule",
    "profile-review",
    "scaffold",
    "setup-project",
    "repair",
    "competition",
    "catalog",
    "review",
    "ask-agent",
    "ask-owner",
    "record-agents",
    "archive-receipts",
    "stop-shift",
    "link-workspace",
    "migrate-state",
    "plan",
    "plan-enter",
    "plan-exit",
    "plan-new",
    "plan-item",
    "plan-settings",
    "plan-write",
    "clean",
    "evidence-unavailable",
    "start-shift",
    "start-agent",
    "integrate",
    "name-branch",
    "release-worktrees",
    "send-message",
    "pages",
    "decide",
    "draft",
    "snag",
    "agents",
    "work-target",
    "share",
    "records-folder",
    "room",
    "sign",
    "sign-ask",
    "dispute",
    "tick",
    "delete-shift",
    "history-rules",
    "templates",
];

/// The writing verbs that still run on state this core cannot write: the stop-work order, which
/// every release honours where it is, and the migration and the change of the records folder, which
/// answer for such state themselves.
const WRITES_ANY_STATE: [&str; 3] = ["stop-shift", "migrate-state", "records-folder"];

/// The verbs any copy answers, whichever host it was installed for.
const READ_ONLY: [&str; 12] = [
    "character",
    "conversation",
    "computer-use",
    "files",
    "help",
    "bind",
    "path",
    "status",
    "doctor",
    "hosts",
    "time-states",
    "verify",
];

/// The verbs that act on a project named by `--project`; the dispatcher passes the workspace.
const TAKE_PROJECT: [&str; 81] = [
    "character",
    "computer-use",
    "extend",
    "set-rule",
    "profile-review",
    "archive-receipts",
    "ask-agent",
    "ask-owner",
    "record-agents",
    "competition",
    "catalog",
    "catalog-index",
    "clean",
    "continuity-handoff",
    "conversation",
    "decide",
    "delete-shift",
    "doctor",
    "draft",
    "snag",
    "evidence-compare",
    "evidence-unavailable",
    "evidence",
    "export-support",
    "files",
    "integrate",
    "name-branch",
    "release-worktrees",
    "migrate-state",
    "morning-receipt",
    "pages",
    "park-needs",
    "path",
    "plan",
    "plan-enter",
    "plan-exit",
    "plan-item",
    "plan-new",
    "plan-record",
    "plan-settings",
    "plan-write",
    "preflight-needs",
    "projects",
    "provision-recover",
    "provision",
    "punch-list",
    "purge-workspace",
    "recall",
    "repair",
    "reset-shift",
    "retain-history",
    "review",
    "records-folder",
    "room",
    "scaffold",
    "schedule",
    "send-message",
    "setup-project",
    "share",
    "shift-estimate",
    "shift-policy",
    "start-agent",
    "start-preflight",
    "start-shift",
    "start-watchman",
    "status",
    "stop-shift",
    "tick",
    "time-states",
    "work-mode",
    "work-target",
    "agents",
    "wait-agents",
    "watchman",
    "dispute",
    "keys",
    "sign",
    "sign-ask",
    "verify",
    "history-rules",
    "templates",
];

/// The verbs that run in a project whose records folder cannot be used: each says what is wrong
/// with it, puts it right, or needs no records.
const WITHOUT_RECORDS: [&str; 10] = [
    "doctor",
    "help",
    "hosts",
    "link-workspace",
    "projects",
    "purge-workspace",
    "records-folder",
    "scaffold",
    "setup-project",
    "status",
];

/// The project a host names for this conversation, else the working folder.
fn task_root() -> PathBuf {
    project_of(&verbs::host_project())
}

/// The refusal of a verb whose project's folders cannot be told: what is wrong, and what puts it
/// right.
fn refuse_workspace(error: &WorkspaceError) -> u8 {
    let (what, repair) = verbs::unusable(error);
    println!("refuse {what}");
    println!("repair {repair}");
    2
}

fn canonical(p: &Path) -> PathBuf {
    crate::system::fs::resolved_or_same(p)
}

/// The workspace `verb` runs in, and whether it was bound by the caller or derived from the task
/// root. A verb that needs no records runs in the task root when its records folder cannot be used.
fn workspace(verb: &str, task: &Path) -> Result<(PathBuf, &'static str), u8> {
    let derived = match workspace_root(task) {
        Ok(root) => root,
        Err(_) if task.holds_folder() && WITHOUT_RECORDS.contains(&verb) => {
            return Ok((task.to_path_buf(), "derived"))
        }
        Err(e) => return Err(refuse_workspace(&e)),
    };
    let Some(bound) = crate::system::env::var_os("NIGHTSHIFT_WORKSPACE")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
    else {
        return Ok((derived, "derived"));
    };
    let bound_root = workspace_root(&project_of(&bound)).map_err(|e| refuse_workspace(&e))?;
    if canonical(&bound_root) != canonical(&derived) {
        println!(
            "refuse workspace bound {} differs from derived {}",
            bound_root.display(),
            derived.display()
        );
        println!("repair cd to the bound workspace, or unset NIGHTSHIFT_WORKSPACE, then run the command again.");
        return Err(2);
    }
    Ok((bound_root, "bound"))
}

/// In place of the verb and its arguments: they are on the standard input, as a JSON list.
pub const ARGS_ON_INPUT: &str = "--args-on-input";

/// `ns dispatch <verb> [args…]`.
pub fn run(args: &[String]) -> u8 {
    if args != [ARGS_ON_INPUT] {
        return dispatched(args);
    }
    let read = std::io::read_to_string(std::io::stdin())
        .map_err(|e| e.to_string())
        .and_then(|text| serde_json::from_str::<Vec<String>>(&text).map_err(|e| e.to_string()));
    match read {
        Ok(args) => dispatched(&args),
        Err(e) => {
            eprintln!("ns: the arguments on the standard input cannot be read: {e}");
            2
        }
    }
}

/// `ns help`: every verb with what it does, then those that say nothing more of themselves.
fn print_help(host: &str) {
    println!("ns <verb> [args…] — host {host}\n");
    let mut plain = Vec::new();
    for name in verbs::commands() {
        let about = verbs::about(name);
        if about.is_empty() {
            plain.push(name);
        } else {
            println!("  {name:<22}{about}");
        }
    }
    println!("\nns <verb> --help says how to use one. These say nothing more of themselves:\n");
    for name in plain {
        println!("  {name}");
    }
}

/// Whether the install at `root` belongs to another host than `host`, for a verb that writes.
fn is_foreign(verb: &str, root: &Path, host: &str) -> bool {
    if READ_ONLY.contains(&verb) {
        return false;
    }
    let owner = hosts::installing_host(root);
    owner != "any" && owner != host
}

fn dispatched(args: &[String]) -> u8 {
    let Some((verb, rest)) = args.split_first() else {
        eprintln!("ns: usage: ns <verb> [args…] — run ns help for this host's verbs");
        return 1;
    };
    let root = crate::installed::plugin::root().unwrap_or_default();
    let host = hosts::env_host();
    if is_foreign(verb, &root, &host) {
        print!("{}", hosts::ownership_refusal(&root, &host));
        return 2;
    }
    if let Some(line) = verbs::replaced::line(verb, rest) {
        eprintln!("{line}");
        return verbs::replaced::USAGE;
    }
    let task = task_root();
    let (ws, source) = match workspace(verb, &task) {
        Ok(found) => found,
        Err(code) => return code,
    };
    match verb.as_str() {
        "help" => {
            print_help(&host);
            return 0;
        }
        "bind" => {
            for (k, v) in [
                ("TASK_ROOT", task.display().to_string()),
                ("NIGHTSHIFT_WORKSPACE", ws.display().to_string()),
                ("NS", records_folder(&ws).display().to_string()),
                ("NIGHTSHIFT_PLUGIN_ROOT", root.display().to_string()),
                ("HOST", host.clone()),
                ("SOURCE", source.to_owned()),
            ] {
                println!("{k}\t{v}");
            }
            return 0;
        }
        _ => {}
    }
    select_shift(&ws);
    let Some(target) = verbs::find(verb) else {
        eprintln!("ns: {}", verbs::no_command(verb));
        return 1;
    };
    let args = with_defaults(verb, rest, &ws, &host);
    if WRITING.contains(&verb.as_str()) {
        println!("workspace {}", acted_on(&args, &ws).display());
        if let Some(code) = refuse_unwritable_state(verb, &args, &ws) {
            return code;
        }
    }
    target(&args)
}

/// The project a command acts on: the one its `--project` names, else the workspace it runs in.
fn acted_on(args: &[String], ws: &Path) -> PathBuf {
    args.iter()
        .take_while(|a| *a != "--")
        .position(|a| a == "--project")
        .and_then(|i| args.get(i + 1))
        .map_or_else(
            || ws.to_path_buf(),
            |p| std::path::absolute(p).unwrap_or_else(|_| PathBuf::from(p)),
        )
}

/// The refusal of a writing verb whose project keeps state a newer release wrote, or a marker
/// that cannot be read: nothing is written, and the state stays readable.
fn refuse_unwritable_state(verb: &str, args: &[String], ws: &Path) -> Option<u8> {
    use nightshift_domain::state_kind::{refuse_message, StateKind};
    if WRITES_ANY_STATE.contains(&verb) {
        return None;
    }
    let project = acted_on(args, ws);
    let kind = crate::project::state_dir::kind(&project);
    if !matches!(kind, StateKind::Future | StateKind::Malformed) {
        return None;
    }
    println!("refuse state-version {}", refuse_message(kind));
    println!(
        "explain state-version ns {verb} changes the records of {}, and this core writes only the state version it knows; reading them still works.",
        project.display()
    );
    Some(2)
}

/// The shift this conversation is on, as `NIGHTSHIFT_SHIFT`, when it can be told and none is named.
fn select_shift(ws: &Path) {
    if verbs::named_shift().is_some_and(|r| !r.is_empty()) {
        return;
    }
    let session = crate::host::hosts::bound_session();
    let Ok(site) = Site::open(ws, None) else {
        return;
    };
    let own = site.for_session(&session);
    // The project's only shift folder may be what one left behind when a pull filed it.
    let told = own.layout().named_shift.is_some();
    let shift = own
        .selected_shift()
        .filter(|s| told || !shifts::left_behind(&site, s));
    if let Some(shift) = shift {
        crate::system::env::set_var("NIGHTSHIFT_SHIFT", shift);
    }
}

/// The verb's arguments with the workspace as `--project`, and the host for the watchman, where
/// the caller named neither.
fn with_defaults(verb: &str, rest: &[String], ws: &Path, host: &str) -> Vec<String> {
    let before_end = || rest.iter().take_while(|a| *a != "--");
    let mut args: Vec<String> = Vec::new();
    if TAKE_PROJECT.contains(&verb) && !before_end().any(|a| a == "--project") {
        args.extend(["--project".to_owned(), ws.display().to_string()]);
    }
    if verb == "watchman" && !before_end().any(|a| a == "--host") {
        args.extend(["--host".to_owned(), host.to_owned()]);
    }
    args.extend(rest.iter().cloned());
    args
}
