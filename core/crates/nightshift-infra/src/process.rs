//! The one place the core asks the system about processes and starts them: is a pid alive and
//! still the process that was recorded, what runs under it, how to stop it, and how to start a
//! program detached or run an owner's command. Every other module goes through these functions,
//! so the platform split lives here alone: `ps`, `kill`, `lsof` and `sh` on Unix, with Linux's own
//! files where `ps` is not installed; on Windows the system's process list, CIM (`Win32_Process`)
//! for command lines, `taskkill` and PowerShell.

use std::collections::HashMap;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, LazyLock};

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

/// How to ask a process to end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    /// Ask it to stop and let it clean up.
    Term,
    /// End it now.
    Kill,
}

/// One process in the system's table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub pid: u32,
    pub parent: u32,
    /// CPU time used so far, in hundredths of a second, when the system reports it.
    pub cpu: Option<i64>,
    /// Resident memory, in bytes, when the system reports it.
    pub memory: Option<u64>,
    /// How long ago it started, in seconds, when the system reports it.
    pub age: Option<i64>,
    /// The program's name, without its folder or a Windows `.exe`.
    pub name: String,
}

fn numeric(pid: &str) -> bool {
    !pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit())
}

/// A program name as the process table gives it, reduced to the program itself.
fn program(raw: &str) -> String {
    let base = raw.trim().rsplit(['/', '\\']).next().unwrap_or("");
    match Path::new(base).extension() {
        Some(ext) if ext.eq_ignore_ascii_case("exe") && base.len() > 4 => {
            base[..base.len() - 4].to_owned()
        }
        _ => base.to_owned(),
    }
}

/// Whether a process with this id is running.
#[must_use]
pub fn pid_alive(pid: &str) -> Alive {
    if !numeric(pid) {
        return Alive::Invalid;
    }
    sys::alive(pid)
}

/// The start time the system reports for a process, trimmed, or empty.
#[must_use]
pub fn start_time(pid: &str) -> String {
    if !numeric(pid) {
        return String::new();
    }
    sys::start_time(pid)
}

/// Whether an agent's sandbox has process ids of its own on this system, so that a command inside is
/// told that a process outside is gone. Elsewhere it is told that it may not ask.
pub const SANDBOX_HAS_OWN_PIDS: bool = cfg!(target_os = "linux");

/// Whether `pid` is alive and, when a start time was recorded and the system can answer, still
/// the process that started then.
#[must_use]
pub fn recorded(pid: &str, start: &str) -> Alive {
    let alive = pid_alive(pid);
    if alive != Alive::Yes || start.is_empty() {
        return alive;
    }
    still(pid, start, &start_time(pid))
}

/// Whether the running `pid`, which began at `now`, is the process recorded as begun at `start`.
fn still(pid: &str, start: &str, now: &str) -> Alive {
    if now.is_empty() || now == start || sys::earlier_start_times(pid).any(|said| said == start) {
        Alive::Yes
    } else {
        Alive::No
    }
}

/// What one listing says of a process: what [`pid_alive`] answers of it, and its [`start_time`].
type Listed = (Alive, String);
/// Every process by its id; `None` where the system gives no such listing.
type Listing = Option<HashMap<u32, Listed>>;

/// Whether recorded processes still run, for an answer that asks about many: each asked of the
/// system as the question comes up, or all of them answered from one listing.
#[derive(Clone, Default)]
pub struct Processes(Option<Arc<LazyLock<Listing>>>);

impl Processes {
    /// The processes as one listing has them, read at the first question. Where the system gives
    /// none, or answers without a program being started, each is still asked about on its own.
    #[must_use]
    pub fn listed_once() -> Self {
        Self(Some(Arc::new(LazyLock::new(sys::listing))))
    }

    /// Whether the answers come from one listing.
    #[must_use]
    pub fn are_listed(&self) -> bool {
        self.0.is_some()
    }

    /// What the listing says of `pid`. One it does not name may have started since, so the system is
    /// asked about it on its own.
    fn found(&self, pid: &str) -> Option<&Listed> {
        let pid: u32 = pid.parse().ok()?;
        LazyLock::force(self.0.as_deref()?).as_ref()?.get(&pid)
    }

    /// As [`pid_alive`].
    #[must_use]
    pub fn alive(&self, pid: &str) -> Alive {
        self.found(pid)
            .map_or_else(|| pid_alive(pid), |(alive, _)| *alive)
    }

    /// As [`recorded`].
    #[must_use]
    pub fn recorded(&self, pid: &str, start: &str) -> Alive {
        match self.found(pid) {
            None => recorded(pid, start),
            Some((Alive::Yes, now)) if !start.is_empty() => still(pid, start, now),
            Some((alive, _)) => *alive,
        }
    }
}

/// Whether the sandbox this command runs in hides if the process recorded as `pid` still lives.
#[must_use]
pub fn hidden(pid: &str, start: &str) -> bool {
    crate::hosts::sandbox().is_some()
        && match recorded(pid, start) {
            Alive::Unknown => true,
            Alive::No => SANDBOX_HAS_OWN_PIDS,
            Alive::Yes | Alive::Invalid => false,
        }
}

/// Whether the process `pid` runs, or may run where this command cannot see it.
#[must_use]
pub fn may_run(pid: &str) -> bool {
    matches!(pid_alive(pid), Alive::Yes | Alive::Unknown) || hidden(pid, "")
}

/// When a process started, in UNIX seconds, to the second or so; `None` when the system cannot say.
#[must_use]
pub fn started(pid: &str) -> Option<i64> {
    numeric(pid).then(|| sys::started(pid)).flatten()
}

/// Windows PowerShell, from the system folder every Windows install keeps it in, so a `PATH`
/// without it still finds it; the bare name, found on `PATH`, when `SystemRoot` is not set.
#[must_use]
pub fn windows_powershell() -> String {
    std::env::var_os("SystemRoot").map_or_else(
        || "powershell.exe".to_owned(),
        |root| {
            std::path::Path::new(&root)
                .join(r"System32\WindowsPowerShell\v1.0\powershell.exe")
                .display()
                .to_string()
        },
    )
}

/// Windows PowerShell, started without the module path of the PowerShell that started this
/// process: PowerShell 7 puts its own modules on `PSModulePath`, and Windows PowerShell then fails
/// to load the ones it ships, `Get-FileHash` among them. Without it, Windows PowerShell uses its own.
#[must_use]
pub fn windows_powershell_command() -> Command {
    let mut cmd = Command::new(windows_powershell());
    cmd.env_remove("PSModulePath");
    cmd
}

/// Keep this process's standard input, output and error from passing to the processes it starts,
/// past the copies each one is given. On Windows every inheritable handle goes to each process
/// started, so a worker started two levels down would hold the first one's output open and keep
/// whoever reads it waiting; elsewhere nothing changes.
pub fn keep_own_handles() {
    #[cfg(windows)]
    sys::keep_own_handles();
}

/// The POSIX shell `name`, such as `bash`: on Windows the one Git for Windows keeps beside `git`,
/// since Windows finds `System32\bash.exe`, the WSL launcher, before `PATH`; elsewhere, or when
/// no Git for Windows is found, the name as `PATH` finds it.
#[must_use]
pub fn posix_shell(name: &str) -> std::path::PathBuf {
    let beside_git = || {
        let git = crate::hosts::on_path("git")?;
        git.ancestors()
            .skip(1)
            .map(|dir| dir.join("bin").join(format!("{name}.exe")))
            .find(|shell| shell.is_file())
    };
    cfg!(windows)
        .then(beside_git)
        .flatten()
        .or_else(|| crate::hosts::on_path(name))
        .unwrap_or_else(|| std::path::PathBuf::from(name))
}

