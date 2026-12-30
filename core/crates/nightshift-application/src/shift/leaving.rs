//! Who still works on a shift that was told to stop, and the command each of them waits for. A stop
//! is gentle: a running command finishes, nothing new starts, and then the agent ends.

use std::collections::BTreeMap;
use std::time::Duration;

use crate::crew::agents;
use crate::host::open_calls;
use crate::project::site::Site;
use crate::shift::fence::{self, Occupant};
use crate::shift::{control, lease, shift_end};
use crate::system::fs::OnDisk as _;
use crate::system::process::{tree, Row};
use crate::system::{clock, process};
use nightshift_domain::agent_line;
use nightshift_domain::observed;

/// A command an agent runs now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Running {
    /// The command, or the tool, as it is safe to show.
    pub what: String,
    /// When it began, in UNIX seconds.
    pub since: i64,
}

/// One that still works on a stopped shift.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Staying {
    /// The name of the agent's records; `None` for the Coordinator.
    pub agent: Option<String>,
    /// The host of the conversation a person opened, which only they can end; `None` for a worker
    /// Nightshift started itself.
    pub conversation: Option<String>,
    pub running: Option<Running>,
}

/// Everyone who still works on the shift `site` selects although it was told to stop; none for a
/// shift that goes on, and for one that nobody works on any more.
#[must_use]
pub fn staying(site: &Site) -> Vec<Staying> {
    if !fence::site_paused(site) {
        return Vec::new();
    }
    let coordinator = fence::occupant(site).map(|by| Staying {
        agent: None,
        conversation: match by {
            Occupant::Worker(_) => None,
            Occupant::Conversation { host, .. } | Occupant::Seen { host, .. } => Some(host),
        },
        running: running(site),
    });
    let shift = site.selected_shift().unwrap_or_default();
    let agents = started_agents(site, &shift).into_iter().map(|agent| {
        let running = running(&site.for_shift(&agent));
        Staying {
            agent: Some(agent),
            conversation: None,
            running,
        }
    });
    coordinator.into_iter().chain(agents).collect()
}

/// Whether an agent of the site's shift still works.
#[must_use]
pub fn agents_stay(site: &Site) -> bool {
    !started_agents(site, &site.selected_shift().unwrap_or_default()).is_empty()
}

/// The agents of `shift` whose own process still runs. A subagent leaves with its conversation.
fn started_agents(site: &Site, shift: &str) -> Vec<String> {
    if shift.is_empty() {
        return Vec::new();
    }
    agents::of(site, shift)
        .into_iter()
        .filter(|agent| agents::subagent(site, agent).is_none() && agents::running(site, agent))
        .collect()
}

/// The command that runs now for the shift or agent `site` selects. Its host's hooks tell each call;
/// where they told none, the processes below its own say it.
#[must_use]
pub fn running(site: &Site) -> Option<Running> {
    if let Some((what, since)) = open_calls::oldest(site) {
        // The hooks of a plugin up to 0.69.0 tell of a call without its words.
        let what = if what.is_empty() {
            seen_below(site).map_or_else(String::new, |seen| seen.what)
        } else {
            what
        };
        return Some(Running { what, since });
    }
    if tells_its_calls(site) {
        return None;
    }
    seen_below(site)
}

/// The command the process table shows below the worker of the shift or agent `site` selects.
fn seen_below(site: &Site) -> Option<Running> {
    let pid = worker_pid(site)?.parse().ok()?;
    command_below(pid, &process::table()?, &process::commands()?)
}

/// Whether a hook ever told of a call of the shift or agent `site` selects.
#[must_use]
pub fn tells_its_calls(site: &Site) -> bool {
    site.path("pulse").is_some_and(|pulse| pulse.holds_file())
}

/// The process of the worker of the site's shift or agent, one that clocked out and has not left yet
/// included.
fn worker_pid(site: &Site) -> Option<String> {
    lease::load(site)
        .map(|lease| lease.pid)
        .or_else(|| shift_end::still_leaving(site))
        .or_else(|| agents::worker_result(site, &site.selected_shift()?, "pid"))
        .filter(|pid| !pid.is_empty())
}

/// The shells an agent runs its commands with.
const SHELLS: [&str; 9] = [
    "sh",
    "bash",
    "zsh",
    "dash",
    "fish",
    "pwsh",
    "powershell.exe",
    "pwsh.exe",
    "cmd.exe",
];

/// How long after an agent the programs it starts for itself, such as a tool server, may begin. Its
/// first command comes later: a model has to answer before it.
const STARTS_WITH_AGENT: i64 = 5;

/// The command that has run the longest below `root`.
fn command_below(root: u32, table: &[Row], lines: &[(u32, String)]) -> Option<Running> {
    let (row, what) = commands_below(root, table, lines)
        .into_iter()
        .max_by_key(|(row, _)| row.age)?;
    Some(Running {
        what: observed::describe(&what),
        since: clock::epoch_now() - row.age.unwrap_or(0),
    })
}

