//! An agent's CLI as a child process: its input, output and error streams, and a handle that
//! interrupts it, kills it and waits for its exit. Connectors speak to an agent only through
//! these, so a test plays a recorded agent through the same shape.

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

/// How often a wait looks whether the agent has exited.
const WAIT_STEP: Duration = Duration::from_millis(20);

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
}

impl Control for Process {
    fn terminate(&self) {
        if !crate::process::signal(self.pid, crate::process::Signal::Term) {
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
                Some(Ok(Some(status))) => return status.code(),
                Some(Ok(None)) => std::thread::sleep(WAIT_STEP),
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
    let mut cmd = Command::new(crate::hosts::invocable(command));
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
        }),
    })
}
