//! The processes of the computer, and running other programs.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

pub use nightshift_domain::ports::processes::{
    parents, started_by, tree, Alive, Inside, Listener, Row, Signal,
};
use nightshift_domain::ports::processes::{Listing, Processes as System};
use nightshift_domain::ports::programs::Programs;
pub use nightshift_domain::ports::programs::{
    powershell_literal, Child, Command, Ended, Finished, Given, Output, Stdio, Supervised,
    EXIT_STATUS,
};

use super::{env, fs, ports};

fn system() -> &'static dyn System {
    ports().processes.as_ref()
}

fn programs() -> &'static dyn Programs {
    ports().programs.as_ref()
}

/// Whether a process with this id is running.
#[must_use]
pub fn pid_alive(pid: &str) -> Alive {
    system().alive(pid)
}

/// The start time the system reports for a process, trimmed, or empty.
#[must_use]
pub fn start_time(pid: &str) -> String {
    system().start_time(pid)
}

/// Whether an agent's sandbox has process ids of its own on this system, so that a command inside is
/// told that a process outside is gone. Elsewhere it is told that it may not ask.
#[must_use]
pub fn sandbox_has_own_pids() -> bool {
    system().sandbox_has_own_pids()
}

/// Whether `pid` is alive and, when a start time was recorded and the system can answer, still
/// the process that started then.
#[must_use]
pub fn recorded(pid: &str, start: &str) -> Alive {
    system().recorded(pid, start)
}

/// Whether recorded processes still run, for an answer that asks about many: each asked of the
/// system as the question comes up, or all of them answered from one listing.
#[derive(Clone, Default)]
pub struct Processes(Option<Arc<LazyLock<Listing>>>);

impl Processes {
    /// The processes as one listing has them, read at the first question. Where the system gives
    /// none, or answers without a program being started, each is still asked about on its own.
    #[must_use]
    pub fn listed_once() -> Self {
        Self(Some(Arc::new(LazyLock::new(|| system().listing()))))
    }

    /// Whether the answers come from one listing.
    #[must_use]
    pub fn are_listed(&self) -> bool {
        self.0.is_some()
    }

    /// What the listing says of `pid`. One it does not name may have started since, so the system is
    /// asked about it on its own.
    fn found(&self, pid: &str) -> Option<&(Alive, String)> {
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
            Some((Alive::Yes, now)) if !start.is_empty() => system().still(pid, start, now),
            Some((alive, _)) => *alive,
        }
    }
}

/// When a process started, in UNIX seconds, to the second or so; `None` when the system cannot say.
#[must_use]
pub fn started(pid: &str) -> Option<i64> {
    system().started(pid)
}

/// The parent of `pid`.
#[must_use]
pub fn parent(pid: &str) -> Option<String> {
    system().parent(pid)
}

/// A process's full command line.
#[must_use]
pub fn command_line(pid: &str) -> Option<String> {
    system().command_line(pid)
}

/// The files the process `pid` has open, where the system tells them.
#[must_use]
pub fn open_files(pid: u32) -> Vec<PathBuf> {
    system().open_files(pid)
}

/// A process's working folder; `None` when the system cannot say.
#[must_use]
pub fn cwd(pid: &str) -> Option<String> {
    system().folder(pid)
}

/// The processes at work inside `folder`, this one left out.
///
/// # Errors
/// The system cannot list what processes have open.
pub fn inside(folder: &Path) -> Result<Vec<Inside>, String> {
    system().inside(folder)
}

/// As [`inside`], for each of `folders`, whose links are followed already, at the cost of one.
///
/// # Errors
/// The system cannot list what processes have open.
pub fn inside_each(folders: &[PathBuf]) -> Result<Vec<Vec<Inside>>, String> {
    system().inside_each(folders)
}

/// Where the processes `pids` wait for TCP connections; none when the system does not tell.
#[must_use]
pub fn listeners(pids: &[u32]) -> Vec<Listener> {
    system().listeners(pids)
}

