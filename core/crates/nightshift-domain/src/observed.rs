//! The commands an agent really ran for an item, as the host reported each one: what it was, where,
//! how it ended. An observation keeps a description that is safe to share and a short result,
//! never the output. Comparable attempts are grouped, and a page beside the receipt shows the groups.
//!
//! Nightshift records what it saw. A command that ended well does not prove a suite passed, and a
//! result that was not reported is unknown, never a pass.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value};

use crate::events::{Event, Kind};
use crate::hardhat_text::only_reads;
use crate::shift_choices::RAN_GATES;

/// The longest description and result kept, in characters.
const SHOWN_MAX: usize = 160;
const RESULT_MAX: usize = 120;
/// What stands where a value was left out.
const LEFT_OUT: &str = "…";

/// What a command event names a look around by.
const LOOKS: &str = "looks";

/// The page beside a receipt that lists what ran for its item, and its title.
pub const PAGE: &str = "commands.md";
const TITLE: &str = "# What ran";

/// Where a receipt links that page. An earlier version wrote the whole list there, under a heading.
pub const OPEN: &str = "<!-- commands -->";
pub const CLOSE: &str = "<!-- /commands -->";
pub const HEADING: &str = "## What ran";

/// Programs whose arguments are credentials or prompts for them: only the program is shown.
const CREDENTIAL_PROGRAMS: [&str; 12] = [
    "security",
    "pass",
    "op",
    "keyring",
    "gpg",
    "ssh-add",
    "ssh-keygen",
    "openssl",
    "htpasswd",
    "vault",
    "aws-vault",
    "sops",
];
/// Subcommands that take or print credentials, as `program subcommand`.
const CREDENTIAL_SUBCOMMANDS: [&str; 10] = [
    "gh auth",
    "docker login",
    "npm login",
    "npm token",
    "npm adduser",
    "aws configure",
    "gcloud auth",
    "az login",
    "git credential",
    "heroku auth",
];

static ASSIGNMENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\b([A-Za-z_][A-Za-z0-9_]*)=("[^"]*"|'[^']*'|[^\s;&|]+)"#).expect("compiles")
});
static SECRET_FLAG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)(--?[a-z0-9-]*(?:token|password|passwd|secret|api-?key|apikey|auth|credential|bearer|key)[a-z0-9-]*)(=|\s+)("[^"]*"|'[^']*'|[^\s;&|]+)"#)
        .expect("compiles")
});
static HEADER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)((?:authorization|x-api-key|x-auth-token|cookie|proxy-authorization)\s*:\s*)[^"'\n]+"#)
        .expect("compiles")
});
static USER_FLAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(\s-u\s+|\s--user(?:=|\s+))\S+").expect("compiles"));
static URL_USER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"([a-z][a-z0-9+.-]*://)[^/\s@]+@").expect("compiles"));
static TOKEN_SHAPE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\b(?:sk-[A-Za-z0-9_-]{16,}|gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|xox[abprs]-[A-Za-z0-9-]{10,}|AKIA[0-9A-Z]{16}|eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}|[A-Fa-f0-9]{40,}|[A-Za-z0-9+/_-]{48,}={0,2})",
    )
    .expect("compiles")
});
/// The colour and cursor codes a terminal program writes into its output.
static TERMINAL_CODES: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\x1b\[[0-9;?]*[A-Za-z]").expect("compiles"));
static EXIT_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^Exit code:? (-?[0-9]+)\b").expect("compiles"));

/// How a command ended, as far as the host said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Passed,
    Failed,
    /// It was stopped before it ended: interrupted, or timed out.
    Stopped,
    /// The host reported no result for it.
    Unknown,
}

impl Outcome {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::Stopped => "stopped",
            Self::Unknown => "unknown",
        }
    }

    #[must_use]
    pub fn parse(word: &str) -> Self {
        match word {
            "passed" => Self::Passed,
            "failed" => Self::Failed,
            "stopped" => Self::Stopped,
            _ => Self::Unknown,
        }
    }
}

/// What a host reported about one command when it ended.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reported<'a> {
    /// Whether the host's event is the one it sends for a failed call.
    pub failure_event: bool,
    /// Whether the host's event for a finished call means the call succeeded.
    pub success_event: bool,
    pub interrupted: bool,
    /// What the command printed, or the host's error text.
    pub output: &'a str,
    /// An exit status the host gave as a field of its own.
    pub exit: Option<i64>,
}

/// One command as observed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Observation {
    /// UNIX seconds.
    pub at: i64,
    pub tool: String,
    /// The command as it is safe to show.
    pub shown: String,
    /// Where it ran, relative to the work it belongs to; empty at its root.
    pub scope: String,
    pub outcome: Outcome,
    pub exit: Option<i64>,
    /// One line of what it said, with nothing secret in it.
    pub result: String,
    /// The host's id for the call, which finds its output in the session it ran in.
    pub call: String,
    pub session: String,
    /// The tests a complete report named as failed; `None` when the output is not such a report.
    pub failed_tests: Option<Vec<String>>,
    /// How much the command printed, in bytes.
    pub bytes: u64,
    /// Whether it was a look around: it only read or printed, and is no check of the plan.
    pub looks: bool,
}

