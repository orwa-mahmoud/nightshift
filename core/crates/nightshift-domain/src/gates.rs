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

/// `text` without its comments.
pub(crate) fn uncommented(text: &str) -> String {
    let mut rest = text.to_owned();
    while let Some((before, after)) = rest.split_once("<!--") {
        let after = after.split_once("-->").map_or("", |(_, after)| after);
        rest = format!("{before}{after}");
    }
    rest
}

/// Whether two lists have the same `## Gates` block, whatever comments and blank lines stand in it.
#[must_use]
pub fn same_block(one: &str, other: &str) -> bool {
    let said = |text: &str| -> Vec<String> {
        uncommented(&crate::punch::gates_block(text))
            .lines()
            .map(|line| line.trim_end().to_owned())
            .filter(|line| !line.is_empty())
            .collect()
    };
    said(one) == said(other)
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

/// Shells whose `-c` script is a command of its own.
const SHELLS: [&str; 8] = [
    "bash",
    "sh",
    "dash",
    "zsh",
    "ksh",
    "ash",
    "pwsh",
    "powershell",
];

/// How deep a shell inside a shell is read.
const NEST: usize = 4;

/// The commands an item's own Verify line asks for.
#[must_use]
pub fn of_item(body: &[String]) -> Vec<String> {
    crate::plan_edit::parts(body)
        .verify
        .map_or_default(|verify| crate::morning_read::named_commands(&verify))
}

/// Every check the punch list asks for: the plan's gates, and each item's own.
#[must_use]
pub fn asked(punch: &str) -> Vec<String> {
    let mut all = gate_commands(punch);
    for item in crate::shift_records::items(Some(punch)) {
        for command in of_item(&item.body) {
            if !all.contains(&command) {
                all.push(command);
            }
        }
    }
    all.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
    all.dedup();
    all
}

/// The checks asked of the item `label`: the plan's gates, and the commands its own Verify line
/// names.
#[must_use]
pub fn asked_for(punch: &str, label: &str) -> Vec<String> {
    let mut asked = gate_commands(punch);
    let Some(id) = crate::punch::items(punch)
        .into_iter()
        .find(|item| item.label == label)
        .map(|item| item.id)
    else {
        return asked;
    };
    if let Some(item) = crate::shift_records::items(Some(punch))
        .into_iter()
        .find(|item| item.id == id)
    {
        for command in of_item(&item.body) {
            if !asked.contains(&command) {
                asked.push(command);
            }
        }
    }
    asked
}

/// Whether the command line `command` runs `gate`. A gate of one word has to be the program that is
/// started: `pip install pytest` runs no `pytest`. A gate of several words has to be the command
/// that is started, not a name written inside another command's text.
#[must_use]
pub fn runs(command: &str, gate: &str) -> bool {
    runs_at(command, gate, 0)
}

/// Whether a recorded command ran `gate`. `shown` is what the event kept; `recorded` is whether
/// the event named the gate among those it ran. A reader has only the first line, so the gates that
/// were recorded still count when that line was cut short, unless the line gives an interpreter a
/// script, which can name a check it never started.
#[must_use]
pub fn ran(shown: &str, recorded: bool, gate: &str) -> bool {
    if runs(shown, gate) {
        return true;
    }
    recorded && incomplete(shown) && !gives_a_script(shown)
}

fn runs_at(command: &str, gate: &str, depth: usize) -> bool {
    let typed = crate::hardhat_powershell::without_here_strings(
        &crate::hardhat_heredoc::reduce_heredocs_read_as_data(command),
    );
    let (parts, steps) = (segments(&typed), segments(gate));
    // A gate may be several commands, such as `cd app && npm test`: they run one after another.
    if steps.len() > 1 {
        let run = |some: &[String]| {
            let mut each = some.iter().zip(&steps);
            each.all(|(part, step)| invokes(part, step, depth))
        };
        return parts.windows(steps.len()).any(run)
            || depth < NEST
                && parts
                    .iter()
                    .filter_map(|part| nested_script(part))
                    .any(|script| runs_at(&script, gate, depth + 1));
    }
    parts.iter().any(|part| invokes(part, gate, depth))
}

/// Whether what is kept of a command to show is cut short: more lines, or a line clipped.
fn incomplete(shown: &str) -> bool {
    shown.ends_with('…') || shown.ends_with(" lines)")
}

/// Whether `shown` gives an interpreter a script of its own. The script can name a check the command
/// never ran.
fn gives_a_script(shown: &str) -> bool {
    let line = shown
        .split(" (+")
        .next()
        .unwrap_or(shown)
        .trim_end_matches('…')
        .trim();
    segments(line).iter().any(|part| is_given_a_script(part))
}

fn is_given_a_script(part: &str) -> bool {
    let Some(words) = crate::hardhat_text::split_tokens(part) else {
        return part.contains("<<")
            && crate::hardhat_lex::INTERPRETERS
                .iter()
                .any(|name| part.contains(name));
    };
    words.iter().enumerate().any(|(at, word)| {
        let program = word
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(word)
            .to_ascii_lowercase();
        crate::hardhat_lex::INTERPRETERS.contains(&program.as_str())
            && words[at + 1..]
                .iter()
                .any(|flag| flag == "-c" || flag == "-e" || flag.contains("<<"))
    })
}

/// The command segments of `command`, split outside quotes.
fn segments(command: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    for c in command.chars() {
        if let Some(q) = quote {
            cur.push(c);
            if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '\'' | '"' => {
                quote = Some(c);
                cur.push(c);
            }
            '\n' | ';' | '&' | '|' | '(' | ')' => {
                if !cur.trim().is_empty() {
                    out.push(cur.trim().to_owned());
                }
                cur.clear();
            }
            _ => cur.push(c),
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur.trim().to_owned());
    }
    out
}

/// Whether the one command `part` starts `gate`.
fn invokes(part: &str, gate: &str, depth: usize) -> bool {
    if gate.contains(char::is_whitespace) {
        if starts_phrase(part, gate) {
            return true;
        }
    } else if starts(part, gate) {
        return true;
    }
    depth < NEST && nested_script(part).is_some_and(|script| runs_at(&script, gate, depth + 1))
}

/// Whether the remainder of `part`, once past a prefix that still names the command, is `gate`.
fn starts_phrase(part: &str, gate: &str) -> bool {
    let mut rest = part.trim();
    let (mut next, mut wrapped) = (true, false);
    while let Some(word) = rest.split_whitespace().next() {
        if next && rest_starts_with(rest, gate) {
            return true;
        }
        let program = word.rsplit(['/', '\\']).next().unwrap_or(word);
        let after = rest[word.len()..].trim_start();
        let own = word.starts_with('-') || word.starts_with(|c: char| c.is_ascii_digit());
        if wrapped && own {
            rest = after;
            continue;
        }
        wrapped = next && WRAPPERS.contains(&program);
        next =
            wrapped || word.contains('=') || RUNNERS.contains(&word) || RUNNERS.contains(&program);
        rest = after;
        if rest.is_empty() {
            return false;
        }
    }
    false
}

fn rest_starts_with(part: &str, gate: &str) -> bool {
    part == gate
        || part
            .strip_prefix(gate)
            .is_some_and(|rest| rest.starts_with(|c: char| c.is_whitespace()))
}

/// The script a shell `-c` or `eval` runs, when `part` is one.
fn nested_script(part: &str) -> Option<String> {
    let words = crate::hardhat_text::split_tokens(part)?;
    for (at, word) in words.iter().enumerate() {
        let program = word
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(word)
            .to_ascii_lowercase();
        if program == "eval" {
            return words.get(at + 1).cloned();
        }
        if !SHELLS.contains(&program.as_str()) {
            continue;
        }
        let flag = words.iter().enumerate().skip(at + 1).find(|(_, flag)| {
            *flag == "-c"
                || flag.eq_ignore_ascii_case("-command")
                || (flag.starts_with('-')
                    && !flag.starts_with("--")
                    && flag.contains('c')
                    && flag.len() <= 4)
        });
        if let Some((flag, _)) = flag {
            return words.get(flag + 1).cloned();
        }
    }
    None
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

/// What the line of a plan that leaves its commands to an entry of the gates catalog opens with.
const OF_ENTRY: &str = "- Run the checks this project has of the gates catalog's entry `";

/// `plan` with the checks of the gates catalog's entry `key`, whose text is `entry`, where its gates
/// say that none are configured: the entry's item gate when it is commands alone, else a line that
/// names the entry, whose words say which commands fit the project. `None` when the plan has gates of
/// its own, or the entry has none.
#[must_use]
pub fn filled(plan: &str, key: &str, entry: &str) -> Option<String> {
    let gate: Vec<&str> = entry
        .lines()
        .skip_while(|l| l.trim_end() != "## Item gate")
        .skip(1)
        .take_while(|l| !l.starts_with("## "))
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    if gate.is_empty() || gate == ["\u{2014}"] {
        return None;
    }
    let line = format!("- Item gate: {}", gate.join(" "));
    let commands = crate::morning_read::only_commands(&line).is_some_and(|c| !c.is_empty());
    let line = if commands {
        line
    } else {
        format!("{OF_ENTRY}{key}`.")
    };
    let block = crate::punch::gates_block(plan);
    let mut lines: Vec<&str> = block.split_terminator('\n').collect();
    let none = lines
        .iter()
        .position(|l| l.trim() == crate::plan_edit::NO_GATES);
    let Some(none) = none else {
        return crate::own_parts::gates_of(plan)
            .is_empty()
            .then(|| crate::plan_edit::section(plan, crate::plan_edit::GATES, &line).ok())?;
    };
    lines[none] = &line;
    Some(plan.replacen(&block, &(lines.join("\n") + "\n"), 1))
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
        assert!(runs("uv run cargo test", "cargo test"));
        assert!(runs("bash -c 'npm run lint'", "npm run lint"));
        assert!(runs(
            "source env.sh && cd app && npm test -- --run",
            "cd app && npm test"
        ));
        assert!(!runs("cd app && npm run lint", "cd app && npm test"));
        for other in [
            "echo npm run lint",
            "python3 -c \"open('r.md','w').write('npm run lint')\"",
            "python3 - <<'E'\nprint('npm run lint')\nE",
            "cat > receipt.md <<'E'\nnpm run lint\nE",
        ] {
            assert!(!runs(other, "npm run lint"), "{other}");
        }
        assert!(ran("cd app (+2 lines)", true, "npm test"));
        assert!(!ran("python3 - <<'EOF' (+14 lines)", true, "nvm use"));
        assert!(!ran("echo npm test", true, "npm test"));
    }

    #[test]
    fn an_item_asks_for_the_commands_its_verify_line_names() {
        let punch = "## Gates\n\n- `npm test`\n\n## Items\n\n- [ ] **1. Lint it.** <!-- id: l1nt -->\n  - Verify: from `app/` run `npm run lint`.\n";
        assert_eq!(
            of_item(&["  - Verify: from `app/` run `npm run lint`.".to_owned()]),
            ["npm run lint"]
        );
        assert_eq!(asked(punch), ["npm run lint", "npm test"]);
        assert_eq!(
            asked_for(punch, "1. Lint it."),
            ["npm test", "npm run lint"]
        );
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

    #[test]
    fn a_plan_without_gates_takes_an_entrys_commands_and_never_guesses_them_from_words() {
        let plan = "# P\n\n## Gates\n\n<!-- About. -->\n\n_None configured._\n\n## Items\n";
        let rust = "# Rust\n\n## Item gate\n\n`cargo clippy` + `cargo test`\n\n## Notes\n\nx\n";
        let with = filled(plan, "languages/rust", rust).expect("it has none");
        assert_eq!(gate_commands(&with), ["cargo clippy", "cargo test"]);
        assert_eq!(
            filled(&with, "languages/go", rust),
            None,
            "its own gates stay"
        );

        let script = "# JS\n\n## Item gate\n\nThe project's own scripts:\n`npm run lint` or `pnpm run lint`.\n";
        let named = filled(plan, "languages/javascript", script).expect("it has none");
        assert_eq!(gate_commands(&named), Vec::<String>::new());
        assert!(named.contains("entry `languages/javascript`"));

        let none = "# None\n\n## Item gate\n\n\u{2014}\n";
        assert_eq!(filled(plan, "none", none), None);
    }
}