/// This process and every one it descends from; only itself when the table cannot be read.
#[must_use]
pub fn line() -> Vec<u32> {
    let own = env::process_id();
    let rows = table().unwrap_or_default();
    let above = parents(&rows, own).into_iter().map(|r| r.pid);
    std::iter::once(own)
        .chain(above.filter(|up| *up > 1))
        .collect()
}

/// The pids of processes whose program is exactly `name`; `None` when the table cannot be read.
#[must_use]
pub fn named(name: &str) -> Option<Vec<String>> {
    system().named(name)
}

/// Every process with its parent, CPU time, memory, age and program; `None` when the table cannot
/// be read.
#[must_use]
pub fn table() -> Option<Vec<Row>> {
    system().table()
}

/// Every process with its full command line; `None` when the table cannot be read.
#[must_use]
pub fn commands() -> Option<Vec<(u32, String)>> {
    system().commands()
}

/// The variables `names` in the environment of `pids`, where the system says them, and no other.
#[must_use]
pub fn variables(pids: &[u32], names: &[&str]) -> Vec<(u32, String, String)> {
    system().variables(pids, names)
}

/// The nearest process named `wanted`, starting at `from` and climbing a few parents.
#[must_use]
pub fn ancestor(wanted: &str, from: u32) -> Option<String> {
    ancestor_named(&[wanted], from)
}

/// [`ancestor`], under any of the names `wanted`.
#[must_use]
pub fn ancestor_named(wanted: &[&str], from: u32) -> Option<String> {
    system().ancestor_named(wanted, from)
}

/// Ask `pid` to end. `true` when the request was delivered.
#[must_use]
pub fn signal(pid: u32, how: Signal) -> bool {
    system().signal(pid, how)
}

/// Ask `pid` to end with everything it started. `true` when the request was delivered.
#[must_use]
pub fn end_group(pid: u32, how: Signal) -> bool {
    system().end_group(pid, how)
}

/// Whether a running `pid` has in fact finished and waits only to be reaped.
#[must_use]
pub fn finished(pid: &str) -> bool {
    system().finished(pid)
}

/// The name of signal `n`; empty where processes end without signals.
#[must_use]
pub fn signal_name(n: i32) -> String {
    system().signal_name(n)
}

/// The operating system's name.
#[must_use]
pub fn system_name() -> String {
    system().system_name()
}

/// Running a command, named as the standard library names it.
pub trait Run {
    /// # Errors
    /// The program cannot be started.
    fn spawn(&mut self) -> io::Result<Child>;
    /// # Errors
    /// The program cannot be started, or its output not read.
    fn output(&mut self) -> io::Result<Output>;
    /// # Errors
    /// The program cannot be started.
    fn status(&mut self) -> io::Result<Ended>;
}

impl Run for Command {
    fn spawn(&mut self) -> io::Result<Child> {
        programs().start(self)
    }

    fn output(&mut self) -> io::Result<Output> {
        programs().output(self)
    }

    fn status(&mut self) -> io::Result<Ended> {
        programs().status(self)
    }
}

impl From<fs::File> for Stdio {
    fn from(file: fs::File) -> Self {
        Self::File(file.0)
    }
}

/// Run `cmd` with no input, keeping at most `limit` bytes of its output, and stop it once it runs
/// past `timeout` or its output passes the limit. A program it leaves running is not waited for.
///
/// # Errors
/// The command cannot be started.
pub fn run_bounded(cmd: Command, timeout: Duration, limit: usize) -> io::Result<Finished> {
    run_bounded_on(cmd, None, timeout, limit)
}

/// [`run_bounded`], with `input` on the command's standard input when there is any.
///
/// # Errors
/// The command cannot be started.
pub fn run_bounded_on(
    cmd: Command,
    input: Option<Vec<u8>>,
    timeout: Duration,
    limit: usize,
) -> io::Result<Finished> {
    programs().bounded(cmd, input, timeout, limit)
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
) -> io::Result<Child> {
    programs().detach(dir, out, argv, env)
}