/// Whether what is kept of a command to show is a look around. Of a command that was cut short or
/// had more lines, that is not known.
fn shows_a_look(shown: &str) -> bool {
    !shown.contains(LEFT_OUT) && !shown.ends_with(" lines)") && only_reads(shown)
}

fn clipped(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let kept: String = text.chars().take(max.saturating_sub(1)).collect();
    format!("{}{LEFT_OUT}", kept.trim_end())
}

/// Text with every value that has the shape of a key, token or digest left out.
#[must_use]
pub fn without_secrets(text: &str) -> String {
    let text = URL_USER.replace_all(text, format!("${{1}}{LEFT_OUT}@"));
    let text = HEADER.replace_all(&text, format!("${{1}}{LEFT_OUT}"));
    TOKEN_SHAPE.replace_all(&text, LEFT_OUT).into_owned()
}

/// The first word of a command line, without the folder in front of it.
fn program(line: &str) -> &str {
    let word = line.split_whitespace().next().unwrap_or("");
    word.rsplit(['/', '\\']).next().unwrap_or(word)
}

/// Whether a command handles credentials, so its arguments are never shown.
fn handles_credentials(line: &str) -> bool {
    // Assignments in front of the program are not the program.
    let after: Vec<&str> = line
        .split_whitespace()
        .skip_while(|w| ASSIGNMENT.is_match(w) && !w.starts_with('-'))
        .collect();
    let Some(first) = after.first() else {
        return false;
    };
    let name = program(first);
    if CREDENTIAL_PROGRAMS.contains(&name) {
        return true;
    }
    let two = format!("{name} {}", after.get(1).copied().unwrap_or(""));
    CREDENTIAL_SUBCOMMANDS.contains(&two.as_str())
        || line.contains("--password-stdin")
        || line.contains("--token-stdin")
}

/// A command as it is safe to keep in a receipt and in Git: one line, the value of every
/// assignment, secret-named flag, credential header and URL sign-in left out, anything shaped like
/// a key left out, and for a program that handles credentials only its name.
#[must_use]
pub fn describe(command: &str) -> String {
    let mut lines = command.lines().map(str::trim).filter(|l| !l.is_empty());
    let first = lines.next().unwrap_or("");
    let more = lines.count();
    if first.split(['|', ';', '&']).any(handles_credentials) {
        let name = program(
            first
                .split_whitespace()
                .find(|w| w.starts_with('-') || !ASSIGNMENT.is_match(w))
                .unwrap_or(""),
        );
        return format!("{name} (arguments not shown)");
    }
    let text = ASSIGNMENT.replace_all(first, format!("${{1}}={LEFT_OUT}"));
    let text = SECRET_FLAG.replace_all(&text, format!("${{1}}${{2}}{LEFT_OUT}"));
    let text = USER_FLAG.replace_all(&text, format!("${{1}}{LEFT_OUT}"));
    let mut shown = clipped(&without_secrets(&text), SHOWN_MAX);
    if more > 0 {
        put!(shown, " (+{more} lines)");
    }
    shown
}

/// The exit status a host's text names on its first line, as Claude Code writes a failed command.
fn exit_in(output: &str) -> Option<i64> {
    EXIT_LINE
        .captures(output.lines().next().unwrap_or(""))
        .and_then(|found| found[1].parse().ok())
}

/// What a command printed and its exit code, from a host that hands both over as one JSON object in
/// place of the output; any other output as it is.
#[must_use]
pub fn opened(output: String) -> (String, Option<i64>) {
    if !output.trim_start().starts_with('{') {
        return (output, None);
    }
    let Ok(Value::Object(held)) = serde_json::from_str::<Value>(&output) else {
        return (output, None);
    };
    let exit = ["exitCode", "exit_code"]
        .iter()
        .find_map(|key| held.get(*key).and_then(Value::as_i64));
    let printed: Vec<&str> = ["output", "stdout", "stderr"]
        .iter()
        .filter_map(|key| held.get(*key).and_then(Value::as_str))
        .collect();
    // A command may print JSON of its own: only an exit code says this is the host's.
    match exit {
        Some(code) if !printed.is_empty() => (printed.join("\n"), Some(code)),
        _ => (output, None),
    }
}

/// How a command ended, from what its host reported. Nothing reported is unknown.
#[must_use]
pub fn outcome(reported: &Reported<'_>) -> (Outcome, Option<i64>) {
    let exit = reported.exit.or_else(|| exit_in(reported.output));
    if reported.interrupted {
        return (Outcome::Stopped, exit);
    }
    match exit {
        Some(0) => (Outcome::Passed, exit),
        Some(_) => (Outcome::Failed, exit),
        None if reported.failure_event => (Outcome::Failed, None),
        None if reported.success_event => (Outcome::Passed, None),
        None => (Outcome::Unknown, None),
    }
}

/// One line of what a command said: its last line with words in it, without secrets.
#[must_use]
pub fn summary(output: &str) -> String {
    let output = TERMINAL_CODES.replace_all(output, "");
    let line = output
        .lines()
        .rev()
        .map(str::trim)
        .find(|l| l.chars().any(char::is_alphanumeric) && !EXIT_LINE.is_match(l))
        .unwrap_or("");
    // An assignment in a result is as likely a secret as one in a command.
    let line = ASSIGNMENT.replace_all(line, format!("${{1}}={LEFT_OUT}"));
    clipped(&without_secrets(&line), RESULT_MAX)
}

