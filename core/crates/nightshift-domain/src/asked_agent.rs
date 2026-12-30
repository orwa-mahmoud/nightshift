//! The commands that ask an agent to do one thing and end: `codex exec`, `claude -p`. An agent's
//! program that a person types in, serves another program or manages itself is none of them.

use crate::git_calls::without_input;
use crate::hardhat_heredoc::reduce_data_heredocs;
use crate::replaced::{commands, program_name, started};

/// The long form of the flag the hosts' CLIs answer one request and exit with.
pub const PRINT_FLAG: &str = "--print";
/// The flag most of them take a model by.
pub const MODEL_FLAG: &str = "--model";

/// The programs that run another one, named by what they run.
pub const RUNNERS: [&str; 8] = [
    "node", "python", "ruby", "deno", "bun", "java", "php", "perl",
];

/// The options whose value is the next word, across the hosts' CLIs. One that is not here is read
/// as a switch.
const VALUES: [&str; 24] = [
    "-C",
    "-c",
    "-i",
    "-o",
    "-p",
    "-s",
    "-a",
    "--add-dir",
    "--allowedTools",
    "--append-system-prompt",
    "--ask-for-approval",
    "--cd",
    "--config",
    "--effort",
    "--fallback-model",
    "--image",
    "--max-turns",
    "--mcp-config",
    "--mode",
    "--output-format",
    "--permission-mode",
    "--sandbox",
    "--settings",
    "--workspace",
];

/// A host's CLI, as its descriptor says it is called and asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cli {
    pub host: String,
    /// The names its program runs under.
    pub programs: Vec<String>,
    /// The words that each make it answer one request: verbs, or a flag the request may follow.
    pub asks: Vec<String>,
    /// The flag it takes a model by.
    pub model_flag: String,
}

/// One request to an agent, as its command says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub host: String,
    pub model: Option<String>,
    /// What it was asked, where the command holds the words.
    pub asked: Option<String>,
}

/// The line Codex prints at its end, above how many tokens the session used.
pub const TOKENS_USED: &str = "tokens used";

/// The figures of a JSON answer that make up what an agent used, as the hosts' CLIs name them.
const USED: [&str; 8] = [
    "input_tokens",
    "cache_creation_input_tokens",
    "cache_read_input_tokens",
    "output_tokens",
    "inputTokens",
    "cacheWriteTokens",
    "cacheReadTokens",
    "outputTokens",
];

/// The last JSON result an agent's CLI printed.
#[must_use]
pub fn last_result(text: &str) -> Option<serde_json::Value> {
    text.lines()
        .rev()
        .filter(|l| l.trim_start().starts_with('{'))
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .find(|v| v["type"] == "result" || !v["is_error"].is_null())
}

/// How many tokens an agent's CLI said it used, in what it printed: the last such figure.
#[must_use]
pub fn tokens_told(output: &str) -> Option<u64> {
    let mut told = None;
    let mut lines = output.lines().map(str::trim).peekable();
    while let Some(line) = lines.next() {
        if line == TOKENS_USED {
            let count = lines.peek().map(|next| next.replace(',', ""));
            told = count.and_then(|n| n.parse().ok()).or(told);
        } else if line.starts_with('{') && line.contains("\"usage\"") {
            let answer: serde_json::Value = serde_json::from_str(line).unwrap_or_default();
            let sum: u64 = USED
                .iter()
                .filter_map(|name| answer["usage"][*name].as_u64())
                .sum();
            told = Some(sum).filter(|sum| *sum > 0).or(told);
        }
    }
    told
}

/// Whether `name` is one of `known`, whatever version it ends in, as `python3.12` does.
#[must_use]
pub fn one_of(name: &str, known: &[&str]) -> bool {
    let name = name.to_lowercase();
    let plain = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    known.contains(&plain)
}

impl Cli {
    fn asks(&self, word: &str) -> bool {
        self.asks.iter().any(|ask| ask == word)
    }
}

/// Whether the words after a CLI's name make it answer one request, as each of `asks` does.
#[must_use]
pub fn one_request<'a>(words: impl IntoIterator<Item = &'a str>, asks: &[String]) -> bool {
    !asks.is_empty()
        && words
            .into_iter()
            .any(|word| word == PRINT_FLAG || asks.iter().any(|ask| ask == word))
}