/// A Windows file time, 100-nanosecond ticks since 1601, as the process list writes a start:
/// UTC, round trip, to the microsecond.
#[cfg(any(windows, test))]
fn filetime_text(ticks: u64) -> String {
    let micros = ticks % FILETIME_SECOND / 10;
    chrono::DateTime::from_timestamp(filetime_epoch(ticks), 0).map_or_else(String::new, |at| {
        format!("{}.{micros:06}0Z", at.format("%Y-%m-%dT%H:%M:%S"))
    })
}

/// One second in the ticks of a Windows file time.
#[cfg(any(windows, test))]
const FILETIME_SECOND: u64 = 10_000_000;

/// A Windows file time in UNIX seconds.
#[cfg(any(windows, test))]
fn filetime_epoch(ticks: u64) -> i64 {
    const UNIX_FROM_1601: i64 = 11_644_473_600;
    i64::try_from(ticks / FILETIME_SECOND).unwrap_or(i64::MAX) - UNIX_FROM_1601
}

/// A process's parent id; `None` when the system cannot say.
#[must_use]
pub fn parent(pid: &str) -> Option<String> {
    numeric(pid).then(|| sys::parent(pid)).flatten()
}

/// A process's full command line; `None` when the system cannot say.
#[must_use]
pub fn command_line(pid: &str) -> Option<String> {
    numeric(pid).then(|| sys::command_line(pid)).flatten()
}

/// A process's working folder; `None` when the system cannot say (Windows does not tell another
/// process's working folder without native calls).
#[must_use]
pub fn cwd(pid: &str) -> Option<String> {
    numeric(pid).then(|| sys::cwd(pid)).flatten()
}

/// A process with a folder as its working folder, or a file in it open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inside {
    pub pid: u32,
    pub name: String,
}

impl std::fmt::Display for Inside {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} (process {})", self.name, self.pid)
    }
}

/// The processes at work inside `folder`, this one left out. Windows does not tell another
/// process's folder and answers none, and refuses to move or remove a folder one works in.
///
/// # Errors
/// The system cannot list what processes have open.
pub fn inside(folder: &std::path::Path) -> Result<Vec<Inside>, String> {
    let folder = std::fs::canonicalize(folder)
        .map_err(|e| format!("{} cannot be opened: {e}", folder.display()))?;
    let mut found = sys::inside(&folder)?;
    found.retain(|one| one.pid != std::process::id());
    found.sort_by_key(|one| one.pid);
    found.dedup_by_key(|one| one.pid);
    Ok(found)
}

/// This process and every one it descends from; only itself when the table cannot be read.
#[must_use]
pub fn line() -> Vec<u32> {
    let own = std::process::id();
    let rows = table().unwrap_or_default();
    let above = parents(&rows, own).into_iter().map(|r| r.pid);
    std::iter::once(own)
        .chain(above.filter(|up| *up > 1))
        .collect()
}

/// The pids of processes whose program is exactly `name`; `None` when the table cannot be read.
#[must_use]
pub fn named(name: &str) -> Option<Vec<String>> {
    sys::named(name)
}

/// Every process with its parent, CPU time, memory, age and program; `None` when the table cannot
/// be read.
#[must_use]
pub fn table() -> Option<Vec<Row>> {
    sys::table().filter(|rows| !rows.is_empty())
}

/// How much older than its parent a process can read: both ages are whole seconds.
const AGE_SLACK: i64 = 1;

/// Whether `child` was started by `parent`. Windows keeps the id of a parent that ended, and may
/// give it to another program since: a process older than the one with that id is not its child.
fn started_by(child: &Row, parent: &Row) -> bool {
    child.parent == parent.pid
        && child.pid != parent.pid
        && child
            .age
            .zip(parent.age)
            .is_none_or(|(child, parent)| child <= parent + AGE_SLACK)
}

/// The processes of `table` that `pid` descends from, nearest first: each one [`started_by`] tells
/// from a later program with the same id. Empty when the table does not hold `pid`.
#[must_use]
pub fn parents(table: &[Row], pid: u32) -> Vec<&Row> {
    let Some(mut child) = table.iter().find(|r| r.pid == pid) else {
        return Vec::new();
    };
    let mut above: Vec<&Row> = Vec::new();
    while let Some(up) = table.iter().find(|r| started_by(child, r)) {
        if up.pid == pid || above.iter().any(|seen| seen.pid == up.pid) {
            break;
        }
        above.push(up);
        child = up;
    }
    above
}

/// The processes of `table` with the ids `roots`, each once, then every one below them.
#[must_use]
pub fn tree<'a>(table: &'a [Row], roots: &[u32]) -> Vec<&'a Row> {
    let mut found: Vec<&Row> = table
        .iter()
        .filter(|row| roots.contains(&row.pid))
        .collect();
    let mut next = 0;
    while let Some(parent) = found.get(next).copied() {
        next += 1;
        for row in table.iter().filter(|row| started_by(row, parent)) {
            if !found.iter().any(|known| known.pid == row.pid) {
                found.push(row);
            }
        }
    }
    found
}

/// Every process with its full command line; `None` when the table cannot be read.
#[must_use]
pub fn commands() -> Option<Vec<(u32, String)>> {
    sys::commands()
}

/// The nearest process named `wanted`, starting at `from` and climbing at most six parents: the
/// host process every hook of a conversation descends from. `None` past the first process, when
/// the system cannot say, or when none of them is named that.
#[must_use]
pub fn ancestor(wanted: &str, from: u32) -> Option<String> {
    ancestor_named(&[wanted], from)
}

/// [`ancestor`], under any of the names `wanted`. The hook before every tool call climbs here, so
/// it asks the way that is quickest on this system.
#[must_use]
pub fn ancestor_named(wanted: &[&str], from: u32) -> Option<String> {
    const CLIMB: usize = 6;
    let step = sys::climbing();
    let mut pid = from;
    for _ in 0..CLIMB {
        let (parent, name) = step(pid).filter(|_| pid > 1)?;
        if wanted.contains(&name.as_str()) {
            return Some(pid.to_string());
        }
        pid = parent;
    }
    None
}

/// Ask `pid` to end. `true` when the request was delivered.
#[must_use]
pub fn signal(pid: u32, how: Signal) -> bool {
    pid > 1 && sys::signal(pid, how)
}

/// Ask `pid` to end with everything it started: its process group on Unix (the pid alone when it
/// leads none), its process tree on Windows. `true` when the request was delivered.
#[must_use]
pub fn end_group(pid: u32, how: Signal) -> bool {
    pid > 1 && sys::end_group(pid, how)
}

/// Whether a running `pid` has in fact finished and waits only to be reaped.
#[must_use]
pub fn finished(pid: &str) -> bool {
    numeric(pid) && sys::finished(pid)
}

/// The name of signal `n`, as the system's `kill -l` gives it; empty where processes end without
/// signals.
#[must_use]
pub fn signal_name(n: i32) -> String {
    sys::signal_name(n)
}

