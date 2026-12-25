//! The commands of the punch list's `## Gates` block, each shared by the whole shift or one
//! repository's own: a line `- <repository>: ` with its commands in backticks, where the name is
//! one of the workspace's repositories. Any other line is shared, as in a project with one, and a
//! line that seems to name a repository and names none is wrong in a workspace.

use crate::morning_read::gate_commands;
use crate::repositories::{is_name, name_for};

/// One gate command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gate {
    /// The repository it checks; `None` for a gate of the whole shift.
    pub repository: Option<String>,
    pub command: String,
}

/// What a line of the block says before its colon, as names, and the rest.
fn labelled(line: &str) -> Option<(Vec<String>, &str)> {
    let (names, rest) = line.trim_start().strip_prefix("- ")?.split_once(':')?;
    if names.matches('`').count() % 2 == 1 {
        // The colon is inside a command.
        return None;
    }
    let names = names
        .split(',')
        .map(|n| n.trim().trim_matches(['`', '*']).to_owned())
        .collect();
    Some((names, rest))
}

/// The repositories a line of the block speaks of, when it names only known ones, and the rest.
fn named<'a>(line: &'a str, known: &[&str]) -> Option<(Vec<String>, &'a str)> {
    let (names, rest) = labelled(line)?;
    names
        .iter()
        .all(|n| known.contains(&n.as_str()))
        .then_some((names, rest))
}

/// The gates of `punch`, where `known` are the names of the workspace's repositories.
#[must_use]
pub fn of(punch: &str, known: &[&str]) -> Vec<Gate> {
    let block = crate::punch::gates_block(punch);
    let mut own = Vec::new();
    let mut shared = String::new();
    for line in block.lines() {
        if let Some((names, rest)) = named(line, known) {
            for command in rest.split('`').skip(1).step_by(2).map(str::trim) {
                own.extend(
                    names
                        .iter()
                        .filter(|_| !command.is_empty())
                        .map(|name| Gate {
                            repository: Some(name.clone()),
                            command: command.to_owned(),
                        }),
                );
            }
        } else {
            shared.push_str(line);
            shared.push('\n');
        }
    }
    let mut all: Vec<Gate> = gate_commands(&shared)
        .into_iter()
        .map(|command| Gate {
            repository: None,
            command,
        })
        .collect();
    all.extend(own);
    all
}

/// The words after which a command still names the program it starts.
const RUNNERS: [&str; 9] = [
    "run", "exec", "-m", "npx", "bunx", "pnpm", "yarn", "time", "env",
];

/// Programs that start the command after them, once past their own options and numbers:
/// `timeout -k 5 60 pytest`.
const WRAPPERS: [&str; 6] = ["timeout", "gtimeout", "nice", "nohup", "sudo", "caffeinate"];

/// Whether the command line `command` runs `gate`. A gate of one word has to be the program that is
/// started: `pip install pytest` runs no `pytest`.
#[must_use]
pub fn runs(command: &str, gate: &str) -> bool {
    if gate.contains(char::is_whitespace) {
        return command.contains(gate);
    }
    command
        .split(['\n', ';', '&', '|', '(', ')'])
        .any(|part| starts(part, gate))
}

/// Whether the one command `part` starts the program `gate`.
fn starts(part: &str, gate: &str) -> bool {
    // Whether the next word names the program that is started, and whether a wrapper is why.
    let (mut next, mut wrapped) = (true, false);
    for word in part.split_whitespace() {
        let program = word.rsplit('/').next().unwrap_or(word);
        if program == gate {
            return next;
        }
        let own = word.starts_with('-') || word.starts_with(|c: char| c.is_ascii_digit());
        if wrapped && own {
            continue;
        }
        wrapped = next && WRAPPERS.contains(&program);
        next = wrapped || word.contains('=') || RUNNERS.contains(&word);
    }
    false
}