static CARGO_FAILED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^test (\S+) \.\.\. FAILED$").expect("compiles"));
static CARGO_DONE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^test result: (?:ok|FAILED)\.").expect("compiles"));
static GO_FAILED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*--- FAIL: (\S+)").expect("compiles"));
static GO_DONE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^(?:ok|FAIL|PASS)\b(?:\s+\S+\s+[0-9.]+s)?$").expect("compiles")
});
static PYTEST_FAILED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^(?:FAILED|ERROR) (\S+)").expect("compiles"));
static PYTEST_DONE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^=+ .*\b(?:passed|failed|error|errors)\b.* in [0-9.]+s").expect("compiles")
});
static BATS_FAILED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^not ok [0-9]+ (.+)$").expect("compiles"));
static BATS_DONE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^1\.\.[0-9]+$").expect("compiles"));
static VITEST_FAILED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^\s*(?:FAIL|×|✗)\s+(.+?)(?:\s+\[?[0-9.]+ ?m?s\]?)?$").expect("compiles")
});
static VITEST_DONE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*Tests?:?\s+.*\b(?:passed|failed)\b").expect("compiles"));

/// The tests a test runner's report names as failed, when the output holds a whole report from a
/// runner this reads (cargo, go, pytest, Bats, Vitest or Jest): sorted, each once. `None` for any
/// other output and for a report cut short, whose list could not be told from a partial one.
#[must_use]
pub fn failed_tests(output: &str) -> Option<Vec<String>> {
    if output.contains("characters truncated]") || output.contains("... [truncated") {
        return None;
    }
    let output = &*TERMINAL_CODES.replace_all(output, "");
    let runners: [(&Regex, &Regex); 5] = [
        (&CARGO_DONE, &CARGO_FAILED),
        (&PYTEST_DONE, &PYTEST_FAILED),
        (&BATS_DONE, &BATS_FAILED),
        (&VITEST_DONE, &VITEST_FAILED),
        (&GO_DONE, &GO_FAILED),
    ];
    let (_, failed) = runners.iter().find(|(done, _)| done.is_match(output))?;
    let names: BTreeSet<String> = failed
        .captures_iter(output)
        .map(|found| clipped(without_secrets(found[1].trim()).as_str(), RESULT_MAX))
        .collect();
    Some(names.into_iter().collect())
}

impl Observation {
    /// The observation as the data of a command event.
    #[must_use]
    pub fn data(&self) -> Map<String, Value> {
        let mut m = Map::new();
        m.insert("tool".into(), self.tool.clone().into());
        m.insert("shown".into(), self.shown.clone().into());
        m.insert("scope".into(), self.scope.clone().into());
        m.insert("outcome".into(), self.outcome.word().into());
        if let Some(exit) = self.exit {
            m.insert("exit".into(), exit.into());
        }
        m.insert("result".into(), self.result.clone().into());
        m.insert("call".into(), self.call.clone().into());
        m.insert("bytes".into(), self.bytes.into());
        m.insert(LOOKS.into(), self.looks.into());
        if let Some(failed) = &self.failed_tests {
            m.insert("failedTests".into(), failed.clone().into());
        }
        m
    }

    /// A command event read back; `None` for any other event.
    #[must_use]
    pub fn of(event: &Event) -> Option<Self> {
        if event.kind != Kind::Command {
            return None;
        }
        let text = |key: &str| {
            event
                .data
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned()
        };
        let shown = text("shown");
        // An event that does not say it was written before this was recorded.
        let looks = event
            .data
            .get(LOOKS)
            .and_then(Value::as_bool)
            .unwrap_or_else(|| !event.data.contains_key(RAN_GATES) && shows_a_look(&shown));
        Some(Self {
            at: event.at,
            tool: text("tool"),
            shown,
            scope: text("scope"),
            outcome: Outcome::parse(&text("outcome")),
            exit: event.data.get("exit").and_then(Value::as_i64),
            result: text("result"),
            call: text("call"),
            session: event.worker.clone(),
            failed_tests: event
                .data
                .get("failedTests")
                .and_then(Value::as_array)
                .map(|names| {
                    names
                        .iter()
                        .filter_map(|n| n.as_str().map(str::to_owned))
                        .collect()
                }),
            bytes: event.data.get("bytes").and_then(Value::as_u64).unwrap_or(0),
            looks,
        })
    }
}

/// Every attempt of one command in one place, in the order they ran.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub shown: String,
    pub scope: String,
    pub attempts: Vec<Observation>,
}

/// The observations grouped by what ran and where, each group's attempts in time order and the
/// groups in the order they first ran. The same command with other arguments, a narrower rerun
/// say, is a group of its own.
#[must_use]
pub fn groups(observed: &[Observation]) -> Vec<Group> {
    let mut sorted: Vec<&Observation> = observed.iter().collect();
    sorted.sort_by_key(|o| o.at);
    let mut out: Vec<Group> = Vec::new();
    for o in sorted {
        match out
            .iter_mut()
            .find(|g| g.shown == o.shown && g.scope == o.scope)
        {
            Some(group) => group.attempts.push(o.clone()),
            None => out.push(Group {
                shown: o.shown.clone(),
                scope: o.scope.clone(),
                attempts: vec![o.clone()],
            }),
        }
    }
    out
}