/// Start `argv` detached in `dir` once `pid` has exited, without the variables `unset`.
///
/// # Errors
/// The waiting starter could not be started.
pub fn detach_after(pid: u32, dir: &Path, argv: &[String], unset: &[&str]) -> io::Result<Child> {
    programs().detach_after(pid, dir, argv, unset)
}

/// What runs `run` with what it is `given`, then `then` with the exit status in place of
/// [`EXIT_STATUS`], and exits with that status.
#[must_use]
pub fn supervised(run: &[String], given: Given<'_>, then: &[String]) -> Supervised {
    programs().supervised(run, given, then)
}

/// Start what [`supervised`] made as [`detach`] does.
///
/// # Errors
/// As [`detach`].
pub fn detach_supervised(made: &Supervised, dir: &Path, out: &Path) -> io::Result<Child> {
    let env: Vec<_> = made.env.iter().map(|(k, v)| (&**k, &**v)).collect();
    detach(dir, Some(out), &made.argv, &env)
}

/// The owner's command `text` (a gate, a prepare step, a notification), run by the platform's
/// shell, with `args` as its positional parameters where the shell takes them.
#[must_use]
pub fn owner_command(text: &str, args: &[&str]) -> Command {
    programs().owner_command(text, args, false)
}

/// The owner's command `text` with its error stream joined to its output.
#[must_use]
pub fn owner_command_merged(text: &str) -> Command {
    programs().owner_command(text, &[], true)
}

/// Everything a finished command printed: its output, then its errors.
#[must_use]
pub fn all_it_said(out: &Output) -> String {
    [&out.stdout, &out.stderr]
        .map(|part| String::from_utf8_lossy(part))
        .concat()
}

/// End `child` without cutting it off: it has `closes` to exit by itself, then it is asked to, and it
/// is killed only when it does neither.
///
/// # Errors
/// The child cannot be waited for or ended.
pub fn end_gently(child: &mut Child, closes: Duration) -> io::Result<Ended> {
    child.process.end_gently(closes)
}

/// How `child` ends, told once it does: a thread of its own waits for it, so whoever listens can
/// look at other things meanwhile, or stop listening.
#[must_use]
pub fn awaited(mut child: Child) -> Receiver<io::Result<Ended>> {
    let (tell, ended) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        // It is waited for all the same when nobody listens any more.
        let _ = tell.send(child.wait());
    });
    ended
}

/// The full path of `bin` on `PATH`, as a shell finds it.
#[must_use]
pub fn on_path(bin: &str) -> Option<PathBuf> {
    programs().on_path(bin)
}

/// Every place `bin` is on `PATH`, first match first.
#[must_use]
pub fn all_on_path(bin: &str) -> Vec<PathBuf> {
    programs().all_on_path(bin)
}

/// The program to start for `program`, spelled as the system starts it.
#[must_use]
pub fn invocable(program: &str) -> String {
    programs().invocable(program)
}

/// The POSIX shell `name`, such as `bash`.
#[must_use]
pub fn posix_shell(name: &str) -> PathBuf {
    programs().posix_shell(name)
}

/// Windows PowerShell, started without the module path of the PowerShell that started this
/// process: PowerShell 7 puts its own modules on `PSModulePath`, and Windows PowerShell then fails
/// to load the ones it ships, `Get-FileHash` among them. Without it, Windows PowerShell uses its own.
#[must_use]
pub fn windows_powershell_command() -> Command {
    let mut cmd = Command::new(programs().windows_powershell());
    cmd.env_remove("PSModulePath");
    cmd
}

/// Open `url` with the system's own handler: the default browser for a web address.
///
/// # Errors
/// The handler could not be started.
pub fn open_url(url: &str) -> io::Result<()> {
    programs().open_url(url)
}

/// Show the file or folder at `path` in the system's file manager, in the folder that holds it.
///
/// # Errors
/// No file manager could be started.
pub fn show_in_folder(path: &Path) -> io::Result<()> {
    programs().show_in_folder(path)
}

#[cfg(test)]
mod tests {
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
}
