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

/// Start `argv` detached in `dir`: its own session where the system can give one, no terminal,
/// output appended to `out`. The returned child is the program itself, once `nohup` and the
/// session starter have exec'd into it.
///
/// # Errors
/// The output file could not be opened, or the program not started.
pub fn detach(
    dir: &std::path::Path,
    out: &std::path::Path,
    argv: &[String],
) -> std::io::Result<std::process::Child> {
    use std::process::{Command, Stdio};
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(out)?;
    let err = log.try_clone()?;
    let mut cmd = Command::new("nohup");
    if crate::hosts::on_path("perl").is_some() {
        cmd.args([
            "perl",
            "-MPOSIX",
            "-e",
            "POSIX::setsid(); exec @ARGV or die \"exec: $!\\n\"",
        ]);
    } else if crate::hosts::on_path("setsid").is_some() {
        cmd.arg("setsid");
    } else {
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt as _;
            cmd.process_group(0);
        }
    }
    cmd.args(argv)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(log)
        .stderr(err)
        .spawn()
}

/// The nearest process named `wanted`, starting at `from` and climbing at most six parents, as
/// `ps` sees it: the host process every hook of a conversation descends from. `None` without
/// `ps`, past the first process, or when none of them is named that.
#[must_use]
pub fn ancestor(wanted: &str, from: u32) -> Option<String> {
    const CLIMB: usize = 6;
    let mut pid = from.to_string();
    for _ in 0..CLIMB {
        if pid.is_empty()
            || !pid.bytes().all(|b| b.is_ascii_digit())
            || pid.parse::<u64>().ok()? <= 1
        {
            return None;
        }
        let comm = ps_field(&pid, "comm=")?;
        if comm.rsplit('/').next() == Some(wanted) {
            return Some(pid);
        }
        pid = ps_field(&pid, "ppid=")?
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
    }
    None
}

fn ps_field(pid: &str, field: &str) -> Option<String> {
    ps_text(pid, &["-o", field])
}

/// What `ps <args> -p <pid>` prints, trailing line breaks removed, when it succeeds.
#[must_use]
pub fn ps_text(pid: &str, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new("ps")
        .args(args)
        .args(["-p", pid])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    out.status.success().then(|| {
        String::from_utf8_lossy(&out.stdout)
            .trim_end_matches('\n')
            .to_owned()
    })
}

/// A process's working folder: `/proc` first, then `lsof`; `None` when neither can answer.
#[must_use]
pub fn cwd(pid: &str) -> Option<String> {
    if !pid.bytes().all(|b| b.is_ascii_digit()) || pid.is_empty() {
        return None;
    }
    if let Ok(p) = std::fs::read_link(format!("/proc/{pid}/cwd")) {
        return Some(p.display().to_string());
    }
    let out = std::process::Command::new("lsof")
        .args(["-a", "-p", pid, "-d", "cwd", "-Fn"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .find_map(|l| l.strip_prefix('n').map(str::to_owned))
}

/// The pids of processes named exactly `name`, as `pgrep -x` finds them; `None` without `pgrep`.
#[must_use]
pub fn named(name: &str) -> Option<Vec<String>> {
    let out = std::process::Command::new("pgrep")
        .args(["-x", name])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    Some(
        String::from_utf8_lossy(&out.stdout)
            .split_whitespace()
            .map(str::to_owned)
            .collect(),
    )
}
