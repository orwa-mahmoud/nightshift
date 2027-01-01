//! The plugin's own verbs, run for the app: the located plugin copy's core with `dispatch`, as its
//! `runtime/ns` launcher runs it, so a change the app asks for is written by the same code a
//! person's `ns` would run.

use crate::system::process::Command;
use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;

use super::plugin::{self, Installed, NoCopy, Runtime};
use crate::dispatch::ARGS_ON_INPUT;

/// How long one verb may run before it is stopped.
const VERB_TIMEOUT: Duration = Duration::from_secs(60);
/// The verbs whose time grows with the project: a start runs its checks and makes its worktree, and
/// the others move, copy or delete its records and worktrees.
const LONG_VERBS: [&str; 7] = [
    "start-shift",
    crate::verbs::archive_receipts::VERB,
    "clean",
    "migrate-state",
    "release-worktrees",
    "retain-history",
    crate::verbs::delete_shift::VERB,
];
/// How long one of [`LONG_VERBS`] may run: stopped part way, it leaves its work half done.
const LONG_VERB_TIMEOUT: Duration = Duration::from_hours(1);
/// The most of a verb's output the app reads.
const OUTPUT_LIMIT: usize = 16 * 1024 * 1024;
/// The most of a refused verb's error output the log keeps.
const LOGGED_STDERR: usize = 2_000;
/// Why a verb did not do what was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerbError {
    /// No copy of the plugin can run it.
    NoCopy(NoCopy),
    /// The verb ran and refused, or could not run; the log has its words.
    Refused { code: Option<i32>, stderr: String },
}

/// What a verb that ran printed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ran {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl From<NoCopy> for VerbError {
    fn from(why: NoCopy) -> Self {
        if let NoCopy::Unfit(what) = &why {
            eprintln!("ns ui: {}", what.text);
        }
        Self::NoCopy(why)
    }
}

/// Run `ns <args>` in `project` with `env` added, and answer what it printed whatever its exit.
///
/// # Errors
/// No plugin copy can run it, or the verb could not start or ran past its time.
pub fn run(project: &Path, args: &[String], env: &[(String, String)]) -> Result<Ran, VerbError> {
    let installed = plugin::found().and_then(Installed::fit)?;
    let owner = installed.owner();
    launch(&installed, owner.as_deref(), project, args, env)
}

/// How long the verb `name` may run.
fn time_for(name: &str) -> Duration {
    if LONG_VERBS.contains(&name) {
        LONG_VERB_TIMEOUT
    } else {
        VERB_TIMEOUT
    }
}

/// Run `ns <args>` with `installed`, for `host` when the verb runs for one.
fn launch(
    installed: &Installed,
    host: Option<&str>,
    project: &Path,
    args: &[String],
    env: &[(String, String)],
) -> Result<Ran, VerbError> {
    let mut cmd = Command::new(&installed.core);
    // What a person wrote, such as a prompt, an answer or a message, is among the arguments, and the
    // process list shows a program's to every user of the computer.
    cmd.args(["dispatch", ARGS_ON_INPUT]).current_dir(project);
    let input = serde_json::json!(args).to_string().into_bytes();
    // No conversation's project, session or shift rides into a verb: every call names its own.
    for name in crate::host::hosts::conversation_bindings() {
        cmd.env_remove(name);
    }
    cmd.env_remove(crate::rules::owner_request::CHAT_ENV);
    cmd.env("NIGHTSHIFT_PLUGIN_ROOT", &installed.root);
    // The app's own environment names the host it was opened from, or none.
    if let Some(host) = host {
        cmd.env(crate::host::hosts::HOST_ENV, host);
    }
    for (k, v) in env {
        cmd.env(k, v);
    }
    let verb = args.first().map_or("", String::as_str);
    let limit = time_for(verb);
    let done = crate::system::process::run_bounded_on(cmd, Some(input), limit, OUTPUT_LIMIT);
    // The system tells of what it changed only later, and the same request may read it now.
    crate::told_changes::all_changed();
    let done = done.map_err(|e| {
        eprintln!(
            "ns ui: ns {verb} could not start in {}: {e}",
            project.display()
        );
        VerbError::Refused {
            code: None,
            stderr: e.to_string(),
        }
    })?;
    if done.timed_out {
        eprintln!(
            "ns ui: ns {verb} ran past {}s in {}",
            limit.as_secs(),
            project.display()
        );
        return Err(VerbError::Refused {
            code: None,
            stderr: "the verb ran past its time".into(),
        });
    }
    Ok(Ran {
        code: done.code,
        stdout: String::from_utf8_lossy(&done.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&done.stderr).into_owned(),
    })
}

