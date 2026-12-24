//! Starting a program: detached, after another one, supervised, as an owner's command, or for a bounded time.

use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use super::sys;

use super::{signal, Signal};

/// Start `argv` detached in `dir`: its own session or process group, no terminal, with `env`
/// added, output appended to `out` or dropped without one.
///
/// # Errors
/// The output file could not be opened, or the program not started.
pub fn detach(
    dir: &Path,
    out: Option<&Path>,
    argv: &[String],
    env: &[(&str, &str)],
) -> std::io::Result<Child> {
    let (Some(first), rest) = (argv.first(), argv.get(1..).unwrap_or_default()) else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "detach: no program named",
        ));
    };
    let (stdout, stderr) = match out {
        Some(path) => {
            let log = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)?;
            let err = log.try_clone()?;
            (Stdio::from(log), Stdio::from(err))
        }
        None => (Stdio::null(), Stdio::null()),
    };
    let mut cmd = sys::detached(first, rest);
    cmd.envs(env.iter().copied())
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(stdout)
        .stderr(stderr)
        .spawn()
}

/// Start `argv` detached in `dir` once `pid` has exited, without the variables `unset`.
///
/// # Errors
/// The waiting starter could not be started.
pub fn detach_after(
    pid: u32,
    dir: &Path,
    argv: &[String],
    unset: &[&str],
) -> std::io::Result<Child> {
    let (starter, starter_args) = sys::after(pid, argv);
    let mut cmd = sys::detached(&starter, &starter_args);
    for name in unset {
        cmd.env_remove(name);
    }
    cmd.current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
}

/// The owner's command `text` (a gate, a prepare step, a notification), run by the platform's
/// shell: `sh -c` on Unix with `args` as its positional parameters, PowerShell on Windows, where
/// `args` reach the command only through the environment the caller sets.
#[must_use]
pub fn owner_command(text: &str, args: &[&str]) -> Command {
    sys::owner_command(text, args, false)
}

/// The owner's command `text` with its error stream joined to its output.
#[must_use]
pub fn owner_command_merged(text: &str) -> Command {
    sys::owner_command(text, &[], true)
}

/// Stands for the program's exit status in the `then` of [`supervised`].
pub const EXIT_STATUS: &str = "{exit-status}";

/// What [`supervised`] runs, and what it is given beside its arguments.
#[derive(Clone, Copy, Default)]
pub struct Given<'a> {
    /// What the program's environment gains.
    pub env: &'a [(String, String)],
    /// The variables dropped before it runs.
    pub unset: &'a [&'a str],
    /// The file it reads as its standard input; taken away as the program starts.
    pub input: Option<&'a Path>,
}

/// A trampoline: its command line, and what its own environment holds for the program.
pub struct Supervised {
    pub(super) argv: Vec<String>,
    pub(super) env: Vec<(String, String)>,
}

impl Supervised {
    /// Start it as [`detach`] does.
    ///
    /// # Errors
    /// As [`detach`].
    pub fn detach(&self, dir: &Path, out: &Path) -> std::io::Result<Child> {
        let env: Vec<_> = self.env.iter().map(|(k, v)| (&**k, &**v)).collect();
        detach(dir, Some(out), &self.argv, &env)
    }
}

/// The variable the trampoline is handed the `at`th value of the program's environment in. The
/// process list shows every argument, so a value is never one.
pub(super) fn handed(at: usize) -> String {
    format!("NIGHTSHIFT_HANDED_{at}")
}

/// A trampoline that runs `run` with what it is `given`, then `then` with the exit status in place
/// of [`EXIT_STATUS`], and exits with that status. On Unix the trampoline holds a no-op trap, so a
/// stop that reaches the whole process group still lets it record the program's end; the program
/// itself keeps the default handlers.
#[must_use]
pub fn supervised(run: &[String], given: Given<'_>, then: &[String]) -> Supervised {
    Supervised {
        argv: sys::supervised(run, given, then),
        env: (0..)
            .zip(given.env)
            .map(|(at, (_, value))| (handed(at), value.clone()))
            .collect(),
    }
}

/// Everything a finished command printed: its output, then its errors.
#[must_use]
pub fn all_it_said(out: &Output) -> String {
    [&out.stdout, &out.stderr]
        .map(|part| String::from_utf8_lossy(part))
        .concat()
}

/// How a bounded command ended.
#[derive(Debug)]
pub struct Finished {
    /// The exit code; `None` when a signal or the time limit ended it.
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    /// The output passed its limit, was cut there, and the command was stopped.
    pub cut: bool,
    /// The command ran past its time and was stopped.
    pub timed_out: bool,
}

/// The most of a command's error output a bounded run keeps.
const STDERR_KEPT: usize = 64 * 1024;

/// How often a bounded run checks whether its command has ended.
const WAIT_STEP: std::time::Duration = std::time::Duration::from_millis(20);

/// How long the output of a command that has ended may stay open before it is taken as it is: what
/// the command printed is there at once, and only a program it left running still holds it.
const LEFT_OPEN: std::time::Duration = std::time::Duration::from_secs(2);

/// What a command has printed so far, read by a thread of its own.
struct Heard {
    kept: Arc<Mutex<Vec<u8>>>,
    done: std::sync::mpsc::Receiver<std::io::Result<()>>,
}

impl Heard {
    /// Read at most `limit` bytes of `from`, and say in `over` when there was more.
    fn from(
        from: impl std::io::Read + Send + 'static,
        limit: usize,
        over: Arc<AtomicBool>,
    ) -> Self {
        let kept = Arc::new(Mutex::new(Vec::new()));
        let (tell, done) = std::sync::mpsc::channel();
        let into = Arc::clone(&kept);
        std::thread::spawn(move || {
            // Nobody listens any more once the command's answer was given without the rest.
            let _ = tell.send(read_capped(from, limit, &into, &over));
        });
        Self { kept, done }
    }

