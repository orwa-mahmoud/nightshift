//! The adapters for the computer's processes and for running other programs.

use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::time::Duration;

use nightshift_domain::ports::processes::{
    Alive, Inside, Listener, Listing, Processes, Row, Signal,
};
use nightshift_domain::ports::programs::{
    Child, Command, Ended, Finished, Given, Output, Process, Programs, Stdio, Supervised,
};

use super::{running, sys};
use crate::files::Opened;

/// The processes of the computer, as its system tells of them.
pub struct SystemProcesses;

impl Processes for SystemProcesses {
    fn alive(&self, pid: &str) -> Alive {
        super::pid_alive(pid)
    }

    fn start_time(&self, pid: &str) -> String {
        super::start_time(pid)
    }

    fn started(&self, pid: &str) -> Option<i64> {
        super::started(pid)
    }

    fn same_start(&self, pid: &str, was: &str, now: &str) -> bool {
        now.is_empty() || now == was || sys::earlier_start_times(pid).any(|said| said == was)
    }

    fn listing(&self) -> Listing {
        sys::listing()
    }

    fn sandbox_has_own_pids(&self) -> bool {
        cfg!(target_os = "linux")
    }

    fn parent(&self, pid: &str) -> Option<String> {
        super::parent(pid)
    }

    fn command_line(&self, pid: &str) -> Option<String> {
        super::command_line(pid)
    }

    fn folder(&self, pid: &str) -> Option<String> {
        super::cwd(pid)
    }

    fn inside_each(&self, folders: &[PathBuf]) -> Result<Vec<Vec<Inside>>, String> {
        super::inside_each(folders)
    }

    fn inside(&self, folder: &Path) -> Result<Vec<Inside>, String> {
        super::inside(folder)
    }

    fn open_files(&self, pid: u32) -> Vec<PathBuf> {
        sys::open_files(pid)
    }

    fn listeners(&self, pids: &[u32]) -> Vec<Listener> {
        super::listeners(pids)
    }

    fn named(&self, name: &str) -> Option<Vec<String>> {
        super::named(name)
    }

    fn table(&self) -> Option<Vec<Row>> {
        super::table()
    }

    fn commands(&self) -> Option<Vec<(u32, String)>> {
        super::commands()
    }

    fn variables(&self, pids: &[u32], names: &[&str]) -> Vec<(u32, String, String)> {
        super::variables(pids, names)
    }

    fn ancestor_named(&self, wanted: &[&str], from: u32) -> Option<String> {
        super::ancestor_named(wanted, from)
    }

    fn signal(&self, pid: u32, how: Signal) -> bool {
        super::signal(pid, how)
    }

    fn end_group(&self, pid: u32, how: Signal) -> bool {
        super::end_group(pid, how)
    }

    fn finished(&self, pid: &str) -> bool {
        super::finished(pid)
    }

    fn signal_name(&self, number: i32) -> String {
        super::signal_name(number)
    }

    fn system_name(&self) -> String {
        super::system_name()
    }
}

/// `stream` as the system takes it.
fn stream(from: Stdio) -> io::Result<std::process::Stdio> {
    Ok(match from {
        Stdio::Inherit => std::process::Stdio::inherit(),
        Stdio::Null => std::process::Stdio::null(),
        Stdio::Piped => std::process::Stdio::piped(),
        Stdio::File(file) => {
            let open = file.as_any().downcast_ref::<Opened>().ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "only a file on the disk can be a program's input or output",
                )
            })?;
            open.0.try_clone()?.into()
        }
    })
}

/// `command` as the system starts it. Its streams go with it: a file among them is given once.
pub(super) fn system_command(command: &mut Command) -> io::Result<std::process::Command> {
    let mut cmd = std::process::Command::new(&command.program);
    cmd.args(&command.args);
    for (name, value) in &command.env {
        match value {
            Some(value) => cmd.env(name, value),
            None => cmd.env_remove(name),
        };
    }
    if let Some(folder) = &command.folder {
        cmd.current_dir(folder);
    }
    if let Some(from) = command.stdin.take() {
        cmd.stdin(stream(from)?);
    }
    if let Some(to) = command.stdout.take() {
        cmd.stdout(stream(to)?);
    }
    if let Some(to) = command.stderr.take() {
        cmd.stderr(stream(to)?);
    }
    Ok(cmd)
}