/// The CLI the program `words` start is, and the words given to it. A script is seen through the
/// runtime that runs it.
fn cli<'a, 'w>(words: &'w [&'w str], known: &'a [Cli]) -> Option<(&'a Cli, &'w [&'w str])> {
    let named = |at: usize| {
        let name = program_name(words.get(at)?);
        let cli = known
            .iter()
            .find(|c| c.programs.iter().any(|p| p == name))?;
        Some((cli, &words[at + 1..]))
    };
    let first = program_name(words.first()?);
    named(0).or_else(|| one_of(first, &RUNNERS).then(|| named(1))?)
}

/// The value of the option at `at`, joined to it or in the next word.
fn value<'w>(rest: &[&'w str], at: usize, flag: &str) -> Option<&'w str> {
    if rest[at] == flag {
        return rest.get(at + 1).copied();
    }
    rest[at].strip_prefix(flag)?.strip_prefix('=')
}

/// The model the words after a CLI's name give it.
fn model(rest: &[&str], cli: &Cli) -> Option<String> {
    (0..rest.len())
        .find_map(|at| {
            value(rest, at, &cli.model_flag)
                .or_else(|| value(rest, at, MODEL_FLAG))
                .or_else(|| {
                    // Codex takes any setting by name.
                    value(rest, at, "-c")
                        .or_else(|| value(rest, at, "--config"))?
                        .strip_prefix("model=")
                })
        })
        .map(|name| name.trim_matches(['"', '\'']).to_owned())
        .filter(|name| !name.is_empty() && !name.starts_with(['-', '$']))
}

/// The runs of words that are neither an option nor an option's value.
fn plain_runs<'w>(rest: &[&'w str], cli: &Cli) -> Vec<Vec<&'w str>> {
    let mut runs = vec![Vec::new()];
    let mut at = 0;
    while let Some(word) = rest.get(at) {
        at += 1;
        if word.len() > 1 && word.starts_with('-') && !word.contains(char::is_whitespace) {
            let takes_one = !cli.asks(word)
                && (VALUES.contains(word) || *word == cli.model_flag || *word == MODEL_FLAG);
            at += usize::from(takes_one);
            runs.push(Vec::new());
        } else {
            runs.last_mut().expect("one run at least").push(*word);
        }
    }
    runs
}

/// The words `rest` ask of `cli`; `None` for a request that comes from a file or another program.
fn request(rest: &[&str], cli: &Cli, whole: bool) -> Option<String> {
    let after = rest.iter().position(|w| !w.starts_with('-') && cli.asks(w));
    let rest = after.map_or(rest, |at| &rest[at + 1..]);
    let runs = plain_runs(rest, cli);
    let said = if whole {
        // A quoted request is one word: the last of the plain ones.
        runs.concat().last().map(|w| (*w).to_owned())
    } else {
        runs.into_iter().max_by_key(Vec::len).map(|r| r.join(" "))
    };
    said.filter(|s| !s.trim().is_empty() && s != "-" && !s.starts_with('$'))
}

fn asked(words: &[&str], known: &[Cli], whole: bool) -> Option<Asked> {
    let (cli, rest) = cli(words, known)?;
    // A verb stands before anything it is asked: words that come first are another verb's.
    let verb = cli.asks.iter().all(|ask| !ask.starts_with('-'));
    let before = plain_runs(rest, cli).concat().first().copied();
    let printed = rest.contains(&PRINT_FLAG);
    let one = one_request(rest.iter().copied(), &cli.asks);
    (one && (!verb || printed || before.is_some_and(|word| cli.asks(word)))).then(|| Asked {
        host: cli.host.clone(),
        model: model(rest, cli),
        asked: request(rest, cli, whole),
    })
}

/// The request a process with the command line `line` answers. A command line does not mark where
/// a quoted word ends, so its request is the longest run of plain words.
#[must_use]
pub fn in_line(line: &str, known: &[Cli]) -> Option<Asked> {
    let words: Vec<&str> = line.split_whitespace().collect();
    asked(&words, known, false)
}