/// How the failing tests moved between two reports of one check.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TestChange {
    pub appeared: Vec<String>,
    pub cleared: Vec<String>,
    pub persisted: Vec<String>,
}

/// What changed in the failing tests from `before` to `after`; `None` unless both attempts carry a
/// whole report, since a count or a digest cannot say the same tests failed.
#[must_use]
pub fn test_change(before: &Observation, after: &Observation) -> Option<TestChange> {
    let (was, now) = (before.failed_tests.as_ref()?, after.failed_tests.as_ref()?);
    let pick = |from: &[String], keep: &dyn Fn(&String) -> bool| -> Vec<String> {
        from.iter().filter(|n| keep(n)).cloned().collect()
    };
    Some(TestChange {
        appeared: pick(now, &|n| !was.contains(n)),
        cleared: pick(was, &|n| !now.contains(n)),
        persisted: pick(now, &|n| was.contains(n)),
    })
}

impl Group {
    /// The last attempt, which is how the check stands.
    #[must_use]
    pub fn last(&self) -> &Observation {
        self.attempts
            .last()
            .unwrap_or_else(|| unreachable!("a group has an attempt"))
    }

    /// Whether every attempt was a look around.
    fn only_looks(&self) -> bool {
        self.attempts.iter().all(|attempt| attempt.looks)
    }

    /// The command as a receipt's own words name it.
    fn quoted(&self) -> String {
        format!("`{}`", self.shown)
    }

    /// The group's standing in a few words: its final outcome and what came before it.
    #[must_use]
    pub fn standing(&self) -> String {
        let last = self.last();
        let earlier = &self.attempts[..self.attempts.len() - 1];
        let failures = earlier
            .iter()
            .filter(|a| a.outcome == Outcome::Failed)
            .count();
        let mut words = last.outcome.word().to_owned();
        if let (Outcome::Failed, Some(exit)) = (last.outcome, last.exit) {
            put!(words, " (exit {exit})");
        }
        if failures > 0 && last.outcome == Outcome::Passed {
            put!(
                words,
                " after {failures} failed attempt{}",
                if failures == 1 { "" } else { "s" }
            );
        }
        words
    }
}

fn cell(text: &str) -> String {
    text.replace('|', "\\|").replace('\n', " ")
}

fn clock(at: i64, local_time: &dyn Fn(i64) -> String) -> String {
    local_time(at)
}

fn names(list: &[String]) -> String {
    list.iter()
        .map(|n| format!("`{n}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// A receipt's claim about a command that what was observed contradicts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Discrepancy {
    pub shown: String,
    /// The receipt's own line.
    pub claim: String,
    pub observed: Outcome,
}

static CLAIMS_PASS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(pass(?:es|ed)?|green|succeed(?:s|ed)?|ok|clean)\b").expect("compiles")
});
static CLAIMS_FAIL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(fail(?:s|ed|ing)?|red|broken)\b").expect("compiles"));

/// Where the runtime's sections stand in a receipt, their marks included. A mark is a line of its
/// own: a command the section lists may name one. A section that lost its first mark starts at its
/// heading, and one that lost its heading too starts at the row it was cut in.
fn sections(receipt: &str) -> Vec<Range<usize>> {
    let (mut found, mut open, mut cut, mut at) = (Vec::new(), None, None, 0);
    for line in receipt.split_inclusive('\n') {
        let after = at + line.len();
        match line.trim_end() {
            OPEN => open = Some(at),
            HEADING => open = open.or(Some(at)),
            CLOSE => {
                found.extend(open.take().or(cut).map(|from| from..after));
                cut = None;
            }
            text if text.starts_with('#') || text.starts_with("<!--") => cut = None,
            text if text.ends_with('|') && !text.starts_with('|') => cut = cut.or(Some(at)),
            _ => {}
        }
        at = after;
    }
    found
}

/// A receipt without what the runtime drew in it of the commands.
fn without_section(receipt: &str) -> String {
    let (mut out, mut rest) = (String::with_capacity(receipt.len()), 0);
    for section in sections(receipt) {
        out.push_str(&receipt[rest..section.start]);
        let after = &receipt[section.end..];
        rest = receipt.len() - after.trim_start_matches('\n').len();
    }
    out + &receipt[rest..]
}

/// The lines of a receipt that name an observed command in backticks, say outright that it passed
/// or failed, and are contradicted by how its last attempt ended. A line that says both, a
/// command the receipt does not spell exactly, and an attempt whose result is unknown or stopped
/// are no discrepancy: only an explicit claim against a clear observation is.
#[must_use]
pub fn discrepancies(receipt: &str, groups: &[Group]) -> Vec<Discrepancy> {
    let body = without_section(receipt);
    let mut found = Vec::new();
    for group in groups {
        let observed = group.last().outcome;
        if !matches!(observed, Outcome::Passed | Outcome::Failed) {
            continue;
        }
        let quoted = group.quoted();
        // Two groups can share a command in different places; then the receipt's line does not
        // say which one it means.
        if groups.iter().filter(|g| g.shown == group.shown).count() > 1 {
            continue;
        }
        for line in body.lines().filter(|l| l.contains(&quoted)) {
            if contradicts(&line.replace(&quoted, ""), observed) {
                found.push(Discrepancy {
                    shown: group.shown.clone(),
                    claim: line.trim().trim_start_matches(['-', '*', ' ']).to_owned(),
                    observed,
                });
            }
        }
    }
    found
}