fn ended(status: ExitStatus) -> Ended {
    #[cfg(unix)]
    let signal = std::os::unix::process::ExitStatusExt::signal(&status);
    #[cfg(not(unix))]
    let signal = None;
    Ended {
        code: status.code(),
        signal,
        said: status.to_string(),
    }
}

/// A program this one started.
struct Started(std::process::Child);

impl Process for Started {
    fn id(&self) -> u32 {
        self.0.id()
    }

    fn wait(&mut self) -> io::Result<Ended> {
        self.0.wait().map(ended)
    }

    fn try_wait(&mut self) -> io::Result<Option<Ended>> {
        self.0.try_wait().map(|status| status.map(ended))
    }

    fn kill(&mut self) -> io::Result<()> {
        self.0.kill()
    }

    fn end_gently(&mut self, closes: Duration) -> io::Result<Ended> {
        running::end_gently(&mut self.0, closes).map(ended)
    }
}

fn child(mut of: std::process::Child) -> Child {
    Child {
        stdin: of.stdin.take().map(|pipe| Box::new(pipe) as _),
        stdout: of.stdout.take().map(|pipe| Box::new(pipe) as _),
        stderr: of.stderr.take().map(|pipe| Box::new(pipe) as _),
        process: Box::new(Started(of)),
    }
}

/// The programs installed on the computer.
pub struct SystemPrograms;

impl Programs for SystemPrograms {
    fn start(&self, command: &mut Command) -> io::Result<Child> {
        system_command(command)?.spawn().map(child)
    }

    fn output(&self, command: &mut Command) -> io::Result<Output> {
        system_command(command)?.output().map(|out| Output {
            status: ended(out.status),
            stdout: out.stdout,
            stderr: out.stderr,
        })
    }

    fn status(&self, command: &mut Command) -> io::Result<Ended> {
        system_command(command)?.status().map(ended)
    }

    fn bounded(
        &self,
        mut command: Command,
        input: Option<Vec<u8>>,
        time: Duration,
        limit: usize,
    ) -> io::Result<Finished> {
        running::run_bounded_on(system_command(&mut command)?, input, time, limit)
    }

    fn detach(
        &self,
        folder: &Path,
        out: Option<&Path>,
        argv: &[String],
        env: &[(&str, &str)],
    ) -> io::Result<Child> {
        running::detach(folder, out, argv, env).map(child)
    }

    fn detach_after(
        &self,
        pid: u32,
        folder: &Path,
        argv: &[String],
        unset: &[&str],
    ) -> io::Result<Child> {
        running::detach_after(pid, folder, argv, unset).map(child)
    }

    fn owner_command(&self, text: &str, args: &[&str], merged: bool) -> Command {
        sys::owner_command(text, args, merged)
    }

    fn supervised(&self, run: &[String], given: Given<'_>, then: &[String]) -> Supervised {
        running::supervised(run, given, then)
    }

    fn on_path(&self, name: &str) -> Option<PathBuf> {
        super::on_path(name)
    }

    fn all_on_path(&self, name: &str) -> Vec<PathBuf> {
        super::find::all_on_path(name)
    }

    fn invocable(&self, name: &str) -> String {
        super::invocable(name)
    }

    fn posix_shell(&self, name: &str) -> PathBuf {
        super::posix_shell(name)
    }

    fn windows_powershell(&self) -> String {
        super::windows_powershell()
    }

    fn open_url(&self, url: &str) -> io::Result<()> {
        running::open_url(url)
    }

    fn show_in_folder(&self, path: &Path) -> io::Result<()> {
        running::show_in_folder(path)
    }
}