/// The process and the start time of every command that runs below the agent's process `pid`.
#[must_use]
pub fn commands_of(pid: &str) -> Vec<(String, String)> {
    let all = pid
        .parse()
        .ok()
        .zip(process::table().zip(process::commands()));
    let Some((root, (table, lines))) = all else {
        return Vec::new();
    };
    commands_below(root, &table, &lines)
        .into_iter()
        .map(|(row, _)| {
            let pid = row.pid.to_string();
            let start = process::start_time(&pid);
            (pid, start)
        })
        .collect()
}

/// Every command that runs below `root`, with its words: a shell that was handed one, or, where the
/// shell became its command, the process that leads a group of its own.
fn commands_below<'a>(
    root: u32,
    table: &'a [Row],
    lines: &[(u32, String)],
) -> Vec<(&'a Row, String)> {
    let lines: BTreeMap<u32, &str> = lines.iter().map(|(pid, l)| (*pid, l.as_str())).collect();
    let line = |row: &Row| lines.get(&row.pid).copied().unwrap_or_default();
    let below = tree(table, &[root]);
    let agent = below.iter().find(|row| row.pid == root);
    let later = |row: &Row| {
        let began = agent.and_then(|agent| agent.age).zip(row.age);
        began.is_some_and(|(agent, age)| agent - age > STARTS_WITH_AGENT)
    };
    let own = |row: &Row| {
        let part = below
            .iter()
            .find(|up| up.pid == row.parent)
            .is_some_and(|up| part_of(program_of(line(row)), program_of(line(up))));
        row.group == Some(row.pid) && !part
    };
    let handed = |row: &Row| {
        let handed = given_to_shell(line(row))?;
        // A host may hand its shell a script of its own that reads the command elsewhere.
        let runs = below
            .iter()
            .find(|child| child.parent == row.pid)
            .map(|child| line(child))
            .filter(|child| !ended(child) && !handed.contains(program_of(child)));
        Some(runs.unwrap_or(handed))
    };
    below
        .iter()
        .filter(|row| row.pid != root && later(row))
        .filter_map(|row| {
            let what = handed(row).or_else(|| own(row).then(|| line(row)))?;
            Some((*row, what.to_owned()))
        })
        .collect()
}

/// Whether the process table gives the command line `line` of a process that has just ended.
fn ended(line: &str) -> bool {
    line.is_empty() || line.starts_with('(') || line.ends_with("<defunct>")
}

/// The name of the program the command line `line` runs.
fn program_of(line: &str) -> &str {
    let program = line.split_whitespace().next().unwrap_or_default();
    program.rsplit(['/', '\\']).next().unwrap_or_default()
}

/// Whether `name` is a part of the program `of` by its name, as `agent-host` is of `agent`.
fn part_of(name: &str, of: &str) -> bool {
    !of.is_empty()
        && name
            .strip_prefix(of)
            .is_some_and(|rest| rest.starts_with('-'))
}

/// What the command line `line` hands a shell to run; `None` for any other program.
fn given_to_shell(line: &str) -> Option<&str> {
    let (program, mut rest) = line.trim_start().split_once(char::is_whitespace)?;
    let name = program.rsplit(['/', '\\']).next()?.to_lowercase();
    if !SHELLS.contains(&name.trim_start_matches('-')) {
        return None;
    }
    loop {
        rest = rest.trim_start();
        let (option, after) = rest.split_once(char::is_whitespace)?;
        let lower = option.to_lowercase();
        if ["/c", "-command"].contains(&lower.as_str())
            || (lower.starts_with('-') && !lower.starts_with("--") && lower.ends_with('c'))
        {
            return Some(after.trim()).filter(|what| !what.is_empty());
        }
        if !lower.starts_with(['-', '/']) {
            return None;
        }
        rest = after;
    }
}

/// How `ns stop-shift` says that an agent leaves once its command and its turn end.
pub const STOPPING: &str = "stopping";

/// How often a wait for an agent to leave looks.
pub const LOOKS_EVERY: Duration = Duration::from_secs(1);

/// How long an agent whose command is over may take to end its turn, the same as `ns see-off`.
pub const TURN_ENDS_WITHIN: Duration = Duration::from_secs(120);

/// Tell the agent `agent` to stop, with `reason`, and end it now when nothing of it is cut off. One
/// whose hooks tell its calls gets the chance to end its turn. Answers as [`control::agent_stop`],
/// or [`STOPPING`] for one that stays until then.
///
/// # Errors
/// The recorded worker could not be shown to be the agent's.
pub fn tell(site: &Site, agent: &str, reason: &str) -> Result<String, String> {
    let one = site.for_shift(agent);
    control::order_agent(site, agent, reason)?;
    let leaves = agents::subagent(site, agent).is_none()
        && agents::running(site, agent)
        && (tells_its_calls(&one) || running(&one).is_some());
    if leaves {
        return Ok(STOPPING.to_owned());
    }
    control::agent_stop(site, agent, reason)
}