fn depth(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// The lines of `punch`'s gates that seem to be one repository's and are not read as such, each
/// with the name it gives and what is wrong with it. `known` are the names of the workspace's
/// repositories; a project with one has none, and every line of it is shared.
#[must_use]
pub fn wrong(punch: &str, known: &[&str]) -> Vec<String> {
    if known.is_empty() {
        return Vec::new();
    }
    let block = crate::punch::gates_block(punch);
    let lines: Vec<&str> = block.lines().filter(|l| !l.trim().is_empty()).collect();
    // A label of several words, such as `Item gate`, is no repository's, unless it is a folder's
    // name that became one.
    let alike = |name: &str| {
        let plain = name_for(name);
        known.iter().any(|k| k.eq_ignore_ascii_case(&plain))
    };
    let mut out = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        let Some((names, rest)) = labelled(line) else {
            continue;
        };
        let own = rest.contains('`');
        let under = lines
            .get(at + 1)
            .is_some_and(|next| depth(next) > depth(line) && next.contains('`'));
        let unknown = names
            .iter()
            .find(|n| !known.contains(&n.as_str()) && (is_name(n) || alike(n)));
        match unknown {
            Some(name) if own || under => out.push(format!(
                "{name} is not one of the workspace's repositories: {}",
                known.join(", ")
            )),
            None if !own && named(line, known).is_some() => out.push(format!(
                "{} has no command in backticks on its own line",
                names.join(", ")
            )),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gate_of_one_word_or_in_a_fenced_block_is_a_command() {
        let punch = "## Gates\n\n- `pytest`\n- Item gate: `ruff` + `mypy`\n- Never touch `main.py`.\n\n```bash\n# all of it\nmake\npnpm test\n```\n\n## Items\n";
        let found: Vec<String> = of(punch, &[]).into_iter().map(|g| g.command).collect();
        assert_eq!(found, ["make", "mypy", "pnpm test", "pytest", "ruff"]);
    }

    #[test]
    fn a_gate_in_a_table_is_a_command() {
        let punch = "## Gates\n\n| Check | Command |\n| --- | --- |\n| Unit tests | `pytest` |\n| Errors | `make lint \\| tee out` |\n| `api` | `cargo test` |\n\n## Items\n";
        let found: Vec<String> = of(punch, &[]).into_iter().map(|g| g.command).collect();
        assert_eq!(found, ["cargo test", "make lint | tee out", "pytest"]);
    }

    #[test]
    fn a_gate_of_one_word_ran_when_its_program_was_started() {
        for ran in [
            "pytest",
            "cd api && uv run pytest -q",
            "CI=1 .venv/bin/pytest",
            "timeout 60 pytest",
            "CI=1 timeout -k 5 10m uv run pytest",
        ] {
            assert!(runs(ran, "pytest"), "{ran}");
        }
        for other in [
            "pip install pytest",
            "cat pytest.ini",
            "echo pytest",
            "timeout 60 pip install pytest",
        ] {
            assert!(!runs(other, "pytest"), "{other}");
        }
        assert!(runs("cd api && cargo test -p ns", "cargo test"));
    }

    #[test]
    fn a_repository_has_gates_of_its_own_beside_the_shared_ones() {
        let punch = "## Gates\n\n- Item gate: `bats -r tests`\n- api: `cargo test`, `cargo fmt --check`\n- web, `docs`: `npm test`\n- shop: `make all`\n\n## Items\n";
        let found: Vec<(String, String)> = of(punch, &["api", "web", "docs"])
            .into_iter()
            .map(|g| (g.repository.unwrap_or_default(), g.command))
            .collect();
        let expected = [
            ("", "bats -r tests"),
            ("", "make all"),
            ("api", "cargo test"),
            ("api", "cargo fmt --check"),
            ("web", "npm test"),
            ("docs", "npm test"),
        ]
        .map(|(a, b)| (a.to_owned(), b.to_owned()));
        assert_eq!(found, expected);
        // A project with one repository reads every line as it always did.
        let alone = of(punch, &[]);
        assert!(alone.iter().all(|g| g.repository.is_none()));
        assert_eq!(alone.len(), 5);
        assert_eq!(wrong(punch, &[]), Vec::<String>::new());
    }

    #[test]
    fn a_line_that_names_a_repository_wrongly_is_named() {
        let known = ["api", "web-app"];
        let said = |gates: &str| wrong(&format!("## Gates\n\n{gates}\n## Items\n"), &known);
        for (gates, name) in [
            ("- shop: `make all`\n", "shop is not one of"),
            ("- api, shop: `make all`\n", "shop is not one of"),
            ("- API: `cargo test`\n", "API is not one of"),
            ("- web app: `npm test`\n", "web app is not one of"),
            ("- api:\n  - `cargo test`\n", "api has no command"),
            ("- shop:\n  - `make all`\n", "shop is not one of"),
        ] {
            let found = said(gates);
            assert!(
                matches!(found.as_slice(), [one] if one.starts_with(name)),
                "{gates}: {found:?}"
            );
        }
        let right = "Run them all: `x` too.\n- **Item gate:** `npm test`\n- `make: all`\n- api, web-app: `x y`\n- Note: nothing to run\n";
        assert!(said(right).is_empty(), "{:?}", said(right));
    }
}
