//! The hosts' CLIs, by the names their processes carry, and who asked one of them for one thing.

use std::sync::LazyLock;

use nightshift_domain::asked_agent::{self, Cli, MODEL_FLAG};
pub use nightshift_domain::asked_agent::{one_of, one_request, Asked, RUNNERS};

use super::hosts;

/// Every registered host's CLI, in the hosts' order.
static CLIS: LazyLock<Vec<Cli>> =
    LazyLock::new(|| hosts::names().into_iter().map(described).collect());

/// The applications of each host, by the names a person sees them under.
static APPLICATIONS: LazyLock<Vec<(&'static str, Vec<String>)>> = LazyLock::new(|| {
    let of = |host: &'static str| {
        let named = hosts::field(host, "APPLICATIONS").unwrap_or_default();
        (host, named.split_whitespace().map(str::to_owned).collect())
    };
    hosts::names().into_iter().map(of).collect()
});

fn described(host: &str) -> Cli {
    let of = |name: &str| hosts::field(host, name).unwrap_or_default();
    let words = |text: String| {
        text.split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let mut asks: Vec<String> = words(of("ASK_ARGS")).into_iter().take(1).collect();
    asks.extend(words(of("ASK_ALIASES")));
    Cli {
        host: host.to_owned(),
        programs: [of("BIN"), of("BIN_ALIASES")]
            .into_iter()
            .flat_map(words)
            .collect(),
        asks,
        model_flag: Some(of("MODEL_FLAG"))
            .filter(|flag| !flag.is_empty())
            .unwrap_or_else(|| MODEL_FLAG.to_owned()),
    }
}

/// The CLI of `host`.
#[must_use]
pub fn cli(host: &str) -> Option<&'static Cli> {
    CLIS.iter().find(|cli| cli.host == host)
}

/// Every host's CLI, by the names its process may carry. A host's own name is not one unless its
/// CLI has it: an editor of that name runs a person's terminal as well as its agent.
pub fn programs() -> impl Iterator<Item = &'static str> {
    CLIS.iter()
        .flat_map(|cli| cli.programs.iter().map(String::as_str))
}

/// The host whose CLI runs under the name `program`.
#[must_use]
pub fn host_of(program: &str) -> Option<&'static str> {
    CLIS.iter()
        .find(|cli| cli.programs.iter().any(|known| known == program))
        .map(|cli| cli.host.as_str())
}

/// The host one of whose applications is called `name`.
#[must_use]
pub fn host_of_application(name: &str) -> Option<&'static str> {
    APPLICATIONS
        .iter()
        .find(|(_, known)| known.iter().any(|known| known == name))
        .map(|(host, _)| *host)
}

/// Whether a program or an application called `name` works for an agent: a host's CLI, or the
/// editor the host is.
#[must_use]
pub fn is_agents(name: &str) -> bool {
    let name = name.to_lowercase();
    programs().any(|program| program == name) || hosts::known(&name)
}

/// The request a process with the command line `line` answers, when it is an agent's.
#[must_use]
pub fn in_line(line: &str) -> Option<Asked> {
    asked_agent::in_line(line, &CLIS)
}

/// The requests the shell command `command` makes to agents, in order.
#[must_use]
pub fn in_command(command: &str) -> Vec<Asked> {
    asked_agent::in_command(command, &CLIS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_registered_host_is_known_by_the_command_that_asks_it() {
        for (command, host) in [
            ("claude -p hi", "claude"),
            ("codex exec hi", "codex"),
            ("codex review --base main", "codex"),
            ("cursor-agent -p --trust hi", "cursor"),
            ("agy -p hi", "antigravity"),
        ] {
            let found = in_command(command);
            assert_eq!(found.len(), 1, "{command}");
            assert_eq!(found[0].host, host, "{command}");
        }
    }

    #[test]
    fn an_editor_is_an_agents_and_no_cli() {
        assert!(is_agents("Cursor"));
        assert!(programs().all(|program| program != "cursor"));
    }
}
