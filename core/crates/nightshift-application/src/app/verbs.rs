//! The plugin's own verbs, run for the app: the located plugin copy's core with `dispatch`, as its
//! `runtime/ns` launcher runs it, so a change the app asks for is written by the same code a
//! person's `ns` would run.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use super::plugin;

/// How long one verb may run before it is stopped.
const VERB_TIMEOUT: Duration = Duration::from_secs(60);
/// The most of a verb's output the app reads.
const OUTPUT_LIMIT: usize = 16 * 1024 * 1024;
/// The most of a refused verb's error output the log keeps.
const LOGGED_STDERR: usize = 2_000;
/// Bindings of a conversation that would steer a verb at another project or run; every call names
/// its project itself.
const SESSION_BINDINGS: [&str; 5] = [
    "NIGHTSHIFT_WORKSPACE",
    "NIGHTSHIFT_RUN",
    "CLAUDE_PROJECT_DIR",
    "CODEX_PROJECT_DIR",
    "CURSOR_PROJECT_DIR",
];

/// Why a verb did not do what was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerbError {
    /// No plugin copy with a core is installed.
    PluginMissing,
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

/// Run `ns <args>` in `project` with `env` added, and answer what it printed whatever its exit.
///
/// # Errors
/// No plugin copy is installed, or the verb could not start or ran past its time.
pub fn run(project: &Path, args: &[String], env: &[(String, String)]) -> Result<Ran, VerbError> {
    let installed = plugin::locate().ok_or(VerbError::PluginMissing)?;
    let core =
        nightshift_infra::plugin::core_exe(&installed.root).ok_or(VerbError::PluginMissing)?;
    let mut cmd = Command::new(core);
    cmd.arg("dispatch").args(args).current_dir(project);
    for name in SESSION_BINDINGS {
        cmd.env_remove(name);
    }
    cmd.env("NIGHTSHIFT_PLUGIN_ROOT", &installed.root);
    for (k, v) in env {
        cmd.env(k, v);
    }
    let verb = args.first().map_or("", String::as_str);
    let done =
        nightshift_infra::process::run_bounded(cmd, VERB_TIMEOUT, OUTPUT_LIMIT).map_err(|e| {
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
            VERB_TIMEOUT.as_secs(),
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

/// What a refused verb said: its error output, else the `refuse`, `explain` and `repair` verdicts it
/// printed.
fn refusal_words(ran: &Ran) -> String {
    if !ran.stderr.trim().is_empty() {
        return ran.stderr.clone();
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
    let ran = run(project, args, env)?;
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