/// Whether a line's words, the command taken out, claim the opposite of how it was observed:
/// only one of a pass and a fail claim, against the outcome.
fn contradicts(rest: &str, observed: Outcome) -> bool {
    let (says_pass, says_fail) = (CLAIMS_PASS.is_match(rest), CLAIMS_FAIL.is_match(rest));
    match observed {
        Outcome::Failed => says_pass && !says_fail,
        _ => says_fail && !says_pass,
    }
}

/// The page that lists these groups for the item of the receipt `receipt`; empty when nothing was
/// observed. A look around is counted and not listed, unless the receipt names the command.
/// `local_time` writes a moment as the reader's clock shows it.
#[must_use]
pub fn page(
    receipt: &str,
    groups: &[Group],
    found: &[Discrepancy],
    local_time: &dyn Fn(i64) -> String,
) -> String {
    if groups.is_empty() {
        return String::new();
    }
    let body = without_section(receipt);
    let (listed, looks): (Vec<&Group>, Vec<&Group>) = groups
        .iter()
        .partition(|group| !group.only_looks() || body.contains(&group.quoted()));
    let mut out = format!(
        "{TITLE}\n\nRecorded by Nightshift from the commands the agent's host reported for this item. A command that ended well does not prove every test passed, and no output is kept here.\n"
    );
    if !listed.is_empty() {
        out.push_str("\n| Command | In | Stands | Attempts | Last result |\n| --- | --- | --- | ---: | --- |\n");
    }
    for group in &listed {
        let last = group.last();
        let _ = writeln!(
            out,
            "| `{}` | {} | {} | {} | {} |",
            cell(&group.shown),
            if group.scope.is_empty() {
                "."
            } else {
                &group.scope
            },
            group.standing(),
            group.attempts.len(),
            cell(&last.result)
        );
    }
    match looks.len() {
        0 => {}
        1 => out.push_str("\n1 command that only reads files is not listed.\n"),
        more => put!(
            out,
            "\n{more} commands that only read files are not listed.\n"
        ),
    }
    let repeated: Vec<&Group> = listed
        .into_iter()
        .filter(|g| g.attempts.len() > 1)
        .collect();
    if !repeated.is_empty() {
        out.push_str("\nEach attempt of a command that ran more than once:\n");
        for group in repeated {
            push_attempts(&mut out, group, local_time);
        }
    }
    if !found.is_empty() {
        out.push_str("\nWhat the receipt says that the observed commands contradict:\n\n");
        for d in found {
            let _ = writeln!(
                out,
                "- `{}` was last observed as {}, and the receipt says: {}",
                d.shown,
                d.observed.word(),
                d.claim
            );
        }
    }
    out
}

/// The section of a receipt that links the page kept in the folder `folder` beside it.
#[must_use]
pub fn link(folder: &str) -> String {
    format!("{OPEN}\n**What ran:** [{PAGE}](./{folder}/{PAGE})\n{CLOSE}\n")
}

/// A repeated command's line and one line for each of its attempts.
fn push_attempts(out: &mut String, group: &Group, local_time: &dyn Fn(i64) -> String) {
    let _ = writeln!(
        out,
        "\n- `{}`{}",
        group.shown,
        if group.scope.is_empty() {
            String::new()
        } else {
            format!(" in {}", group.scope)
        }
    );
    for (index, attempt) in group.attempts.iter().enumerate() {
        let change = index
            .checked_sub(1)
            .and_then(|before| test_change(&group.attempts[before], attempt));
        out.push_str(&attempt_line(attempt, change.as_ref(), local_time));
        out.push('\n');
    }
}

/// One attempt: when it ran, how it ended, and which tests failed or changed since the attempt
/// before.
fn attempt_line(
    attempt: &Observation,
    change: Option<&TestChange>,
    local_time: &dyn Fn(i64) -> String,
) -> String {
    let mut line = format!(
        "  - {} {}",
        clock(attempt.at, local_time),
        attempt.outcome.word()
    );
    if let Some(exit) = attempt.exit.filter(|e| *e != 0) {
        put!(line, " (exit {exit})");
    }
    if !attempt.result.is_empty() {
        put!(line, ": {}", attempt.result);
    }
    match (change, &attempt.failed_tests) {
        (Some(change), _) => {
            for (word, list) in [
                ("appeared", &change.appeared),
                ("cleared", &change.cleared),
                ("still failing", &change.persisted),
            ] {
                if !list.is_empty() {
                    put!(line, "; {word}: {}", names(list));
                }
            }
        }
        (None, Some(failed)) if !failed.is_empty() => {
            put!(line, "; failing: {}", names(failed));
        }
        _ => {}
    }
    line
}