/// What a refused verb said: its error output without its notes, else the `refuse`, `explain` and
/// `repair` verdicts it printed.
fn refusal_words(ran: &Ran) -> String {
    let told: Vec<&str> = ran
        .stderr
        .lines()
        .filter(|l| !l.starts_with(crate::verbs::NOTE))
        .collect();
    if told.iter().any(|l| !l.trim().is_empty()) {
        return told.join("\n");
    }
    ran.stdout
        .lines()
        .filter(|l| {
            ["refuse ", "explain ", "repair "]
                .iter()
                .any(|p| l.starts_with(p))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// `words` as a sentence of its own; `None` for no words.
#[must_use]
pub fn sentence(words: &str) -> Option<String> {
    let mut letters = words.trim().trim_end_matches('.').chars();
    letters
        .next()
        .map(|first| format!("{}{}.", first.to_uppercase(), letters.as_str()))
}

/// The option a repair names for who types the command, as in ` (--branch)`.
static OPTION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r" \(--[a-z-]+\)").expect("the pattern is a constant"));

/// A refused verb's reason and repair as a person reads them, without the words that mark and sort
/// each verdict; `None` when it printed no verdict. What is only for who types the command is left
/// out: a repair of the command line, and the option another one names.
#[must_use]
pub fn reason(said: &str) -> Option<String> {
    let mut lines = said.lines();
    // A refusal opens with its topic, as in `refuse worker <why>`, and its own repair follows it:
    // one before it is of a warning, and one after the next refusal is of that.
    let why = lines
        .find_map(|line| line.strip_prefix("refuse "))?
        .split_once(' ')?
        .1;
    let repair = lines
        .take_while(|line| !line.starts_with("refuse "))
        .find_map(|line| line.strip_prefix("repair "))
        .filter(|r| {
            !crate::verbs::CLI_REPAIRS
                .iter()
                .any(|only| r.starts_with(only))
        })
        .map(|r| {
            OPTION
                .replace_all(r, "")
                .replace("run this again", "try again")
        });
    let parts = [sentence(why), repair.as_deref().and_then(sentence)];
    Some(parts.into_iter().flatten().collect::<Vec<_>>().join(" "))
}

/// Run `ns <args>` and accept it only when `accept` takes its exit code; a refusal goes to the log
/// with the verb's own words.
///
/// # Errors
/// No plugin copy is installed, or the verb refused.
pub fn run_accepted(
    project: &Path,
    args: &[String],
    env: &[(String, String)],
    accept: impl Fn(i32) -> bool,
) -> Result<String, VerbError> {
    accepted(project, args, run(project, args, env)?, accept)
}

/// [`run_accepted`] for `host`, through the copy that serves it.
///
/// # Errors
/// No plugin copy that serves the host is installed, or the verb refused.
pub fn run_accepted_for(
    host: &str,
    project: &Path,
    args: &[String],
    env: &[(String, String)],
    accept: impl Fn(i32) -> bool,
) -> Result<String, VerbError> {
    let ran = ran_for(host, project, args, env)?;
    accepted(project, args, ran, accept)
}

/// [`run`] for `host`, through the copy that serves it, answering whatever the verb printed.
///
/// # Errors
/// No plugin copy that serves the host is installed, or the verb could not start or ran past its time.
pub fn ran_for(
    host: &str,
    project: &Path,
    args: &[String],
    env: &[(String, String)],
) -> Result<Ran, VerbError> {
    launch(&plugin::found_for(host)?, Some(host), project, args, env)
}

/// [`run_accepted`] on `shift`, through the copy that serves the host it runs on. A
/// shift that names no host, or whose host no longer has a copy, goes through the app's own: an
/// order to stop must reach a shift whatever was uninstalled since it started.
///
/// # Errors
/// No plugin copy is installed, or the verb refused.
pub fn run_accepted_on(
    shift: &str,
    project: &Path,
    args: &[String],
    accept: impl Fn(i32) -> bool,
) -> Result<String, VerbError> {
    let served = crate::project::site::Site::open(project, None)
        .ok()
        .and_then(|site| crate::shift::shift_records::recorded_host(&site.for_shift(shift)))
        .filter(|host| matches!(plugin::runtime_for(host), Runtime::Usable(copy) if copy.unsupported().is_none()));
    match served {
        Some(host) => run_accepted_for(&host, project, args, &[], accept),
        None => run_accepted(project, args, &[], accept),
    }
}

/// [`run_accepted_on`] with `env` added, answering whatever the verb printed.
///
/// # Errors
/// As [`run_accepted_on`].
pub fn ran_on(
    shift: &str,
    project: &Path,
    args: &[String],
    env: &[(String, String)],
) -> Result<Ran, VerbError> {
    let served = crate::project::site::Site::open(project, None)
        .ok()
        .and_then(|site| crate::shift::shift_records::recorded_host(&site.for_shift(shift)))
        .filter(|host| matches!(plugin::runtime_for(host), Runtime::Usable(copy) if copy.unsupported().is_none()));
    match served {
        Some(host) => ran_for(&host, project, args, env),
        None => run(project, args, env),
    }
}

/// A verb's output when `accept` takes its exit code, else its refusal, logged.
pub(crate) fn accepted(
    project: &Path,
    args: &[String],
    ran: Ran,
    accept: impl Fn(i32) -> bool,
) -> Result<String, VerbError> {
    if ran.code.is_some_and(accept) {
        return Ok(ran.stdout);
    }
    let verb = args.first().map_or("", String::as_str);
    let stderr: String = refusal_words(&ran).chars().take(LOGGED_STDERR).collect();
    eprintln!(
        "ns ui: ns {verb} refused in {} (exit {}): {stderr}",
        project.display(),
        ran.code
            .map_or_else(|| "signal".to_owned(), |c| c.to_string())
    );
    Err(VerbError::Refused {
        code: ran.code,
        stderr,
    })
}

#[cfg(test)]
mod tests {
    use super::{reason, refusal_words, Ran};

    #[test]
    fn a_note_beside_a_refusal_never_hides_the_refusal() {
        let ran = Ran {
            code: Some(1),
            stdout: "refuse review no candidate is at that place\n".into(),
            stderr: "note: there is no waiting plan named nite; plans: night\n".into(),
        };
        assert_eq!(
            refusal_words(&ran),
            "refuse review no candidate is at that place"
        );
    }

    #[test]
    fn a_refusal_gives_its_reason_and_repair_without_the_verdicts_marks() {
        let said = "explain permissions A prompt could freeze the night.\nrefuse worker codex's own Nightshift copy cannot run a shift\nrepair update Nightshift in codex, then run this again\nrefuse preflight the run was not started\nrepair fix what the preflight named";
        assert_eq!(
            reason(said).as_deref(),
            Some("Codex's own Nightshift copy cannot run a shift. Update Nightshift in codex, then try again.")
        );
        let said = "warn recovery changes are not committed\nrepair commit them first\nrefuse worker the agent ended\nrefuse preflight the run was not started\nrepair fix it";
        assert_eq!(reason(said).as_deref(), Some("The agent ended."));
        let said =
            "refuse branch it is taken\nrepair choose another (--branch), then run this again";
        assert_eq!(
            reason(said).as_deref(),
            Some("It is taken. Choose another, then try again.")
        );
        assert_eq!(reason("thread panicked at src/lib.rs"), None);
        // What only a command line can do is not told in the app.
        for only in crate::verbs::CLI_REPAIRS {
            let said = format!("refuse worker the agent ended\nrepair {only}: ns start-shift");
            assert_eq!(reason(&said).as_deref(), Some("The agent ended."));
        }
    }
}
