//! Who stands behind a command or a hook: a person at a terminal, a host's own launch, or another agent.

use std::io::{self, IsTerminal as _};

use nightshift_domain::owner_request as domain;

use super::{set, CHAT_ENV};
use crate::host::hosts;
use crate::system::process;
use crate::system::process::Row;

/// The long form of the flag the hosts' CLIs answer one request and exit with.
const PRINT_FLAG: &str = "--print";

/// The programs that run a command line.
const SHELLS: [&str; 9] = [
    "sh",
    "bash",
    "zsh",
    "dash",
    "fish",
    "ksh",
    "pwsh",
    "powershell",
    "cmd",
];

/// The programs besides a shell that a script runs in, or is let go by. A person's terminal, its
/// sign-in or its multiplexer is none of them.
const SCRIPT_RUNNERS: [&str; 14] = [
    "python",
    "python3",
    "Python",
    "perl",
    "ruby",
    "script",
    "expect",
    "unbuffer",
    "nohup",
    "setsid",
    "env",
    "osascript",
    "socat",
    "ns",
];

/// The first processes of a system, which take in a program whose parent has gone.
const FIRST_PROCESSES: [&str; 3] = ["launchd", "systemd", "init"];

/// The programs `host`'s own CLI runs as.
fn programs(host: &str) -> Vec<String> {
    ["BIN", "BIN_ALIASES"]
        .iter()
        .filter_map(|f| hosts::field(host, f))
        .flat_map(|names| {
            names
                .split_whitespace()
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Every host's CLI, by the names its process may carry. A host's own name is not one unless its
/// CLI has it: an editor of that name runs a person's terminal as well as its agent.
pub(super) fn agents() -> Vec<String> {
    hosts::names().into_iter().flat_map(programs).collect()
}

/// This process's parents, nearest first; empty when the system cannot say.
pub(super) fn parents() -> Vec<Row> {
    let table = process::table().unwrap_or_default();
    process::parents(&table, crate::system::env::process_id())
        .into_iter()
        .cloned()
        .collect()
}

/// Whether `row` runs a shell, under its sign-in name or not.
fn is_shell(row: &Row) -> bool {
    SHELLS.contains(&row.name.trim_start_matches('-'))
}

/// Whether the program `above` ends at lost the one that started it: the last of them before the
/// system's first process is a shell or a script's runner, which a terminal or a host never is.
pub(super) fn cut_loose(above: &[Row]) -> bool {
    let last = above
        .iter()
        .take_while(|r| !FIRST_PROCESSES.contains(&r.name.as_str()))
        .last();
    last.is_none_or(|r| r.parent != 0 && (is_shell(r) || SCRIPT_RUNNERS.contains(&r.name.as_str())))
}

/// Whether the processes above this hook say that `host` started it: every shell between them is
/// the launch of `hook` itself and nothing more. A host whose process carries another name is not
/// found, and then the shells right above the hook say so.
pub(super) fn started_by_the_host(above: &[Row], host: &str, hook: &str) -> bool {
    // A table that cannot be read says nothing against it.
    if above.is_empty() {
        return true;
    }
    let launch = |row: &Row| {
        process::command_line(&row.pid.to_string())
            .is_none_or(|line| domain::launches_hook(&line, host, hook, cfg!(windows)))
    };
    let own = programs(host);
    if let Some(at) = above.iter().position(|r| own.contains(&r.name)) {
        return above[..at]
            .iter()
            .filter(|r| is_shell(r) || SCRIPT_RUNNERS.contains(&r.name.as_str()))
            .all(launch);
    }
    above.iter().take_while(|r| is_shell(r)).all(launch) && !cut_loose(above)
}

/// Whether the host process above this hook was started to answer one request and exit, or by
/// another agent. A host process that cannot be found says nothing.
pub(super) fn started_without_a_person(above: &[Row], host: &str) -> bool {
    let own = programs(host);
    let Some(at) = above.iter().position(|r| own.contains(&r.name)) else {
        return false;
    };
    let line = process::command_line(&above[at].pid.to_string()).unwrap_or_default();
    one_request(&line, &hosts::field(host, "ASK_ARGS").unwrap_or_default())
        || started_by_an_agent(&above[at..], &agents())
        || hosts::names()
            .into_iter()
            .any(|other| started_by_an_editors_agent(&above[at..], other, &programs(other)))
}

/// Whether the agent of the editor `other`, whose CLI runs as `cli`, stands above this hook. The
/// editor's own process stands above its person's terminal too, so its agent is told by the
/// variable it sets in the commands it runs.
fn started_by_an_editors_agent(above: &[Row], other: &str, cli: &[String]) -> bool {
    !cli.iter().any(|c| c == other)
        && above
            .iter()
            .skip(1)
            .any(|r| r.name.to_lowercase().starts_with(other))
        && marks_its_shells(other)
}

/// Whether this process carries a variable an agent of `host` sets in the commands it runs.
fn marks_its_shells(host: &str) -> bool {
    hosts::field(host, "AGENT_SHELL_ENV")
        .unwrap_or_default()
        .split_whitespace()
        .any(set)
}

/// Whether the command line `line` runs a CLI for one request, which `ask` shows how to make.
pub(super) fn one_request(line: &str, ask: &str) -> bool {
    let Some(flag) = ask.split_whitespace().next() else {
        return false;
    };
    line.split_whitespace()
        .skip(1)
        .any(|word| word == flag || word == PRINT_FLAG)
}

/// Whether an agent stands above the first of `chain` with another program between them: a host
/// that starts itself again through its own launcher is one agent.
pub(super) fn started_by_an_agent(chain: &[Row], agents: &[String]) -> bool {
    chain
        .iter()
        .skip_while(|r| agents.contains(&r.name))
        .any(|r| agents.contains(&r.name))
}

/// Whether the shell that `line` started reads its commands from a person: it was given neither a
/// command nor a script to run.
pub(super) fn interactive(line: &str) -> bool {
    let words: Vec<String> = line.split_whitespace().map(str::to_lowercase).collect();
    if words.iter().any(|w| w == "-noexit" || w == "/k") {
        return true;
    }
    let mut rest = words.iter().skip(1);
    while let Some(word) = rest.next() {
        if ["--rcfile", "--init-file"].contains(&word.as_str()) {
            rest.next();
            continue;
        }
        let short = word.strip_prefix('-').filter(|f| !f.starts_with('-'));
        let runs = short.is_some_and(|f| f.contains('c') || f == "file") || word == "/c";
        // A switch of the Windows shell is a slash and a letter or two; a longer word is a path.
        let switch = word.starts_with(['-', '+']) || (word.starts_with('/') && word.len() <= 3);
        if runs || !switch {
            return false;
        }
    }
    true
}

/// Whether this command was typed by a person in a terminal no agent runs in.
pub(super) fn typed_by_a_person() -> bool {
    let marked = hosts::names().into_iter().any(marks_its_shells);
    if marked || set(CHAT_ENV) || !io::stdin().is_terminal() {
        return false;
    }
    let (above, agents) = (parents(), agents());
    // A table that cannot be read proves nothing.
    let shell = above
        .first()
        .filter(|r| is_shell(r))
        .and_then(|r| process::command_line(&r.pid.to_string()).filter(|line| interactive(line)));
    shell.is_some() && !above.iter().any(|r| agents.contains(&r.name)) && !cut_loose(&above)
}
