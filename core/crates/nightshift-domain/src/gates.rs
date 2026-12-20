//! The commands of the punch list's `## Gates` block, each shared by the whole shift or one
//! repository's own: a line `- <repository>: ` with its commands in backticks, where the name is
//! one of the workspace's repositories. Any other line is shared, as in a project with one.

use crate::morning_read::gate_commands;

/// One gate command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gate {
    /// The repository it checks; `None` for a gate of the whole shift.
    pub repository: Option<String>,
    pub command: String,
}

/// The repositories a line of the block speaks of, when it names only known ones, and the rest.
fn named<'a>(line: &'a str, known: &[&str]) -> Option<(Vec<String>, &'a str)> {
    let (names, rest) = line.trim_start().strip_prefix("- ")?.split_once(':')?;
    let names: Vec<String> = names
        .split(',')
        .map(|n| n.trim().trim_matches(['`', '*']).to_owned())
        .collect();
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

#[cfg(test)]
mod tests {
    use super::*;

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
    }
}