/// The requests the shell command `command` makes to an agent, in order. A name in quotes, in what
/// a heredoc writes or after `echo` is no request.
#[must_use]
pub fn in_command(command: &str, known: &[Cli]) -> Vec<Asked> {
    commands(&reduce_data_heredocs(command))
        .into_iter()
        .filter_map(|simple| {
            let words = without_input(simple.words);
            let at = started(&words)?;
            let words: Vec<&str> = words[at..].iter().map(String::as_str).collect();
            asked(&words, known, true)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known() -> Vec<Cli> {
        [
            ("claude", "claude", "-p", "--model"),
            ("codex", "codex", "exec e review", "-m"),
            ("cursor", "agent cursor-agent", "-p", "--model"),
        ]
        .map(|(host, programs, asks, model)| Cli {
            host: host.into(),
            programs: programs.split(' ').map(str::to_owned).collect(),
            asks: asks.split(' ').map(str::to_owned).collect(),
            model_flag: model.into(),
        })
        .to_vec()
    }

    fn told(one: &Asked) -> (&str, &str, &str) {
        (
            &one.host,
            one.model.as_deref().unwrap_or("?"),
            one.asked.as_deref().unwrap_or("?"),
        )
    }

    #[test]
    fn a_command_that_asks_an_agent_says_whom_on_what_model_and_what() {
        for (command, expected) in [
            (
                "codex exec -m gpt-5.6 'Is this safe?'",
                vec![("codex", "gpt-5.6", "Is this safe?")],
            ),
            (
                "cd app && nohup claude -p \"Read a.md\" --model=opus > out.txt 2>&1 &",
                vec![("claude", "opus", "Read a.md")],
            ),
            (
                "timeout 60 cursor-agent -p --trust --model grok-4 'Look at k7q2' | tail -1",
                vec![("cursor", "grok-4", "Look at k7q2")],
            ),
            (
                "codex -c model=\"o9\" exec - < q.md; claude --print --output-format json \"$(cat q.md)\"",
                vec![("codex", "o9", "?"), ("claude", "?", "?")],
            ),
            (
                "bash -c 'codex exec \"one\"' && codex exec two",
                vec![("codex", "?", "one"), ("codex", "?", "two")],
            ),
            ("claude -p < q.md", vec![("claude", "?", "?")]),
        ] {
            let found = in_command(command, &known());
            let found: Vec<_> = found.iter().map(told).collect();
            assert_eq!(found, expected, "{command}");
        }
    }

    #[test]
    fn a_command_that_only_names_an_agent_asks_none() {
        for command in [
            "echo \"codex exec x\"",
            "bash run.sh",
            "grep -rn 'claude -p' docs",
            "codex mcp list",
            "codex app-server",
            "codex mcp add exec -- npx x",
            "claude --version",
            "claude",
            "cat > a.sh <<'E'\ncodex exec x\nE",
            "ns start-agent --item k7q2 --host codex",
            "git commit -m 'codex exec'",
            "which codex claude",
        ] {
            assert_eq!(in_command(command, &known()), [], "{command}");
        }
    }

    #[test]
    fn an_answer_tells_its_tokens_only_when_its_program_does() {
        assert_eq!(tokens_told("Yes.\ntokens used\n37,705\n"), Some(37_705));
        assert_eq!(
            tokens_told("{\"result\":\"ok\",\"usage\":{\"input_tokens\":5,\"cache_read_input_tokens\":90,\"output_tokens\":7}}"),
            Some(102)
        );
        assert_eq!(tokens_told("tokens used\nmany"), None);
        assert_eq!(tokens_told("it used 40 tokens"), None);
    }

    #[test]
    fn a_process_says_what_it_was_asked_without_its_quotes() {
        for (line, expected) in [
            (
                "/opt/x/cursor-agent --use-system-ca /opt/x/index.js -p --trust --model grok-4 Look at the tide table",
                ("cursor", "grok-4", "Look at the tide table"),
            ),
            (
                "node /usr/local/bin/codex exec --skip-git-repo-check -m gpt-5 Is it safe to run codex exec twice?",
                ("codex", "gpt-5", "Is it safe to run codex exec twice?"),
            ),
            (
                "claude -p --output-format stream-json Read the notes",
                ("claude", "?", "Read the notes"),
            ),
        ] {
            let found = in_line(line, &known()).expect(line);
            assert_eq!(told(&found), expected, "{line}");
        }
        for line in [
            "claude --resume 1",
            "codex app-server",
            "node server.js -p 3000",
            "bash run.sh",
            "vim claude -p",
        ] {
            assert_eq!(in_line(line, &known()), None, "{line}");
        }
    }
}
