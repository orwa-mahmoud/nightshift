//! An agent's CLI as a child process: its input, output and error streams, and a handle that
//! interrupts it, kills it and waits for its exit. Connectors speak to an agent only through
//! these, so a test plays a recorded agent through the same shape.

use crate::system::process::{Child, Command, Run as _, Stdio};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use crate::system::process::{recorded, signal, start_time, Alive, Signal};

/// How often a wait looks whether the agent has exited.
const WAIT_STEP: Duration = Duration::from_millis(20);

/// The folder in the app's own that names the agents now at work, a file for each by its process id.
const ROLL: &str = "agents";
static KEPT: OnceLock<PathBuf> = OnceLock::new();

/// A process as a record names it: its id and when it started, so another that took the id over is
/// never mistaken for it.
fn named(pid: u32) -> String {
    let pid = pid.to_string();
    let start = start_time(&pid);
    format!("{pid} {start}")
}

/// Whether the process a record's line names still runs.
fn runs(line: &str) -> bool {
    line.split_once(' ')
        .is_some_and(|(pid, start)| !start.is_empty() && recorded(pid, start) == Alive::Yes)
}

/// This app as a record names it.
pub fn this_app() -> &'static str {
    static NAMED: OnceLock<String> = OnceLock::new();
    NAMED.get_or_init(|| named(crate::system::env::process_id()))
}

/// Whether the app a record names still runs.
#[must_use]
pub fn app_runs(app: &str) -> bool {
    runs(app)
}

/// The agents on a roll: each one's record, and as it names them, the agent and its app.
fn on_roll(roll: &Path) -> impl Iterator<Item = (PathBuf, String, String)> {
    crate::system::fs::read_dir(roll)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| {
            let text = crate::system::fs::read_to_string(entry.path()).unwrap_or_default();
            let mut lines = text.lines().map(str::to_owned);
            let mut next = || lines.next().unwrap_or_default();
            (entry.path(), next(), next())
        })
}

/// Keep the agents this app starts on a roll in `app_folder`, and end those an app that is gone
/// left behind: an agent may go on after the app it spoke with has closed. One told to end stays
/// on the roll until a later start of the app finds it gone.
pub fn keep_in(app_folder: &Path) {
    let roll = app_folder.join(ROLL);
    for (record, agent, app) in on_roll(&roll) {
        if runs(&app) {
            continue;
        }
        if !runs(&agent) {
            strike(&record);
            continue;
        }
        let pid = agent.split(' ').next().and_then(|p| p.parse().ok());
        if !pid.is_some_and(|p| signal(p, Signal::Term)) {
            eprintln!("ns ui: the agent process {agent} of an app that is gone could not be ended");
        }
    }
    if KEPT.set(roll).is_err() {
        eprintln!("ns ui: the roll of agents is already kept");
    }
}

/// Whether an agent `app` started is still at work, as the roll in `app_folder` says; for an app
/// that no record names, any agent that another app than this one started.
#[must_use]
pub fn agent_at_work(app_folder: &Path, app: Option<&str>) -> bool {
    on_roll(&app_folder.join(ROLL)).any(|(_, agent, its_app)| {
        app.map_or_else(|| its_app != this_app(), |a| a == its_app) && runs(&agent)
    })
}

/// Take an agent off the roll.
fn strike(record: &Path) {
    if let Err(e) = crate::system::fs::remove_file(record) {
        if e.kind() != std::io::ErrorKind::NotFound {
            eprintln!("ns ui: {} was not removed: {e}", record.display());
        }
    }
}

/// Put the agent `pid` on the roll, when one is kept.
fn enter(pid: u32) -> Option<PathBuf> {
    let roll = KEPT.get()?;
    let record = roll.join(pid.to_string());
    let text = format!("{}\n{}\n", named(pid), this_app());
    match crate::system::fs::create_dir_all(roll)
        .and_then(|()| crate::system::fs::write(&record, text))
    {
        Ok(()) => Some(record),
        Err(e) => {
            eprintln!("ns ui: {} was not written: {e}", record.display());
            None
        }
    }
}

/// Stops and waits for an agent process.
pub trait Control: Send + Sync {
    /// Ask it to stop and let it clean up.
    fn terminate(&self);
    /// End it now.
    fn kill(&self);
    /// Wait for it to exit; its exit code, `None` when a signal ended it.
    fn wait(&self) -> Option<i32>;
}