/// Wait until `agent` has left: its command finishes, then its turn ends, as `ns see-off` waits.
/// Ends it once that time has passed. `Err` when it is still at work after that.
///
/// # Errors
/// The agent did not leave.
pub fn wait_until_left(site: &Site, agent: &str) -> Result<(), String> {
    let mut idle_since = None;
    let mut ending = false;
    loop {
        if !agents::running(site, agent) {
            let _ = control::agent_close(site, agent);
            return Ok(());
        }
        let one = site.for_shift(agent);
        if running(&one).is_some() {
            idle_since = None;
        } else {
            let since = *idle_since.get_or_insert_with(clock::instant);
            if !tells_its_calls(&one) || clock::since(since) >= TURN_ENDS_WITHIN {
                ending = true;
                let _ = control::end_agent_now(site, agent, control::STOPPED_BY_OWNER);
            }
        }
        if !agents::running(site, agent) {
            let _ = control::agent_close(site, agent);
            return Ok(());
        }
        if ending {
            clock::sleep(LOOKS_EVERY);
            if !agents::running(site, agent) {
                let _ = control::agent_close(site, agent);
                return Ok(());
            }
            return Err(format!("{} did not leave", agent_line::words(agent)));
        }
        clock::sleep(LOOKS_EVERY);
    }
}

/// The command that sees the agents of a stopped shift off.
pub const VERB: &str = "see-off";

/// Start the process that waits for the commands of the site's stopped agents and then ends them.
pub fn see_off(site: &Site) {
    let shift = site
        .parent_shift()
        .or_else(|| site.selected_shift())
        .unwrap_or_default();
    let argv = crate::system::env::current_exe().map(|exe| {
        [
            exe.display().to_string(),
            VERB.to_owned(),
            site.workspace().display().to_string(),
            shift,
        ]
    });
    let started = argv.and_then(|argv| process::detach(site.workspace(), None, &argv, &[]));
    if let Err(e) = started {
        eprintln!("ns: nothing waits for the stopped agents to end: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(pid: u32, parent: u32, group: u32, age: i64) -> Row {
        Row {
            pid,
            parent,
            group: Some(group),
            cpu: None,
            memory: None,
            age: Some(age),
            name: String::new(),
        }
    }

    /// What runs below the process 5, a worker of 90 seconds whose agent is the process 6.
    fn runs(more: &[(Row, &str)]) -> Option<String> {
        let agent = [
            (row(5, 1, 5, 90), "/bin/sh -c agent; ns worker-done"),
            (row(6, 5, 5, 90), "/opt/bin/agent exec"),
            (row(7, 6, 7, 89), "/opt/tools/server --stdio"),
            (row(8, 6, 5, 88), "sh -c tool-server"),
            (row(11, 6, 5, 60), "node language-server"),
        ];
        let all: Vec<_> = agent.iter().chain(more).collect();
        let table: Vec<Row> = all.iter().map(|(row, _)| row.clone()).collect();
        let lines: Vec<_> = all.iter().map(|(r, l)| (r.pid, (*l).to_owned())).collect();
        let found = command_below(5, &table, &lines)?;
        let since = more[0].0.age.expect("an age");
        assert!((clock::epoch_now() - since - found.since).abs() <= 1);
        Some(found.what)
    }

    #[test]
    fn the_command_of_an_agent_without_hooks_is_told_from_the_programs_it_needs() {
        assert_eq!(runs(&[]), None);
        assert_eq!(runs(&[(row(9, 6, 9, 40), "/opt/bin/agent-host")]), None);
        let deploy = "./deploy.sh staging";
        for held in [
            // A shell that stays, one that became its command, and one with a script of the host's.
            &[
                (row(9, 6, 9, 40), "/bin/zsh -lc ./deploy.sh staging"),
                (row(10, 9, 9, 40), deploy),
            ][..],
            &[(row(9, 6, 9, 40), deploy)],
            &[
                (row(9, 6, 9, 40), "/bin/zsh -lc ./deploy.sh staging"),
                (row(10, 9, 9, 0), "(sleep)"),
            ],
            &[
                (row(9, 6, 9, 40), "/bin/zsh -c read -r line <&5; eval $line"),
                (row(10, 9, 9, 39), deploy),
            ],
        ] {
            assert_eq!(runs(held).as_deref(), Some(deploy));
        }
    }

    #[test]
    fn a_shell_is_asked_for_its_command_whatever_its_options() {
        for (line, what) in [
            ("bash -l -c make test", Some("make test")),
            ("cmd.exe /d /s /c npm test", Some("npm test")),
            ("pwsh -NoProfile -Command Get-Date", Some("Get-Date")),
            ("bash script.sh -c", None),
            ("-zsh", None),
            ("node server.js -c x", None),
        ] {
            assert_eq!(given_to_shell(line), what, "{line}");
        }
    }
}
