//! Processes the runtime recorded: is a pid alive, and is it still the process that was recorded,
//! by its start time.

use std::process::{Command, Stdio};

/// What a liveness check found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alive {
    Yes,
    No,
    /// The pid is not a number.
    Invalid,
    /// The check could not tell (a process of another user, say).
    Unknown,
}

/// Whether a process with this id is running.
#[must_use]
pub fn pid_alive(pid: &str) -> Alive {
    if pid.is_empty() || !pid.bytes().all(|b| b.is_ascii_digit()) {
        return Alive::Invalid;
    }
    let Ok(out) = Command::new("kill")
        .args(["-0", pid])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .output()
    else {
        return Alive::Unknown;
    };
    if out.status.success() {
        return Alive::Yes;
    }
    let err = String::from_utf8_lossy(&out.stderr).to_lowercase();
    if err.contains("no such process") {
        Alive::No
    } else {
        Alive::Unknown
    }
}

/// The start time `ps` reports for a process, trimmed, or empty.
#[must_use]
pub fn start_time(pid: &str) -> String {
    Command::new("ps")
        .args(["-o", "lstart=", "-p", pid])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default()
}

/// Whether `pid` is alive and, when a start time was recorded and `ps` can answer, still the
/// process that started then.
#[must_use]
pub fn recorded(pid: &str, start: &str) -> Alive {
    let alive = pid_alive(pid);
    if alive != Alive::Yes || start.is_empty() {
        return alive;
    }
    let now = start_time(pid);
    if now.is_empty() || now == start {
        Alive::Yes
    } else {
        Alive::No
    }
}