/// `receipt` with its commands section replaced by `section`, or given one at its foot, above the
/// line that names its item; an empty `section` removes the one it has.
#[must_use]
pub fn redraw(receipt: &str, section: &str) -> String {
    let without = without_section(receipt);
    if section.is_empty() {
        return without;
    }
    let trailer = without
        .rfind("\n<!-- item:")
        .map_or(without.len(), |at| at + 1);
    let (body, tail) = without.split_at(trailer);
    format!(
        "{}\n\n{section}{}{tail}",
        body.trim_end_matches('\n'),
        if tail.is_empty() { "" } else { "\n" }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(at: i64, shown: &str, outcome: Outcome, output: &str) -> Observation {
        Observation {
            at,
            tool: "Bash".into(),
            shown: shown.into(),
            scope: String::new(),
            outcome,
            exit: (outcome == Outcome::Failed).then_some(101),
            result: summary(output),
            call: format!("call-{at}"),
            session: "s1".into(),
            failed_tests: failed_tests(output),
            bytes: output.len() as u64,
            looks: false,
        }
    }

    const TWO_FAIL: &str = "test a::one ... FAILED\ntest a::two ... FAILED\ntest b::ok ... ok\n\ntest result: FAILED. 1 passed; 2 failed; 0 ignored\n";
    const OTHER_TWO_FAIL: &str = "test a::two ... FAILED\ntest c::new ... FAILED\ntest b::ok ... ok\n\ntest result: FAILED. 1 passed; 2 failed; 0 ignored\n";
    const ALL_PASS: &str = "test a::one ... ok\n\ntest result: ok. 3 passed; 0 failed; 0 ignored\n";

    #[test]
    fn a_host_that_wraps_the_output_in_json_still_says_how_the_command_ended() {
        let wrapped = r#"{"output":"Ran 1 test\n\nOK\n","exitCode":0}"#;
        assert_eq!(
            super::opened(wrapped.to_owned()),
            ("Ran 1 test\n\nOK\n".to_owned(), Some(0))
        );
        for own in [
            r#"{"output":"a program's own JSON"}"#,
            "{ not json",
            "plain",
        ] {
            assert_eq!(super::opened(own.to_owned()), (own.to_owned(), None));
        }
    }

    #[test]
    fn a_command_is_described_without_its_secrets() {
        for (command, shown) in [
            ("cargo test --workspace", "cargo test --workspace"),
            ("API_TOKEN=abc123 npm test", "API_TOKEN=… npm test"),
            (
                "curl --token s3cr3t https://example.com",
                "curl --token … https://example.com",
            ),
            (
                "deploy --api-key=abcdef --region eu",
                "deploy --api-key=… --region eu",
            ),
            (
                "curl -H \"Authorization: Bearer abc.def\" https://x.test",
                "curl -H \"Authorization: …\" https://x.test",
            ),
            (
                "git push https://user:hunter2@example.com/r.git",
                "git push https://…@example.com/r.git",
            ),
            (
                "curl -u admin:hunter2 https://x.test",
                "curl -u … https://x.test",
            ),
            ("echo ghp_abcdefghijklmnopqrstuvwxyz0123", "echo …"),
            ("gh auth login --with-token", "gh (arguments not shown)"),
            (
                "echo hunter2 | docker login --password-stdin registry.test",
                "echo (arguments not shown)",
            ),
            (
                "security add-generic-password -a me -w hunter2",
                "security (arguments not shown)",
            ),
            ("cat <<'EOF' > f\nline\nEOF", "cat <<'EOF' > f (+2 lines)"),
        ] {
            assert_eq!(describe(command), shown, "{command}");
        }
        assert!(describe(&"x".repeat(500)).chars().count() <= SHOWN_MAX);
    }

    #[test]
    fn an_outcome_is_only_what_the_host_reported() {
        let failed = Reported {
            failure_event: true,
            output: "Exit code 2\nboom",
            ..Reported::default()
        };
        assert_eq!(outcome(&failed), (Outcome::Failed, Some(2)));
        let cannot_start = Reported {
            failure_event: true,
            output: "spawn failed",
            ..Reported::default()
        };
        assert_eq!(outcome(&cannot_start), (Outcome::Failed, None));
        let fine = Reported {
            success_event: true,
            output: "ok",
            ..Reported::default()
        };
        assert_eq!(outcome(&fine), (Outcome::Passed, None));
        // A host whose event fires for any ended command says nothing by firing it.
        assert_eq!(
            outcome(&Reported {
                output: "ok",
                ..Reported::default()
            }),
            (Outcome::Unknown, None)
        );
        assert_eq!(
            outcome(&Reported {
                exit: Some(0),
                ..Reported::default()
            }),
            (Outcome::Passed, Some(0))
        );
        let stopped = Reported {
            interrupted: true,
            success_event: true,
            ..Reported::default()
        };
        assert_eq!(outcome(&stopped).0, Outcome::Stopped);
    }

    #[test]
    fn a_result_is_one_line_with_nothing_secret_in_it() {
        assert_eq!(
            summary("compiling\n\ntest result: ok. 3 passed\n\n"),
            "test result: ok. 3 passed"
        );
        assert_eq!(
            summary("Exit code 1\nerror: no such file"),
            "error: no such file"
        );
        // Made at run time: a key-shaped value written out reads as a real one to a scan.
        let key = format!("sk-{}", "abcdefghijklmnopqrstuv");
        assert_eq!(summary(&format!("token: {key}")), "token: …");
        assert_eq!(summary("export PASSWORD=hunter2"), "export PASSWORD=…");
        assert_eq!(summary("\u{1b}[32m3 passed\u{1b}[0m\n"), "3 passed");
        assert_eq!(summary(""), "");
    }

    #[test]
    fn failing_tests_are_named_only_from_a_whole_report() {
        assert_eq!(
            failed_tests(TWO_FAIL),
            Some(vec!["a::one".into(), "a::two".into()])
        );
        assert_eq!(failed_tests(ALL_PASS), Some(Vec::new()));
        assert_eq!(
            failed_tests("compiling...\nerror[E0308]: mismatched types"),
            None
        );
        assert_eq!(
            failed_tests(
                "test a::one ... FAILED\n... [120 characters truncated] ...\ntest result: FAILED."
            ),
            None
        );
        assert_eq!(
            failed_tests("1..3\nok 1 a\nnot ok 2 the store keeps a copy\nok 3 c\n"),
            Some(vec!["the store keeps a copy".into()])
        );
        assert_eq!(
            failed_tests("FAILED tests/test_a.py::test_one - assert 1 == 2\n===== 1 failed, 4 passed in 0.31s =====\n"),
            Some(vec!["tests/test_a.py::test_one".into()])
        );
    }

    #[test]
    fn the_same_counts_do_not_make_the_same_failures() {
        let attempts = [
            seen(1, "cargo test", Outcome::Failed, TWO_FAIL),
            seen(2, "cargo test", Outcome::Failed, OTHER_TWO_FAIL),
            seen(3, "cargo test", Outcome::Passed, ALL_PASS),
        ];
        let change = test_change(&attempts[0], &attempts[1]).expect("both are whole reports");
        assert_eq!(change.appeared, ["c::new"]);
        assert_eq!(change.cleared, ["a::one"]);
        assert_eq!(change.persisted, ["a::two"]);
        let partial = seen(4, "cargo test", Outcome::Failed, "error: could not compile");
        assert_eq!(test_change(&attempts[1], &partial), None);
    }

    #[test]
    fn attempts_group_by_command_and_place_and_a_narrower_rerun_stays_apart() {
        let mut elsewhere = seen(5, "cargo test", Outcome::Passed, ALL_PASS);
        elsewhere.scope = "tools".into();
        let found = groups(&[
            seen(3, "cargo test", Outcome::Passed, ALL_PASS),
            seen(1, "cargo test", Outcome::Failed, TWO_FAIL),
            seen(2, "cargo test a::one", Outcome::Passed, ALL_PASS),
            elsewhere,
        ]);
        assert_eq!(found.len(), 3);
        assert_eq!(
            found[0].attempts.iter().map(|a| a.at).collect::<Vec<_>>(),
            [1, 3]
        );
        assert_eq!(found[0].standing(), "passed after 1 failed attempt");
        // The narrower rerun passed; the suite it came from is its own group and still shows its failure first.
        assert_eq!(
            (found[1].shown.as_str(), found[1].attempts.len()),
            ("cargo test a::one", 1)
        );
        assert_eq!(found[2].scope, "tools");
    }

    #[test]
    fn a_passing_subset_never_clears_a_failed_suite() {
        let found = groups(&[
            seen(1, "cargo test", Outcome::Failed, TWO_FAIL),
            seen(2, "cargo test a::one", Outcome::Passed, ALL_PASS),
        ]);
        assert_eq!(found[0].standing(), "failed (exit 101)");
        let text = page("", &found, &[], &|at| format!("0{at}:00"));
        assert!(
            text.contains("| `cargo test` | . | failed (exit 101) | 1 |"),
            "{text}"
        );
        assert!(
            text.contains("| `cargo test a::one` | . | passed | 1 |"),
            "{text}"
        );
    }

    #[test]
    fn only_an_explicit_claim_against_a_clear_result_is_a_discrepancy() {
        let found = groups(&[
            seen(1, "cargo test", Outcome::Failed, TWO_FAIL),
            seen(2, "npm run lint", Outcome::Passed, "clean"),
            seen(3, "make docs", Outcome::Unknown, ""),
        ]);
        let receipt = "## Verification\n\n- `cargo test` passes on macOS.\n- `npm run lint` is clean.\n- `make docs` passes.\n- cargo test was run.\n- `cargo test` failed twice, then passed.\n";
        let flagged = discrepancies(receipt, &found);
        assert_eq!(flagged.len(), 1, "{flagged:?}");
        assert_eq!(
            (flagged[0].shown.as_str(), flagged[0].observed),
            ("cargo test", Outcome::Failed)
        );
        assert_eq!(flagged[0].claim, "`cargo test` passes on macOS.");
    }

    #[test]
    fn the_link_sits_at_the_foot_and_is_replaced_in_place() {
        let found = groups(&[
            seen(1, "cargo test", Outcome::Failed, TWO_FAIL),
            seen(2, "cargo test", Outcome::Failed, OTHER_TWO_FAIL),
            seen(3, "cargo test", Outcome::Passed, ALL_PASS),
        ]);
        let listed = page("", &found[..], &[], &|at| format!("0{at}:00"));
        assert!(listed.contains("| `cargo test` | . | passed after 2 failed attempts | 3 | test result: ok. 3 passed; 0 failed; 0 ignored |"), "{listed}");
        assert!(listed.contains("  - 02:00 failed (exit 101): test result: FAILED. 1 passed; 2 failed; 0 ignored; appeared: `c::new`; cleared: `a::one`; still failing: `a::two`"), "{listed}");
        let first = link("01-work");
        let receipt = "# 1. Work\n\n## Verification\n\nIt passes.\n\n<!-- item: 1. Work -->\n";
        let once = redraw(receipt, &first);
        assert!(
            once.ends_with(&format!("{CLOSE}\n\n<!-- item: 1. Work -->\n")),
            "{once}"
        );
        assert_eq!(
            redraw(&once, &first),
            once,
            "drawing it again changes nothing"
        );
        assert_eq!(
            redraw(&once, ""),
            receipt,
            "nothing observed leaves no section"
        );
        assert_eq!(page("", &[], &[], &|_| String::new()), "");
    }

    #[test]
    fn a_command_that_names_the_marks_of_the_section_leaves_one_section() {
        let shown = format!("grep '{OPEN}\\|{CLOSE}' notes.md");
        let found = groups(&[
            seen(1, &shown, Outcome::Passed, CLOSE),
            seen(2, "cargo test", Outcome::Passed, ALL_PASS),
        ]);
        // The list as an earlier version wrote it into the receipt.
        let drawn = page("", &found, &[], &|_| String::new()).replacen(
            TITLE,
            &format!("{OPEN}\n{HEADING}"),
            1,
        ) + CLOSE
            + "\n";
        let receipt = "# 1. Work\n\nIt passes.\n\n<!-- item: 1. Work -->\n";
        let once = redraw(receipt, &drawn);
        assert_eq!(redraw(&once, &drawn), once);
        // Copies an earlier version left: one without its first mark, one cut inside a row.
        let headless = drawn.replacen(&format!("{OPEN}\n"), "", 1);
        let (_, cut) = drawn.split_once(CLOSE).expect("a row names the mark");
        let table = "| Case | Runs |\n| --- | ---: |\n| two | 2 |\n";
        let with_table = once.replace("It passes.\n", &format!("It passes.\n\n{table}"));
        let piled = with_table.replace(
            "<!-- item",
            &format!("{cut}\n{headless}\n{drawn}\n<!-- item"),
        );
        assert_eq!(redraw(&piled, &drawn), with_table);
        assert_eq!(
            redraw(&piled, ""),
            with_table.replace(&format!("{drawn}\n"), "")
        );
    }

    #[test]
    fn a_look_around_is_counted_and_listed_only_where_the_receipt_names_it() {
        let look = |at: i64, shown: &str| Observation {
            looks: true,
            ..seen(at, shown, Outcome::Passed, "a line")
        };
        let found = groups(&[
            look(1, "cat src/main.rs"),
            seen(2, "cargo test", Outcome::Passed, ALL_PASS),
            look(3, "git log --oneline"),
            look(4, "git diff --check"),
            look(5, "git log --oneline"),
        ]);
        let receipt = "# 1. Work\n\n- `git diff --check` is clean.\n";
        let text = page(receipt, &found, &[], &|at| format!("0{at}:00"));
        for listed in ["| `cargo test` |", "| `git diff --check` |"] {
            assert!(text.contains(listed), "{listed}: {text}");
        }
        assert!(
            text.contains("\n2 commands that only read files are not listed.\n"),
            "{text}"
        );
        assert!(!text.contains("cat src/main.rs"), "{text}");
        assert!(!text.contains("git log"), "{text}");
        // A list an earlier version wrote into the receipt is not the receipt naming it.
        let drawn = redraw(receipt, &format!("{OPEN}\n{text}{CLOSE}\n"));
        assert_eq!(page(&drawn, &found, &[], &|at| format!("0{at}:00")), text);
    }

    #[test]
    fn an_older_event_is_a_look_around_only_when_all_of_it_is_known() {
        let of = |shown: &str, gates: bool| {
            let mut data = seen(1, shown, Outcome::Passed, "").data();
            data.remove(LOOKS);
            if gates {
                data.insert(RAN_GATES.into(), vec![shown.to_owned()].into());
            }
            let event = Event {
                id: "command-1".into(),
                at: 1,
                kind: Kind::Command,
                worker: "s1".into(),
                item: "1. Work".into(),
                reason: shown.to_owned(),
                data,
            };
            Observation::of(&event).expect("it is a command").looks
        };
        assert!(of("cd app && cat package.json | head -20", false));
        assert!(!of("git diff --check", true));
        assert!(!of("cat notes.md && git log --oneli…", false));
        assert!(!of("cat notes.md (+3 lines)", false));
        assert!(!of("cargo test", false));
    }

    #[test]
    fn an_observation_survives_its_event() {
        let o = seen(7, "cargo test", Outcome::Failed, TWO_FAIL);
        let event = Event {
            id: "cmd-call-7".into(),
            at: o.at,
            kind: Kind::Command,
            worker: "s1".into(),
            item: "1. Work".into(),
            reason: o.shown.clone(),
            data: o.data(),
        };
        let back = Event::parse(&event.line()).expect("it parses");
        assert_eq!(Observation::of(&back), Some(o));
    }
}