/// A started agent.
pub struct Pipes {
    pub stdin: Box<dyn Write + Send>,
    pub stdout: Box<dyn Read + Send>,
    pub stderr: Box<dyn Read + Send>,
    pub control: Box<dyn Control>,
}

struct Process {
    child: Mutex<Child>,
    pid: u32,
    /// Its place on the roll of agents, until it has exited.
    record: Option<PathBuf>,
}

impl Control for Process {
    fn terminate(&self) {
        if !signal(self.pid, Signal::Term) {
            self.kill();
        }
    }

    fn kill(&self) {
        if let Ok(mut child) = self.child.lock() {
            // A process that already exited cannot be killed; its wait answers.
            if let Err(e) = child.kill() {
                if e.kind() != std::io::ErrorKind::InvalidInput {
                    eprintln!(
                        "ns ui: the agent process {} could not be ended: {e}",
                        self.pid
                    );
                }
            }
        }
    }

    fn wait(&self) -> Option<i32> {
        // The lock is let go between looks, so a stop can end the process while this waits.
        loop {
            let looked = self.child.lock().ok().map(|mut child| child.try_wait());
            match looked {
                Some(Ok(Some(status))) => {
                    if let Some(record) = &self.record {
                        strike(record);
                    }
                    return status.code();
                }
                Some(Ok(None)) => crate::system::clock::sleep(WAIT_STEP),
                Some(Err(e)) => {
                    eprintln!(
                        "ns ui: waiting for the agent process {} failed: {e}",
                        self.pid
                    );
                    return None;
                }
                None => return None,
            }
        }
    }
}

/// Start `command` with `args` in `cwd`, with `env` added to this process's environment and the
/// variables `unset` names left out of it. `command` is started as the entry point the discovery
/// found for it.
///
/// # Errors
/// The command cannot be started, or starts without its pipes.
pub fn spawn(
    command: &str,
    args: &[String],
    cwd: &Path,
    env: &[(String, String)],
    unset: &[String],
) -> Result<Pipes, String> {
    let mut cmd = Command::new(crate::system::process::invocable(command));
    cmd.args(args)
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for name in unset {
        cmd.env_remove(name);
    }
    for (k, v) in env {
        cmd.env(k, v);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("{command} could not start: {e}"))?;
    let (Some(stdin), Some(stdout), Some(stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        return Err(format!("{command} started without its pipes"));
    };
    let pid = child.id();
    Ok(Pipes {
        stdin: Box::new(stdin),
        stdout: Box::new(stdout),
        stderr: Box::new(stderr),
        control: Box::new(Process {
            child: Mutex::new(child),
            pid,
            record: enter(pid),
        }),
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::{agent_at_work, keep_in, named, this_app, ROLL};

    #[test]
    fn an_agent_left_by_an_app_that_is_gone_is_ended_and_one_of_a_living_app_is_not() {
        let folder = std::env::temp_dir().join(format!("ns-roll-{}", std::process::id()));
        let roll = folder.join(ROLL);
        std::fs::create_dir_all(&roll).expect("a folder");
        let sleeper = || {
            std::process::Command::new("sleep")
                .arg("60")
                .spawn()
                .expect("a process")
        };
        let (mut left, mut kept) = (sleeper(), sleeper());
        let enter = |name: &str, agent: u32, app: &str| {
            let record = roll.join(name);
            std::fs::write(&record, format!("{}\n{app}\n", named(agent))).expect("written");
            record
        };
        let gone_app = "999999 Thu Jan  1 00:00:00 1970";
        let gone = enter("left", left.id(), gone_app);
        let held = enter("kept", kept.id(), this_app());
        assert!(agent_at_work(&folder, Some(gone_app)) && agent_at_work(&folder, None));
        keep_in(&folder);
        assert!(!left.wait().expect("it ended").success());
        assert!(!agent_at_work(&folder, Some(gone_app)) && !agent_at_work(&folder, None));
        assert!(agent_at_work(&folder, Some(this_app())));
        // The next start finds the ended one gone and takes it off the roll.
        keep_in(&folder);
        assert!(!gone.exists() && held.exists());
        assert!(kept.try_wait().expect("looked").is_none());
        kept.kill().expect("ended");
        kept.wait().expect("reaped");
        std::fs::remove_dir_all(&folder).expect("cleaned");
    }
}