    /// Everything it printed, or what it printed until `until` when something still holds its
    /// output open.
    fn until(self, until: std::time::Instant) -> std::io::Result<Vec<u8>> {
        use std::sync::mpsc::RecvTimeoutError;
        let left = until.saturating_duration_since(std::time::Instant::now());
        match self.done.recv_timeout(left) {
            Ok(read) => read?,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                return Err(std::io::Error::other(
                    "a reader of the command's output stopped",
                ))
            }
        }
        Ok(std::mem::take(&mut *locked(&self.kept)))
    }
}

fn locked(kept: &Mutex<Vec<u8>>) -> std::sync::MutexGuard<'_, Vec<u8>> {
    kept.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn read_capped(
    mut from: impl std::io::Read,
    limit: usize,
    into: &Mutex<Vec<u8>>,
    over: &AtomicBool,
) -> std::io::Result<()> {
    let mut chunk = [0_u8; 8192];
    loop {
        let n = match from.read(&mut chunk) {
            Ok(0) => return Ok(()),
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        let mut kept = locked(into);
        let room = limit.saturating_sub(kept.len());
        kept.extend_from_slice(&chunk[..n.min(room)]);
        if n > room {
            over.store(true, Ordering::SeqCst);
            return Ok(());
        }
    }
}

/// How long a program asked to end has to finish what it is in the middle of.
const END_GRACE: std::time::Duration = std::time::Duration::from_secs(5);

/// End `child` without cutting it off: it has `closes` to exit by itself, as a program does once
/// its input closes, then it is asked to, and it is killed only when it does neither. An agent's
/// CLI may be renewing its saved sign-in, which a kill in the middle would lose.
///
/// # Errors
/// The child cannot be waited for or ended.
pub fn end_gently(
    child: &mut std::process::Child,
    closes: std::time::Duration,
) -> std::io::Result<std::process::ExitStatus> {
    if let Some(status) = exited_within(child, closes)? {
        return Ok(status);
    }
    if signal(child.id(), Signal::Term) {
        if let Some(status) = exited_within(child, END_GRACE)? {
            return Ok(status);
        }
    }
    // It may end on its own between the check and the kill.
    if let Err(e) = child.kill() {
        if e.kind() != std::io::ErrorKind::InvalidInput {
            return Err(e);
        }
    }
    child.wait()
}

/// How `child` ends, told once it does: a thread of its own waits for it, so whoever listens can
/// look at other things meanwhile, or stop listening.
#[must_use]
pub fn awaited(
    mut child: std::process::Child,
) -> std::sync::mpsc::Receiver<std::io::Result<std::process::ExitStatus>> {
    let (tell, ended) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        // It is waited for all the same when nobody listens any more.
        let _ = tell.send(child.wait());
    });
    ended
}

/// The status of `child` once it exits, `None` when it has not by `limit`.
fn exited_within(
    child: &mut std::process::Child,
    limit: std::time::Duration,
) -> std::io::Result<Option<std::process::ExitStatus>> {
    let started = std::time::Instant::now();
    loop {
        let status = child.try_wait()?;
        if status.is_some() || started.elapsed() >= limit {
            return Ok(status);
        }
        std::thread::sleep(WAIT_STEP);
    }
}

/// Run `cmd` with no input, keeping at most `limit` bytes of its output, and stop it once it runs
/// past `timeout` or its output passes the limit. A program it leaves running is not waited for.
///
/// # Errors
/// The command cannot be started.
pub fn run_bounded(
    cmd: Command,
    timeout: std::time::Duration,
    limit: usize,
) -> std::io::Result<Finished> {
    run_bounded_on(cmd, None, timeout, limit)
}

/// [`run_bounded`], with `input` on the command's standard input when there is any.
///
/// # Errors
/// The command cannot be started.
pub fn run_bounded_on(
    mut cmd: Command,
    input: Option<Vec<u8>>,
    timeout: std::time::Duration,
    limit: usize,
) -> std::io::Result<Finished> {
    let mut child = cmd
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some((mut pipe, input)) = child.stdin.take().zip(input) {
        // Its output says what a command that did not take all of it made of that.
        std::thread::spawn(move || {
            if let Err(e) = std::io::Write::write_all(&mut pipe, &input) {
                eprintln!("ns: a command did not take its whole input: {e}");
            }
        });
    }
    let cut = Arc::new(AtomicBool::new(false));
    let out = child
        .stdout
        .take()
        .map(|pipe| Heard::from(pipe, limit, Arc::clone(&cut)));
    let err = child
        .stderr
        .take()
        .map(|pipe| Heard::from(pipe, STDERR_KEPT, Arc::default()));
    let started = std::time::Instant::now();
    let mut timed_out = false;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        let over = cut.load(Ordering::SeqCst);
        if over || started.elapsed() > timeout {
            timed_out = !over;
            break end_gently(&mut child, std::time::Duration::ZERO)?;
        }
        std::thread::sleep(WAIT_STEP);
    };
    let until = std::time::Instant::now() + LEFT_OPEN;
    let said = |h: Option<Heard>| h.map_or_else(|| Ok(Vec::new()), |h| h.until(until));
    Ok(Finished {
        code: status.code().filter(|_| !timed_out),
        stdout: said(out)?,
        stderr: said(err)?,
        cut: cut.load(Ordering::SeqCst),
        timed_out,
    })
}

/// Open `url` with the system's own handler: the default browser for a web address.
///
/// # Errors
/// The handler could not be started.
pub fn open_url(url: &str) -> std::io::Result<()> {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer.exe"
    } else {
        "xdg-open"
    };
    Command::new(program)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(drop)
}