/// The operating system's name, as `uname -s` prints it on Unix.
#[must_use]
pub fn system_name() -> String {
    sys::system_name()
}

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
    argv: Vec<String>,
    env: Vec<(String, String)>,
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
fn handed(at: usize) -> String {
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

fn read_capped(
    mut from: impl std::io::Read,
    limit: usize,
    over: &std::sync::atomic::AtomicBool,
) -> std::io::Result<Vec<u8>> {
    let mut kept = Vec::new();
    let mut chunk = [0_u8; 8192];
    loop {
        let n = match from.read(&mut chunk) {
            Ok(0) => return Ok(kept),
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        let room = limit.saturating_sub(kept.len());
        kept.extend_from_slice(&chunk[..n.min(room)]);
        if n > room {
            over.store(true, std::sync::atomic::Ordering::SeqCst);
            return Ok(kept);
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
/// past `timeout` or its output passes the limit.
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
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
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
    let out = child.stdout.take().map(|pipe| {
        let cut = Arc::clone(&cut);
        std::thread::spawn(move || read_capped(pipe, limit, &cut))
    });
    let err = child.stderr.take().map(|pipe| {
        std::thread::spawn(move || read_capped(pipe, STDERR_KEPT, &AtomicBool::new(false)))
    });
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
    let joined = |h: Option<std::thread::JoinHandle<std::io::Result<Vec<u8>>>>| match h {
        None => Ok(Vec::new()),
        Some(h) => h
            .join()
            .map_err(|_| std::io::Error::other("a reader of the command's output stopped"))?,
    };
    Ok(Finished {
        code: status.code().filter(|_| !timed_out),
        stdout: joined(out)?,
        stderr: joined(err)?,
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

/// CPU time as `ps` prints it (`[dd-][hh:]mm:ss[.ff]`) in hundredths of a second.
#[must_use]
pub fn centiseconds(raw: &str) -> Option<i64> {
    let t = raw.trim();
    let (days, t) = match t.split_once('-') {
        Some((d, r)) => (d.parse::<i64>().ok()?, r),
        None => (0, t),
    };
    if t.is_empty()
        || !t
            .chars()
            .all(|c| c.is_ascii_digit() || c == ':' || c == '.')
    {
        return None;
    }
    let parts: Vec<&str> = t.split(':').collect();
    let (h, m, rest) = match parts.as_slice() {
        [h, m, r] => (h.parse::<i64>().ok()?, m.parse::<i64>().ok()?, *r),
        [m, r] => (0, m.parse::<i64>().ok()?, *r),
        [r] => (0, 0, *r),
        _ => return None,
    };
    let (s, frac) = rest.split_once('.').unwrap_or((rest, ""));
    let s: i64 = s.parse().ok()?;
    let frac: i64 = format!("{frac}00")[..2].parse().unwrap_or(0);
    Some(days * 8_640_000 + h * 360_000 + m * 6000 + s * 100 + frac)
}

#[cfg(unix)]
mod sys {
    use super::{program, Alive, Inside, Listed, Listing, Row, Signal};
    use crate::proc_files::{self, Entry};
    use std::fmt::Write as _;
    use std::path::Path;
    use std::process::{Command, Stdio};
    use std::sync::LazyLock;

    fn quiet(mut cmd: Command) -> Option<std::process::Output> {
        cmd.stdin(Stdio::null()).stderr(Stdio::null()).output().ok()
    }

    /// What `ps <args> -p <pid>` prints, trailing line breaks removed, when it succeeds.
    fn ps(pid: &str, args: &[&str]) -> Option<String> {
        let mut cmd = ps_naming();
        cmd.args(args).args(["-p", pid]);
        let out = quiet(cmd)?;
        out.status.success().then(|| {
            String::from_utf8_lossy(&out.stdout)
                .trim_end_matches('\n')
                .to_owned()
        })
    }

    /// The locale in which `ps` and `lsof` write a name in its own letters. In one that has none, as
    /// when a scheduler starts Nightshift without any, they write their codes instead.
    const LETTERS: &str = if cfg!(target_os = "macos") {
        "en_US.UTF-8"
    } else {
        "C.UTF-8"
    };

    /// `ps`, to be asked for the names of programs and folders.
    fn ps_naming() -> Command {
        let mut cmd = Command::new("ps");
        cmd.env("LC_ALL", LETTERS);
        cmd
    }

    /// What `lsof <args>` prints. A start by the system's scheduler may have no `/usr/sbin` on its
    /// path.
    fn lsof(args: &[&str]) -> Option<String> {
        ["lsof", "/usr/sbin/lsof"].into_iter().find_map(|program| {
            let mut cmd = Command::new(program);
            cmd.args(args).env("LC_ALL", LETTERS);
            let out = quiet(cmd).filter(|o| !o.stdout.is_empty())?;
            Some(String::from_utf8_lossy(&out.stdout).into_owned())
        })
    }

    /// What `kill <args>` answers, run as `kill`; its language is fixed, since the answer is read.
    fn answered(mut kill: Command, args: &[&str]) -> std::io::Result<std::process::Output> {
        kill.args(args)
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .output()
    }

    /// The `kill` of the shell itself. The program of that name is not installed everywhere, and
    /// that of `BusyBox` refuses the `--` that others need before a process group.
    fn shell_kill() -> Command {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "kill \"$@\"", "sh"]);
        cmd
    }

    /// The state of a process as one letter, with what else `ps` adds to it.
    fn state(pid: &str) -> Option<String> {
        ps(pid, &["-o", "stat="])
            .map(|s| s.trim().to_owned())
            .or_else(|| Entry::of(pid).map(|e| e.state))
    }

    pub fn alive(pid: &str) -> Alive {
        let asks = ["-0", pid];
        let asked =
            answered(Command::new("kill"), &asks).or_else(|_| answered(shell_kill(), &asks));
        let Ok(out) = asked else {
            return Alive::Unknown;
        };
        if out.status.success() {
            // A process that ended keeps its id until its parent collects it; it runs nothing.
            let ended = state(pid).is_some_and(|s| s.starts_with('Z'));
            return if ended { Alive::No } else { Alive::Yes };
        }
        let err = String::from_utf8_lossy(&out.stderr).to_lowercase();
        if err.contains("no such process") {
            Alive::No
        } else {
            Alive::Unknown
        }
    }

    /// The id Linux gives the time since the computer last started; `None` on another system.
    static BOOT: LazyLock<Option<String>> = LazyLock::new(|| {
        std::fs::read_to_string("/proc/sys/kernel/random/boot_id")
            .ok()
            .map(|id| id.trim().to_owned())
    });

    /// When a process started as Linux counts it, from the start of the computer. The time of day
    /// `ps` works out from that moves whenever the computer's clock is set, as it is each time a
    /// virtual machine wakes, and a process that lives on would read as another one.
    fn since_boot(pid: &str) -> Option<String> {
        let boot = BOOT.as_deref()?;
        Some(format!("{boot} {}", Entry::of(pid)?.began))
    }

    pub fn start_time(pid: &str) -> String {
        since_boot(pid).unwrap_or_else(|| start_by_the_clock(pid))
    }

    /// `ps` writes the time in the language and the time zone of whoever asks, so both are fixed:
    /// the same process reads the same from a terminal, a scheduler and the app.
    fn start_by_the_clock(pid: &str) -> String {
        let mut cmd = Command::new("ps");
        cmd.args(["-o", "lstart=", "-p", pid])
            .env("LC_ALL", "C")
            .env("TZ", "UTC0");
        said(cmd)
    }

    /// Every process, as [`alive`] and [`start_time`] tell each: one that ended and was not
    /// collected runs nothing, and another user's may not be asked about.
    pub fn listing() -> Listing {
        let mut cmd = Command::new("ps");
        cmd.args([
            "-ax", "-o", "pid=", "-o", "uid=", "-o", "stat=", "-o", "lstart=",
        ])
        .env("LC_ALL", "C")
        .env("TZ", "UTC0");
        let out = quiet(cmd).filter(|out| out.status.success())?;
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        let rows: Vec<(u32, &str, &str, &str)> = text.lines().filter_map(listed).collect();
        let (_, me, _, _) = *rows.iter().find(|(pid, ..)| *pid == std::process::id())?;
        let told = |(pid, user, state, start): (u32, &str, &str, &str)| -> (u32, Listed) {
            let alive = if state.starts_with('Z') {
                Alive::No
            } else if user == me || me == ROOT {
                Alive::Yes
            } else {
                Alive::Unknown
            };
            let start = since_boot(&pid.to_string()).unwrap_or_else(|| start.to_owned());
            (pid, (alive, start))
        };
        Some(rows.into_iter().map(told).collect())
    }

    /// The id of the user who may ask about every process.
    const ROOT: &str = "0";

    /// The id, the user, the state and the start in one line of [`listing`]. The start holds
    /// spaces, and keeps them as [`start_time`] does.
    fn listed(line: &str) -> Option<(u32, &str, &str, &str)> {
        let (pid, rest) = first_word(line)?;
        let (user, rest) = first_word(rest)?;
        let (state, start) = first_word(rest)?;
        Some((pid.parse().ok()?, user, state, start.trim()))
    }

    /// The first word of `text`, and what comes after it.
    fn first_word(text: &str) -> Option<(&str, &str)> {
        text.trim_start().split_once(char::is_whitespace)
    }

    /// The start time as earlier versions kept it: by the clock, and in the language and the time
    /// zone of whoever asked.
    pub fn earlier_start_times(pid: &str) -> impl Iterator<Item = String> + '_ {
        let here = move || {
            let mut cmd = Command::new("ps");
            cmd.args(["-o", "lstart=", "-p", pid]);
            said(cmd)
        };
        std::iter::once_with(move || start_by_the_clock(pid)).chain(std::iter::once_with(here))
    }

    fn said(cmd: Command) -> String {
        quiet(cmd).map_or_default(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
    }

    pub fn started(pid: &str) -> Option<i64> {
        let lived = match ps(pid, &["-o", "etime="]) {
            Some(said) => super::centiseconds(&said)? / 100,
            None => Entry::of(pid)?.age()?,
        };
        Some(crate::clock::epoch_now() - lived)
    }

    pub fn parent(pid: &str) -> Option<String> {
        ps(pid, &["-o", "ppid="])
            .map(|p| p.chars().filter(|c| !c.is_whitespace()).collect())
            .or_else(|| Entry::of(pid).map(|e| e.parent.to_string()))
    }

    pub fn command_line(pid: &str) -> Option<String> {
        ps(pid, &["-ww", "-o", "args="])
            .or_else(|| proc_files::command_line(pid))
            .filter(|a| !a.is_empty())
    }

    pub fn cwd(pid: &str) -> Option<String> {
        if let Ok(p) = std::fs::read_link(format!("/proc/{pid}/cwd")) {
            return Some(p.display().to_string());
        }
        lsof(&["-a", "-p", pid, "-d", "cwd", "-Fn"])?
            .lines()
            .find_map(|l| l.strip_prefix('n').map(str::to_owned))
    }

    /// As `/proc` has it: what may not be read belongs to another user.
    fn inside_proc(folder: &Path) -> Vec<Inside> {
        let leads_in = |link: &Path| std::fs::read_link(link).is_ok_and(|p| p.starts_with(folder));
        let mut out = Vec::new();
        for entry in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
            let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
                continue;
            };
            let own = entry.path();
            let open = || {
                std::fs::read_dir(own.join("fd"))
                    .into_iter()
                    .flatten()
                    .flatten()
                    .any(|fd| leads_in(&fd.path()))
            };
            if leads_in(&own.join("cwd")) || leads_in(&own.join("exe")) || open() {
                let name = std::fs::read_to_string(own.join("comm")).unwrap_or_default();
                out.push(Inside {
                    pid,
                    name: name.trim().to_owned(),
                });
            }
        }
        out
    }

    pub fn inside(folder: &Path) -> Result<Vec<Inside>, String> {
        if std::fs::symlink_metadata("/proc/self/cwd").is_ok() {
            return Ok(inside_proc(folder));
        }
        let said = lsof(&["-n", "-P", "-w", "-Fpcn"])
            .ok_or("lsof did not say what processes have open")?;
        let (mut pid, mut name) = (0, String::new());
        let mut out = Vec::new();
        for line in said.lines() {
            match line.split_at_checked(1) {
                Some(("p", id)) => pid = id.parse().unwrap_or(0),
                Some(("c", command)) => command.clone_into(&mut name),
                Some(("n", path)) if Path::new(path).starts_with(folder) => out.push(Inside {
                    pid,
                    name: name.clone(),
                }),
                _ => {}
            }
        }
        Ok(out)
    }

    pub fn named(name: &str) -> Option<Vec<String>> {
        let mut cmd = Command::new("pgrep");
        cmd.args(["-x", name]);
        let Some(out) = quiet(cmd) else {
            let called = |pid: &String| Entry::of(pid).is_some_and(|e| e.name == name);
            let ids = proc_files::ids()?.into_iter().map(|pid| pid.to_string());
            return Some(ids.filter(called).collect());
        };
        Some(
            String::from_utf8_lossy(&out.stdout)
                .split_whitespace()
                .map(str::to_owned)
                .collect(),
        )
    }

    /// Tells the parent and the program of a process, one question for each: the whole table takes
    /// as long as a dozen of them.
    pub fn climbing() -> impl Fn(u32) -> Option<(u32, String)> {
        |pid: u32| {
            let pid = pid.to_string();
            let Some(said) = ps(&pid, &["-o", "ppid=", "-o", "comm="]) else {
                return Entry::of(&pid).map(|e| (e.parent, program(&e.name)));
            };
            let (parent, name) = first_word(&said)?;
            Some((parent.parse().ok()?, program(name.trim())))
        }
    }

    /// The row of the process `pid`, as `/proc` has it.
    fn row(pid: u32) -> Option<Row> {
        let id = pid.to_string();
        let entry = Entry::of(&id)?;
        Some(Row {
            pid,
            parent: entry.parent,
            cpu: Some(entry.cpu),
            memory: proc_files::memory(&id),
            age: entry.age(),
            name: program(&entry.name),
        })
    }

    pub fn table() -> Option<Vec<Row>> {
        let mut cmd = ps_naming();
        cmd.args([
            "-ax", "-o", "pid=", "-o", "ppid=", "-o", "time=", "-o", "rss=", "-o", "etime=", "-o",
            "comm=",
        ]);
        let Some(out) = quiet(cmd).filter(|out| out.status.success()) else {
            return Some(proc_files::ids()?.into_iter().filter_map(row).collect());
        };
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        Some(
            text.lines()
                .filter_map(|line| {
                    let mut f = line.split_whitespace();
                    let (pid, parent, time) = (f.next()?, f.next()?, f.next()?);
                    let (resident, elapsed) = (f.next()?, f.next()?);
                    let comm: Vec<&str> = f.collect();
                    Some(Row {
                        pid: pid.parse().ok()?,
                        parent: parent.parse().ok()?,
                        cpu: super::centiseconds(time),
                        memory: resident.parse::<u64>().ok().map(|kib| kib * 1024),
                        age: super::centiseconds(elapsed).map(|c| c / 100),
                        name: program(&comm.join(" ")),
                    })
                })
                .collect(),
        )
    }

    pub fn commands() -> Option<Vec<(u32, String)>> {
        let mut cmd = ps_naming();
        cmd.args(["-axww", "-o", "pid=", "-o", "command="]);
        let Some(out) = quiet(cmd).filter(|out| out.status.success()) else {
            let told = |pid: u32| Some((pid, proc_files::command_line(&pid.to_string())?));
            return Some(proc_files::ids()?.into_iter().filter_map(told).collect());
        };
        Some(
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .filter_map(|line| {
                    let (pid, command) = line.trim_start().split_once(char::is_whitespace)?;
                    Some((pid.parse().ok()?, command.trim_start().to_owned()))
                })
                .collect(),
        )
    }

    fn sig(how: Signal) -> &'static str {
        match how {
            Signal::Term => "-TERM",
            Signal::Kill => "-KILL",
        }
    }

    fn sent(args: &[&str]) -> bool {
        answered(shell_kill(), args).is_ok_and(|out| out.status.success())
    }

    pub fn signal(pid: u32, how: Signal) -> bool {
        sent(&[sig(how), &pid.to_string()])
    }

    pub fn end_group(pid: u32, how: Signal) -> bool {
        let id = pid.to_string();
        sent(&[sig(how), &format!("-{id}")]) || sent(&[sig(how), &id])
    }

    pub fn finished(pid: &str) -> bool {
        state(pid).is_none_or(|s| s.is_empty() || s.starts_with('Z'))
    }

    pub fn signal_name(n: i32) -> String {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "kill -l \"$1\"", "sh", &n.to_string()]);
        quiet(cmd)
            .filter(|o| o.status.success())
            .map_or_default(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
    }

    pub fn system_name() -> String {
        let mut cmd = Command::new("uname");
        cmd.arg("-s");
        quiet(cmd).map_or_default(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
    }

    /// A command that runs `program` in a session of its own: through `nohup`, and `perl`'s or
    /// `setsid`'s session start where one is installed, else in a process group of its own.
    pub fn detached(program: &str, args: &[String]) -> Command {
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
            use std::os::unix::process::CommandExt as _;
            cmd.process_group(0);
        }
        cmd.arg(program).args(args);
        cmd
    }

    pub fn after(pid: u32, argv: &[String]) -> (String, Vec<String>) {
        let mut words = vec![
            "-c".to_owned(),
            "pid=$1; shift; while kill -0 \"$pid\" 2>/dev/null; do sleep 0.2; done; exec \"$@\""
                .to_owned(),
            "ns-after".to_owned(),
            pid.to_string(),
        ];
        words.extend(argv.iter().cloned());
        ("sh".to_owned(), words)
    }

    /// One shell word: single quotes, an inner quote closed, escaped and reopened.
    fn word(s: &str) -> String {
        format!("'{}'", s.replace('\'', "'\\''"))
    }

    pub fn supervised(run: &[String], given: super::Given<'_>, then: &[String]) -> Vec<String> {
        let mut script = String::from("trap : TERM INT HUP; ");
        if !given.unset.is_empty() {
            script.push_str("unset ");
            script.push_str(&given.unset.join(" "));
            script.push_str("; ");
        }
        // The program's own shell, so what it is given stays out of what runs after it.
        script.push_str("rc=127; if [ \"$#\" -gt 0 ]; then ( ");
        for (at, (name, _)) in (0..).zip(given.env) {
            let handed = super::handed(at);
            nightshift_domain::put!(script, "export {name}=\"${handed}\"; unset {handed}; ");
        }
        if let Some(input) = given.input {
            nightshift_domain::put!(script, "rm -f {}; ", word(&input.display().to_string()));
        }
        script.push_str("exec \"$@\" )");
        if let Some(input) = given.input {
            nightshift_domain::put!(script, " <{}", word(&input.display().to_string()));
        }
        script.push_str("; rc=$?; fi;");
        for (at, _) in (0..).zip(given.env) {
            nightshift_domain::put!(script, " unset {};", super::handed(at));
        }
        for w in then {
            script.push(' ');
            if w == super::EXIT_STATUS {
                script.push_str("\"$rc\"");
            } else {
                script.push_str(&word(w));
            }
        }
        script.push_str("; exit \"$rc\"");
        let mut argv = vec![
            "sh".to_owned(),
            "-c".to_owned(),
            script,
            "ns-supervised".to_owned(),
        ];
        argv.extend(run.iter().cloned());
        argv
    }

    pub fn owner_command(text: &str, args: &[&str], merged: bool) -> Command {
        let mut cmd = Command::new("sh");
        let script = if merged {
            format!("exec 2>&1; {text}")
        } else {
            text.to_owned()
        };
        cmd.arg("-c").arg(script).arg("nightshift").args(args);
        cmd
    }
}

#[cfg(windows)]
mod sys {
    use super::{program, Alive, Row, Signal};
    use std::fmt::Write as _;
    use std::os::windows::process::CommandExt as _;
    use std::process::{Command, Stdio};

    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    /// The fields one WMI row prints, tab separated: pid, command line.
    const ROW: &str = "ForEach-Object { \"{0}`t{1}\" -f $_.ProcessId, ($_.CommandLine -replace '[\\r\\n\\t]', ' ') }";

    /// Nothing: Windows does not tell which folder another process works in. The folder has to be
    /// one that can be read.
    pub fn inside(folder: &std::path::Path) -> Result<Vec<super::Inside>, String> {
        std::fs::read_dir(folder)
            .map(|_| Vec::new())
            .map_err(|e| format!("{} cannot be read: {e}", folder.display()))
    }

    fn powershell(script: &str) -> Command {
        let mut cmd = super::windows_powershell_command();
        cmd.args(["-NoProfile", "-NonInteractive", "-Command", script]);
        cmd
    }

    struct Cim {
        pid: u32,
        command: String,
    }

    /// Say once, on the error stream, why Windows could not list the command lines of its
    /// processes: every check of one reads as unknown until it can.
    fn told(why: &str) {
        static TOLD: std::sync::Once = std::sync::Once::new();
        TOLD.call_once(|| eprintln!("ns: Windows could not list its processes: {why}"));
    }

    /// The command lines of the processes WMI lists under the WQL condition `filter` (empty for
    /// every process); `None` when the query failed. The query goes through the `[wmisearcher]`
    /// accelerator, which loads no module: a cmdlet's module would be looked up in an analysis
    /// cache that a fresh profile rebuilds on every start, slowly, and that starts at the same
    /// moment collide on.
    fn cim(filter: &str) -> Option<Vec<Cim>> {
        let select = if filter.is_empty() {
            String::new()
        } else {
            format!(" WHERE {filter}")
        };
        let script = format!(
            "$ErrorActionPreference = 'Stop'; [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false); ([wmisearcher]\"SELECT ProcessId, CommandLine FROM Win32_Process{select}\").Get() | {ROW}"
        );
        let out = match powershell(&script).stdin(Stdio::null()).output() {
            Ok(out) => out,
            Err(e) => {
                told(&format!("PowerShell could not start: {e}"));
                return None;
            }
        };
        if !out.status.success() {
            told(&format!(
                "the Win32_Process query{select} exited {}: {}",
                out.status.code().unwrap_or(-1),
                String::from_utf8_lossy(&out.stderr).trim()
            ));
            return None;
        }
        Some(
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .filter_map(|line| {
                    let (pid, command) = line.trim_end_matches('\r').split_once('\t')?;
                    Some(Cim {
                        pid: pid.parse().ok()?,
                        command: command.to_owned(),
                    })
                })
                .collect(),
        )
    }

    /// What the process list says about one pid; `None` when it lists none or cannot be read.
    fn one(pid: &str) -> Option<Cim> {
        cim(&format!("ProcessId={pid}")).and_then(|rows| rows.into_iter().next())
    }

    pub fn alive(pid: &str) -> Alive {
        pid.parse().map_or(Alive::Invalid, native::alive)
    }

    pub fn start_time(pid: &str) -> String {
        pid.parse()
            .ok()
            .and_then(native::start_time)
            .unwrap_or_default()
    }

    /// None: Windows tells about each without starting a program.
    pub fn listing() -> super::Listing {
        None
    }

    /// None: Windows gives the time itself, in no language, and it was always kept that way.
    pub fn earlier_start_times(_pid: &str) -> impl Iterator<Item = String> {
        std::iter::empty()
    }

    pub fn started(pid: &str) -> Option<i64> {
        nightshift_domain::calendar::utc_epoch(&start_time(pid))
    }

    /// The checks Windows answers itself, through a handle to the process or to a snapshot of
    /// the process list, opened, read and closed: no program is started, so a check takes
    /// microseconds. Each `unsafe` block is one
    /// call into the Windows API, with arguments this module owns for the length of the call.
    #[allow(unsafe_code)]
    mod native {
        use super::super::{filetime_epoch, filetime_text, Alive};
        use windows_sys::Win32::Foundation::{
            CloseHandle, GetLastError, SetHandleInformation, ERROR_INVALID_PARAMETER, FILETIME,
            HANDLE, HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE, STILL_ACTIVE,
        };
        use windows_sys::Win32::System::Console::{
            GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
        };
        use windows_sys::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
            TH32CS_SNAPPROCESS,
        };
        use windows_sys::Win32::System::ProcessStatus::{
            K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
        };
        use windows_sys::Win32::System::Threading::{
            GetExitCodeProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        };

        /// Mark this process's standard input, output and error as not inherited. Windows hands
        /// every inheritable handle to each process started, so one started to outlive this
        /// process would keep its output open; the standard library still gives each child its
        /// own copies where it asks for them.
        pub fn keep_own_handles() {
            for which in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
                // SAFETY: `GetStdHandle` takes a plain value and answers this process's handle,
                // or null or invalid when it has none.
                let handle = unsafe { GetStdHandle(which) };
                if handle.is_null() || handle == INVALID_HANDLE_VALUE {
                    continue;
                }
                // SAFETY: the handle is this process's own and stays open; only its inherit flag
                // changes. A handle that is no pipe or file refuses, and stays as it was.
                unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0) };
            }
        }

        /// One process in a snapshot of the process list.
        pub struct Listed {
            pub pid: u32,
            pub parent: u32,
            /// Its program's file name, `ns.exe` say.
            pub exe: String,
        }

        /// Every running process, its parent and its program, from one snapshot; `None` when
        /// Windows would not take one.
        pub fn snapshot() -> Option<Vec<Listed>> {
            // SAFETY: `CreateToolhelp32Snapshot` takes plain values and answers a handle.
            let handle = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
            if handle.is_null() || handle == INVALID_HANDLE_VALUE {
                return None;
            }
            let held = Opened(handle);
            // SAFETY: an all-zero PROCESSENTRY32W is a valid value of this plain C struct.
            let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
            entry.dwSize = u32::try_from(std::mem::size_of::<PROCESSENTRY32W>()).ok()?;
            let mut all = Vec::new();
            // SAFETY: the snapshot is open, and `entry` with its size set outlives the call.
            let mut more = unsafe { Process32FirstW(held.0, &raw mut entry) } != 0;
            while more {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                all.push(Listed {
                    pid: entry.th32ProcessID,
                    parent: entry.th32ParentProcessID,
                    exe: String::from_utf16_lossy(&entry.szExeFile[..len]),
                });
                // SAFETY: as for the first entry.
                more = unsafe { Process32NextW(held.0, &raw mut entry) } != 0;
            }
            Some(all)
        }

        /// An open process handle, closed when dropped.
        struct Opened(HANDLE);

        impl Drop for Opened {
            fn drop(&mut self) {
                // SAFETY: the handle came from `OpenProcess` and is closed only here, once.
                unsafe { CloseHandle(self.0) };
            }
        }

        /// What opening a process found.
        enum Open {
            Handle(Opened),
            /// No process has the id.
            Gone,
            /// It exists, or the system would not say: another user's, say.
            Unreadable,
        }

        fn open(pid: u32) -> Open {
            // SAFETY: `OpenProcess` takes plain values and answers a handle or null.
            let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
            if !handle.is_null() {
                return Open::Handle(Opened(handle));
            }
            // SAFETY: reads this thread's last error, which `OpenProcess` just set.
            if unsafe { GetLastError() } == ERROR_INVALID_PARAMETER {
                Open::Gone
            } else {
                Open::Unreadable
            }
        }

        pub fn alive(pid: u32) -> Alive {
            let process = match open(pid) {
                Open::Handle(process) => process,
                Open::Gone => return Alive::No,
                Open::Unreadable => return Alive::Unknown,
            };
            let mut code = 0_u32;
            // SAFETY: the handle is open, and `code` outlives the call that writes it.
            if unsafe { GetExitCodeProcess(process.0, &raw mut code) } == 0 {
                return Alive::Unknown;
            }
            // A process that ended stays openable while a handle to it is held elsewhere.
            if code == STILL_ACTIVE.unsigned_abs() {
                Alive::Yes
            } else {
                Alive::No
            }
        }

        fn ticks(time: FILETIME) -> u64 {
            (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
        }

        /// When a process was created and the processor time it used, both in ticks of 100 ns.
        fn times(process: &Opened) -> Option<(u64, u64)> {
            let empty = || FILETIME {
                dwLowDateTime: 0,
                dwHighDateTime: 0,
            };
            let (mut created, mut exited, mut kernel, mut user) =
                (empty(), empty(), empty(), empty());
            // SAFETY: the handle is open, and the four times outlive the call that writes them.
            let read = unsafe {
                GetProcessTimes(
                    process.0,
                    &raw mut created,
                    &raw mut exited,
                    &raw mut kernel,
                    &raw mut user,
                )
            };
            (read != 0).then(|| (ticks(created), ticks(kernel) + ticks(user)))
        }

        pub fn start_time(pid: u32) -> Option<String> {
            let Open::Handle(process) = open(pid) else {
                return None;
            };
            times(&process).map(|(created, _)| filetime_text(created))
        }

        /// The memory a process keeps in the computer's, in bytes.
        fn resident(process: &Opened) -> Option<u64> {
            let size = u32::try_from(std::mem::size_of::<PROCESS_MEMORY_COUNTERS>()).ok()?;
            let mut counters = PROCESS_MEMORY_COUNTERS {
                cb: size,
                ..PROCESS_MEMORY_COUNTERS::default()
            };
            // SAFETY: the handle is open, and `counters`, of the size named, outlives the call.
            let read = unsafe { K32GetProcessMemoryInfo(process.0, &raw mut counters, size) };
            (read != 0)
                .then(|| u64::try_from(counters.WorkingSetSize).ok())
                .flatten()
        }

        /// What the system counts for one process; what it does not tell is absent.
        #[derive(Default)]
        pub struct Counted {
            /// When it started, in UNIX seconds.
            pub started: Option<i64>,
            /// Its processor time, in hundredths of a second.
            pub cpu: Option<i64>,
            /// Its resident memory, in bytes.
            pub memory: Option<u64>,
        }

        /// What the system counts for the process `pid`; `None` once it is gone.
        pub fn counted(pid: u32) -> Option<Counted> {
            const TICKS_PER_CENTISECOND: u64 = 100_000;
            let process = match open(pid) {
                Open::Handle(process) => process,
                Open::Gone => return None,
                Open::Unreadable => return Some(Counted::default()),
            };
            let times = times(&process);
            Some(Counted {
                started: times.map(|(created, _)| filetime_epoch(created)),
                cpu: times.and_then(|(_, used)| i64::try_from(used / TICKS_PER_CENTISECOND).ok()),
                memory: resident(&process),
            })
        }
    }

    /// The listed process `pid`, from one snapshot of the process list.
    fn listed(pid: &str) -> Option<native::Listed> {
        let pid: u32 = pid.parse().ok()?;
        native::snapshot()?.into_iter().find(|p| p.pid == pid)
    }

    pub fn parent(pid: &str) -> Option<String> {
        listed(pid).map(|p| p.parent.to_string())
    }

    pub fn command_line(pid: &str) -> Option<String> {
        one(pid).map(|r| r.command).filter(|c| !c.is_empty())
    }

    pub fn cwd(_pid: &str) -> Option<String> {
        None
    }

    pub fn named(name: &str) -> Option<Vec<String>> {
        if !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        {
            return Some(Vec::new());
        }
        let exe = format!("{name}.exe");
        native::snapshot().map(|all| {
            all.into_iter()
                .filter(|p| p.exe.eq_ignore_ascii_case(&exe))
                .map(|p| p.pid.to_string())
                .collect()
        })
    }

    /// Tells the parent and the program of a process, from one snapshot of them all. The parent is
    /// 0 when it ended and its id is another program's since, one that started after the child.
    pub fn climbing() -> impl Fn(u32) -> Option<(u32, String)> {
        let all = native::snapshot().unwrap_or_default();
        let started = |pid: u32| native::counted(pid).and_then(|c| c.started);
        move |pid: u32| {
            let found = all.iter().find(|p| p.pid == pid)?;
            let reused = started(found.parent)
                .zip(started(pid))
                .is_some_and(|(parent, child)| parent > child + super::AGE_SLACK);
            let parent = if reused { 0 } else { found.parent };
            Some((parent, program(&found.exe)))
        }
    }

    pub fn table() -> Option<Vec<Row>> {
        let now = crate::clock::epoch_now();
        Some(
            native::snapshot()?
                .into_iter()
                .filter_map(|p| {
                    let counted = native::counted(p.pid)?;
                    Some(Row {
                        pid: p.pid,
                        parent: p.parent,
                        cpu: counted.cpu,
                        memory: counted.memory,
                        age: counted.started.map(|at| now - at),
                        name: program(&p.exe),
                    })
                })
                .collect(),
        )
    }

    pub fn commands() -> Option<Vec<(u32, String)>> {
        cim("").map(|rows| rows.into_iter().map(|r| (r.pid, r.command)).collect())
    }

    fn taskkill(args: &[&str]) -> bool {
        Command::new("taskkill.exe")
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    pub fn signal(pid: u32, how: Signal) -> bool {
        let id = pid.to_string();
        match how {
            Signal::Term => taskkill(&["/PID", &id]) || taskkill(&["/F", "/PID", &id]),
            Signal::Kill => taskkill(&["/F", "/PID", &id]),
        }
    }

    pub fn end_group(pid: u32, how: Signal) -> bool {
        let id = pid.to_string();
        match how {
            Signal::Term => taskkill(&["/T", "/PID", &id]) || taskkill(&["/T", "/F", "/PID", &id]),
            Signal::Kill => taskkill(&["/T", "/F", "/PID", &id]),
        }
    }

    pub fn finished(_pid: &str) -> bool {
        false
    }

    pub fn signal_name(_n: i32) -> String {
        String::new()
    }

    pub fn system_name() -> String {
        "Windows_NT".to_owned()
    }

    /// `program` as Windows finds it on `PATH`, `.cmd` launchers included; as given otherwise.
    pub fn detached(program: &str, args: &[String]) -> Command {
        let found = crate::hosts::on_path(program);
        let mut cmd = Command::new(
            found
                .as_deref()
                .map_or(program.as_ref(), std::path::Path::as_os_str),
        );
        cmd.args(args)
            .creation_flags(CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW);
        // A detached process outlives this one: it must not hold this one's output open, or
        // whoever reads that output waits for it to end.
        keep_own_handles();
        cmd
    }

    pub fn keep_own_handles() {
        native::keep_own_handles();
    }

    /// One PowerShell literal: single quotes, an inner quote doubled.
    fn literal(s: &str) -> String {
        format!("'{}'", s.replace('\'', "''"))
    }

    /// One argument to a program Windows PowerShell starts, as a literal. PowerShell drops an
    /// empty argument and passes a `"` inside one as it is, quoting only one with a space in it,
    /// so the argument is escaped as the program's runtime reads a command line: `""` for an
    /// empty one, a quote as `\"` with the backslashes before it doubled, and the backslashes
    /// ending one that gets quoted doubled.
    fn native_arg(s: &str) -> String {
        if s.is_empty() {
            return literal("\"\"");
        }
        let mut out = String::with_capacity(s.len());
        let mut slashes = 0;
        for c in s.chars() {
            match c {
                '\\' => slashes += 1,
                '"' => {
                    out.push_str(&"\\".repeat(slashes));
                    out.push('\\');
                    slashes = 0;
                }
                _ => slashes = 0,
            }
            out.push(c);
        }
        if s.contains(char::is_whitespace) {
            out.push_str(&"\\".repeat(slashes));
        }
        literal(&out)
    }

    /// A PowerShell call of `words`: the program first, then its arguments.
    fn call<'a>(words: impl IntoIterator<Item = &'a str>) -> String {
        words
            .into_iter()
            .enumerate()
            .map(|(i, w)| if i == 0 { literal(w) } else { native_arg(w) })
            .collect::<Vec<_>>()
            .join(" ")
    }

    pub fn after(pid: u32, argv: &[String]) -> (String, Vec<String>) {
        let script = format!(
            "Wait-Process -Id {pid} -ErrorAction SilentlyContinue; & {}; exit $LASTEXITCODE",
            call(argv.iter().map(String::as_str))
        );
        (
            super::windows_powershell(),
            vec![
                "-NoProfile".to_owned(),
                "-NonInteractive".to_owned(),
                "-Command".to_owned(),
                script,
            ],
        )
    }

    pub fn supervised(run: &[String], given: super::Given<'_>, then: &[String]) -> Vec<String> {
        let mut script = String::new();
        for name in given.unset {
            nightshift_domain::put!(
                script,
                "Remove-Item -LiteralPath {} -ErrorAction SilentlyContinue; ",
                literal(&format!("Env:{name}"))
            );
        }
        for (at, (name, _)) in (0..).zip(given.env) {
            let handed = literal(&format!("Env:{}", super::handed(at)));
            nightshift_domain::put!(
                script,
                "Set-Item -LiteralPath {} -Value (Get-Item -LiteralPath {handed}).Value; Remove-Item -LiteralPath {handed}; ",
                literal(&format!("Env:{name}"))
            );
        }
        let mut piped = "";
        if let Some(input) = given.input {
            let file = literal(&input.display().to_string());
            nightshift_domain::put!(
                script,
                "$OutputEncoding = [Text.UTF8Encoding]::new($false); $said = [IO.File]::ReadAllText({file}); Remove-Item -LiteralPath {file}; "
            );
            piped = "$said | ";
        }
        script.push_str("$rc = 127; ");
        if !run.is_empty() {
            nightshift_domain::put!(
                script,
                // A command PowerShell runs itself sets no exit code; its success says it.
                "{piped}& {}; $ok = $?; $rc = if ($null -ne $LASTEXITCODE) {{ $LASTEXITCODE }} elseif ($ok) {{ 0 }} else {{ 1 }}; ",
                call(run.iter().map(String::as_str))
            );
        }
        let after: Vec<String> = then
            .iter()
            .enumerate()
            .map(|(i, w)| {
                if w == super::EXIT_STATUS {
                    "$rc".to_owned()
                } else if i == 0 {
                    literal(w)
                } else {
                    native_arg(w)
                }
            })
            .collect();
        if !after.is_empty() {
            nightshift_domain::put!(script, "& {}; ", after.join(" "));
        }
        script.push_str("exit $rc");
        vec![
            super::windows_powershell(),
            "-NoProfile".to_owned(),
            "-NonInteractive".to_owned(),
            "-Command".to_owned(),
            script,
        ]
    }

    pub fn owner_command(text: &str, _args: &[&str], merged: bool) -> Command {
        if merged {
            powershell(&format!("& {{ {text} }} 2>&1"))
        } else {
            powershell(text)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{centiseconds, filetime_text, parents, program, tree, Row};

    fn row(pid: u32, parent: u32, age: i64) -> Row {
        Row {
            pid,
            parent,
            cpu: Some(0),
            memory: Some(1),
            age: Some(age),
            name: "agent".into(),
        }
    }

    #[test]
    fn a_tree_holds_what_its_roots_started_and_nothing_else() {
        let table = [
            row(1, 0, 9_000),
            row(10, 1, 100),
            row(11, 10, 90),
            row(12, 11, 91),
            row(20, 1, 100),
            // Started by a program that ended, whose id the process 10 has now.
            row(30, 10, 5_000),
        ];
        let ids =
            |roots: &[u32]| -> Vec<u32> { tree(&table, roots).iter().map(|row| row.pid).collect() };
        assert_eq!(ids(&[10]), [10, 11, 12]);
        assert_eq!(ids(&[11, 10, 77]), [10, 11, 12]);
        assert_eq!(ids(&[77]), [] as [u32; 0]);
    }

    #[test]
    fn the_parents_of_a_process_end_where_one_ended_and_its_id_is_another_programs() {
        let table = [
            row(1, 0, 9_000),
            row(10, 1, 100),
            row(11, 10, 90),
            row(12, 11, 91),
            // Started by a program that ended, whose id the process 10 has now.
            row(30, 10, 5_000),
            row(31, 30, 4_000),
            // Two that name each other.
            row(40, 41, 5),
            row(41, 40, 5),
        ];
        let ids =
            |pid: u32| -> Vec<u32> { parents(&table, pid).iter().map(|row| row.pid).collect() };
        assert_eq!(ids(12), [11, 10, 1]);
        assert_eq!(ids(31), [30]);
        assert_eq!(ids(40), [41]);
        assert_eq!(ids(77), [] as [u32; 0]);
    }

    #[test]
    fn one_listing_answers_for_a_process_as_the_system_does_when_asked_of_it_alone() {
        use super::{pid_alive, recorded, start_time, Alive, Processes};

        let program = if cfg!(windows) { "ping" } else { "sleep" };
        let args: &[&str] = if cfg!(windows) {
            &["-n", "60", "127.0.0.1"]
        } else {
            &["60"]
        };
        let started = || {
            std::process::Command::new(program)
                .args(args)
                .stdout(std::process::Stdio::null())
                .spawn()
                .expect("it starts")
        };
        let (mut runs, mut ended) = (started(), started());
        let start = start_time(&runs.id().to_string());
        ended.kill().expect("it is ended");
        ended.wait().expect("it is gone");
        let listed = Processes::listed_once();
        for (pid, start, alive) in [
            (runs.id().to_string(), start.as_str(), Alive::Yes),
            (runs.id().to_string(), "", Alive::Yes),
            (runs.id().to_string(), "Thu Jan  1 00:00:00 1970", Alive::No),
            (ended.id().to_string(), "", Alive::No),
            ("no id".to_owned(), "", Alive::Invalid),
        ] {
            assert_eq!(listed.recorded(&pid, start), alive, "{pid} {start}");
            assert_eq!(recorded(&pid, start), alive, "{pid} {start}, asked alone");
            assert!(!start.is_empty() || listed.alive(&pid) == pid_alive(&pid));
        }
        runs.kill().expect("it is ended");
        runs.wait().expect("it is gone");
    }

    #[test]
    fn the_table_tells_the_memory_and_the_age_of_this_process() {
        let table = super::table().expect("the process table");
        let mine = table
            .iter()
            .find(|row| row.pid == std::process::id())
            .expect("this process");
        assert!(mine.memory.is_some_and(|bytes| bytes > 100_000), "{mine:?}");
        assert!(
            mine.age.is_some_and(|age| (0..3_600).contains(&age)),
            "{mine:?}"
        );
    }

    #[test]
    fn a_windows_file_time_reads_as_the_process_list_writes_a_start() {
        assert_eq!(
            filetime_text(134_420_444_481_234_567),
            "2026-12-18T05:14:08.1234560Z"
        );
    }

    #[test]
    fn cpu_time_counts_days() {
        assert_eq!(centiseconds("0:01.50"), Some(150));
        assert_eq!(centiseconds("01:00:00"), Some(360_000));
        assert_eq!(centiseconds("1-00:00:01"), Some(8_640_100));
        assert_eq!(centiseconds("x"), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_process_that_ended_is_not_running_before_its_parent_collects_it() {
        let mut child = std::process::Command::new("sleep")
            .arg("0.2")
            .spawn()
            .unwrap();
        let pid = child.id().to_string();
        assert_eq!(super::pid_alive(&pid), super::Alive::Yes);
        std::thread::sleep(std::time::Duration::from_millis(700));
        assert_eq!(super::pid_alive(&pid), super::Alive::No);
        child.wait().unwrap();
    }

    #[test]
    fn a_process_started_about_when_it_did() {
        let now = crate::clock::epoch_now();
        let mine = super::started(&std::process::id().to_string()).expect("its start");
        assert!((now - 600..=now + 2).contains(&mine), "{mine} at {now}");
    }

    #[cfg(unix)]
    #[test]
    fn what_a_supervised_program_is_given_is_no_argument_and_stays_with_it() {
        let dir = std::env::temp_dir().join(format!("ns-supervised-{}", crate::ids::random_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (input, out) = (dir.join("it's input"), dir.join("out"));
        std::fs::write(&input, "the prompt").unwrap();
        let says = "cat; echo \" $KEY\"; exit 3";
        let run = ["sh", "-c", says].map(str::to_owned);
        let then = [
            "sh",
            "-c",
            "echo after $1 ${KEY-none}",
            "sh",
            super::EXIT_STATUS,
        ];
        let env = [("KEY".to_owned(), "it's $ecret".to_owned())];
        let given = super::Given {
            env: &env,
            input: Some(&input),
            ..super::Given::default()
        };
        let made = super::supervised(&run, given, &then.map(str::to_owned));
        assert!(
            !made.argv.iter().any(|a| a.contains("$ecret")),
            "{:?}",
            made.argv
        );
        let code = made.detach(&dir, &out).unwrap().wait().unwrap().code();
        let said = std::fs::read_to_string(&out).unwrap();
        assert_eq!(code, Some(3), "{said}");
        assert!(
            said.ends_with("the prompt it's $ecret\nafter 3 none\n"),
            "{said}"
        );
        assert!(!input.exists(), "its input is gone");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_program_name_drops_its_folder_and_exe() {
        assert_eq!(program("/usr/local/bin/claude"), "claude");
        assert_eq!(program("C:\\Tools\\Codex.EXE"), "Codex");
        assert_eq!(program("node"), "node");
    }
}
