//! Signing an agent's CLI in from the app: its own sign-in command, started by a person's click.
//! The command opens the browser and keeps what comes of it. The app never sees a password, a code
//! or a token; it learns only whether the command is at work, ended well or said why it did not.

use crate::system::fs;
use crate::system::process::{Child, Command, Run as _, Stdio};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::Duration;

use serde_json::{json, Value};

use crate::host::hosts;

use super::contract::value;

/// How long a person has to finish in the browser before the command is ended.
const LIMIT: Duration = Duration::from_mins(10);
const LOOK: Duration = Duration::from_millis(500);
/// How long a command that is asked to end has, so a sign-in it is saving is not cut off.
const GRACE: Duration = Duration::from_secs(5);
/// The most of the command's last line the app shows.
const SAID: usize = 300;

/// How the last sign-in of an agent stands.
enum Standing {
    Running,
    /// The command ended without signing in, and its last line.
    Failed(Option<String>),
}

/// Each agent and account of it whose sign-in was started from the app and did not end well yet.
static STARTED: LazyLock<Mutex<HashMap<(String, String), Standing>>> =
    LazyLock::new(Mutex::default);

fn note(on: &(String, String), standing: Option<Standing>) {
    let mut all = STARTED.lock().unwrap_or_else(PoisonError::into_inner);
    match standing {
        Some(standing) => all.insert(on.clone(), standing),
        None => all.remove(on),
    };
}

/// The CLI of `host` and the arguments that sign it in; `None` for a CLI with no such command.
fn command_of(host: &str) -> Option<(String, String)> {
    let args = hosts::field(host, "LOGIN_ARGS").filter(|v| !v.is_empty())?;
    let cli = crate::host::cli::of(host);
    (!cli.is_empty()).then_some((cli, args))
}

/// Whether a sign-in of `host`, started from the app, is still open.
pub(super) fn running(host: &str) -> bool {
    let all = STARTED.lock().unwrap_or_else(PoisonError::into_inner);
    all.iter()
        .any(|((on, _), standing)| on == host && matches!(standing, Standing::Running))
}

/// How signing `host` in on `connection` stands, as the contract's `AgentSignIn`.
pub(super) fn standing(host: &str, connection: &str) -> Value {
    let all = STARTED.lock().unwrap_or_else(PoisonError::into_inner);
    let (state, said) = match all.get(&(host.to_owned(), connection.to_owned())) {
        None => ("idle", None),
        Some(Standing::Running) => ("running", None),
        Some(Standing::Failed(said)) => ("failed", said.clone()),
    };
    json!({
        "startable": command_of(host).is_some(),
        "state": value("SIGN_IN_RUNS", state),
        "said": said,
    })
}

/// Start `host`'s own sign-in with `env` for its `connection`, and return at once: `done` is called
/// when it has ended well. One already at work goes on.
///
/// # Errors
/// The CLI has no sign-in command, or it could not start.
pub(super) fn start(
    host: &'static str,
    connection: &str,
    env: &[(String, String)],
    done: fn(&str, &str),
) -> Result<(), String> {
    let on = (host.to_owned(), connection.to_owned());
    let (cli, args) = command_of(host).ok_or("its CLI has no command that signs it in")?;
    {
        let mut all = STARTED.lock().unwrap_or_else(PoisonError::into_inner);
        if matches!(all.get(&on), Some(Standing::Running)) {
            return Ok(());
        }
        all.insert(on.clone(), Standing::Running);
    }
    let printed = crate::system::env::temp_dir().join(format!(
        "nightshift-sign-in-{}",
        crate::crew::worker::new_uuid()
    ));
    let child = match launch(&cli, &args, env, &printed) {
        Ok(child) => child,
        Err(why) => {
            note(&on, Some(Standing::Failed(Some(why.clone()))));
            return Err(why);
        }
    };
    std::thread::spawn(move || {
        let ended = wait(child);
        if ended {
            note(&on, None);
            done(&on.0, &on.1);
        } else {
            let said = last_line(&printed);
            eprintln!(
                "ns ui: signing {host} in did not finish: {}",
                said.as_deref().unwrap_or("it said nothing")
            );
            note(&on, Some(Standing::Failed(said)));
        }
        if let Err(e) = fs::remove_file(&printed) {
            eprintln!("ns ui: {} was not removed: {e}", printed.display());
        }
    });
    Ok(())
}

fn launch(
    cli: &str,
    args: &str,
    env: &[(String, String)],
    printed: &Path,
) -> Result<Child, String> {
    let failed = |e: std::io::Error| format!("{cli} {args} could not start: {e}");
    let out = fs::File::create(printed).map_err(failed)?;
    let err = out.try_clone().map_err(failed)?;
    let mut command = Command::new(crate::system::process::invocable(cli));
    command
        .args(args.split_whitespace())
        .envs(env.iter().map(|(k, v)| (k, v)))
        .current_dir(crate::project::paths::home().unwrap_or_else(|| PathBuf::from(".")))
        // Held open while it runs: some ask for a pasted code, and end when nobody could answer.
        .stdin(Stdio::piped())
        .stdout(out)
        .stderr(err);
    for name in super::connectors::session_marks() {
        command.env_remove(name);
    }
    command.spawn().map_err(failed)
}

/// Whether the command ended well within the time a person has.
fn wait(mut child: Child) -> bool {
    let until = crate::system::clock::instant() + LIMIT;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) if crate::system::clock::instant() < until => {
                crate::system::clock::sleep(LOOK);
            }
            Ok(None) => {
                if let Err(e) = crate::system::process::end_gently(&mut child, GRACE) {
                    eprintln!("ns ui: a sign-in nobody finished could not be ended: {e}");
                }
                return false;
            }
            Err(e) => {
                eprintln!("ns ui: a sign-in could not be waited for: {e}");
                return false;
            }
        }
    }
}

/// The last line the command printed, without its links: a sign-in link is good for one browser.
fn last_line(printed: &Path) -> Option<String> {
    let bytes = fs::read(printed).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let line = text
        .lines()
        .map(str::trim)
        .rfind(|l| !l.is_empty() && !l.contains("://"))?;
    Some(line.chars().take(SAID).collect())
}
