//! Running other programs.

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::files::OpenFile;

/// Where a program's input comes from, or its output goes.
pub enum Stdio {
    /// Where this program's own does.
    Inherit,
    /// Nowhere.
    Null,
    /// To the one that started it.
    Piped,
    File(Box<dyn OpenFile>),
}

impl Stdio {
    #[must_use]
    pub fn null() -> Self {
        Self::Null
    }

    #[must_use]
    pub fn piped() -> Self {
        Self::Piped
    }

    #[must_use]
    pub fn inherit() -> Self {
        Self::Inherit
    }
}

/// A program to run, with what it is given.
pub struct Command {
    pub program: OsString,
    pub args: Vec<OsString>,
    /// Each variable set for it, or taken away; the rest it has from this program.
    pub env: Vec<(OsString, Option<OsString>)>,
    pub folder: Option<PathBuf>,
    pub stdin: Option<Stdio>,
    pub stdout: Option<Stdio>,
    pub stderr: Option<Stdio>,
}

impl Command {
    #[must_use]
    pub fn new(program: impl AsRef<OsStr>) -> Self {
        Self {
            program: program.as_ref().to_owned(),
            args: Vec::new(),
            env: Vec::new(),
            folder: None,
            stdin: None,
            stdout: None,
            stderr: None,
        }
    }

    pub fn arg(&mut self, arg: impl AsRef<OsStr>) -> &mut Self {
        self.args.push(arg.as_ref().to_owned());
        self
    }

    pub fn args<A: AsRef<OsStr>>(&mut self, args: impl IntoIterator<Item = A>) -> &mut Self {
        self.args
            .extend(args.into_iter().map(|a| a.as_ref().to_owned()));
        self
    }

    pub fn env(&mut self, name: impl AsRef<OsStr>, value: impl AsRef<OsStr>) -> &mut Self {
        let set = (name.as_ref().to_owned(), Some(value.as_ref().to_owned()));
        self.env.push(set);
        self
    }

    pub fn envs<N: AsRef<OsStr>, V: AsRef<OsStr>>(
        &mut self,
        all: impl IntoIterator<Item = (N, V)>,
    ) -> &mut Self {
        for (name, value) in all {
            self.env(name, value);
        }
        self
    }

    pub fn env_remove(&mut self, name: impl AsRef<OsStr>) -> &mut Self {
        self.env.push((name.as_ref().to_owned(), None));
        self
    }

    pub fn current_dir(&mut self, folder: impl AsRef<Path>) -> &mut Self {
        self.folder = Some(folder.as_ref().to_path_buf());
        self
    }

    pub fn stdin(&mut self, from: impl Into<Stdio>) -> &mut Self {
        self.stdin = Some(from.into());
        self
    }

    pub fn stdout(&mut self, to: impl Into<Stdio>) -> &mut Self {
        self.stdout = Some(to.into());
        self
    }

    pub fn stderr(&mut self, to: impl Into<Stdio>) -> &mut Self {
        self.stderr = Some(to.into());
        self
    }
}

/// How a program ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ended {
    /// Its exit status. None when a signal ended it.
    pub code: Option<i32>,
    /// The signal that ended it, where the system has signals.
    pub signal: Option<i32>,
    /// The same in the system's words.
    pub said: String,
}

impl Ended {
    #[must_use]
    pub fn success(&self) -> bool {
        self.code == Some(0)
    }

    #[must_use]
    pub fn code(&self) -> Option<i32> {
        self.code
    }

    #[must_use]
    pub fn signal(&self) -> Option<i32> {
        self.signal
    }
}

impl fmt::Display for Ended {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.said)
    }
}

/// What a program printed, and how it ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub status: Ended,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

/// What a program run under a time and an output limit left.
#[derive(Debug)]
pub struct Finished {
    /// Its exit status. None when a signal ended it, or when it was ended for running too long.
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    /// It had more to say than the limit, so it was ended and the rest is missing.
    pub cut: bool,
    pub timed_out: bool,
}

/// A program that was started.
pub trait Process: Send {
    fn id(&self) -> u32;
    /// Wait until it ends.
    ///
    /// # Errors
    /// The system does not say how it ended.
    fn wait(&mut self) -> io::Result<Ended>;
    /// How it ended, or none while it runs.
    ///
    /// # Errors
    /// The system does not say.
    fn try_wait(&mut self) -> io::Result<Option<Ended>>;
    /// End it at once.
    ///
    /// # Errors
    /// The system refuses.
    fn kill(&mut self) -> io::Result<()>;
    /// Give it `closes` to end by itself, then ask it to, then end it.
    ///
    /// # Errors
    /// The system does not say how it ended, or refuses to end it.
    fn end_gently(&mut self, closes: Duration) -> io::Result<Ended>;
}

/// A started program with the ends of its pipes.
pub struct Child {
    pub stdin: Option<Box<dyn Write + Send>>,
    pub stdout: Option<Box<dyn Read + Send>>,
    pub stderr: Option<Box<dyn Read + Send>>,
    pub process: Box<dyn Process>,
}

impl Child {
    #[must_use]
    pub fn id(&self) -> u32 {
        self.process.id()
    }

    /// Close its input and wait until it ends.
    ///
    /// # Errors
    /// The system does not say how it ended.
    pub fn wait(&mut self) -> io::Result<Ended> {
        drop(self.stdin.take());
        self.process.wait()
    }

    /// How it ended, or none while it runs.
    ///
    /// # Errors
    /// The system does not say.
    pub fn try_wait(&mut self) -> io::Result<Option<Ended>> {
        self.process.try_wait()
    }

    /// End it at once.
    ///
    /// # Errors
    /// The system refuses.
    pub fn kill(&mut self) -> io::Result<()> {
        self.process.kill()
    }

    /// Waits for it to end and gives what it wrote to the pipes it was given.
    ///
    /// # Errors
    /// It cannot be waited for, or a pipe not read.
    pub fn wait_with_output(mut self) -> io::Result<Output> {
        fn all_of(pipe: Option<Box<dyn Read + Send>>) -> io::Result<Vec<u8>> {
            let mut said = Vec::new();
            if let Some(mut pipe) = pipe {
                pipe.read_to_end(&mut said)?;
            }
            Ok(said)
        }
        drop(self.stdin.take());
        let errors = self.stderr.take();
        // Both are read at once: a program waits when either pipe is full.
        let errors = std::thread::spawn(move || all_of(errors));
        let stdout = all_of(self.stdout.take())?;
        let stderr = errors
            .join()
            .map_err(|_| io::Error::other("the reader of a program's errors stopped"))??;
        Ok(Output {
            status: self.wait()?,
            stdout,
            stderr,
        })
    }
}

/// The marks PowerShell takes for a single quote: the straight one and the typographic ones.
const SINGLE_QUOTES: [char; 5] = ['\'', '\u{2018}', '\u{2019}', '\u{201a}', '\u{201b}'];

/// `s` as one PowerShell literal: in single quotes, every mark PowerShell takes for one doubled.
#[must_use]
pub fn powershell_literal(s: &str) -> String {
    let mut out = String::from("'");
    for c in s.chars() {
        out.push(c);
        if SINGLE_QUOTES.contains(&c) {
            out.push(c);
        }
    }
    out.push('\'');
    out
}

/// What [`Programs::supervised`] puts in place of the word that stands for the exit status.
pub const EXIT_STATUS: &str = "{exit-status}";

/// What a supervised program is given beside its arguments.
#[derive(Clone, Copy, Default)]
pub struct Given<'a> {
    /// Variables for the program alone, not for the command that runs after it.
    pub env: &'a [(String, String)],
    /// Variables taken away from both.
    pub unset: &'a [&'a str],
    /// The file it reads as its input, removed once it is open.
    pub input: Option<&'a Path>,
}

/// A program and the command that runs once it ended, as one command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Supervised {
    pub argv: Vec<String>,
    pub env: Vec<(String, String)>,
}

/// The programs of the computer.
pub trait Programs: Send + Sync {
    /// Start a program and leave it running.
    ///
    /// # Errors
    /// It could not be started.
    fn start(&self, command: &mut Command) -> io::Result<Child>;
    /// Run a program to its end and keep what it prints, except where the command says where that
    /// goes. It gets no input unless the command says so.
    ///
    /// # Errors
    /// It could not be started.
    fn output(&self, command: &mut Command) -> io::Result<Output>;
    /// Run a program to its end, its input and output this program's own unless the command says
    /// otherwise.
    ///
    /// # Errors
    /// It could not be started.
    fn status(&self, command: &mut Command) -> io::Result<Ended>;
    /// Run a program for at most `time`, and keep at most `limit` bytes of what it prints. What it
    /// left running is not waited for.
    ///
    /// # Errors
    /// It could not be started, or its output could not be read.
    fn bounded(
        &self,
        command: Command,
        input: Option<Vec<u8>>,
        time: Duration,
        limit: usize,
    ) -> io::Result<Finished>;
    /// Start a program that outlives this one and its terminal, in `folder`, what it prints going
    /// to the end of `out`.
    ///
    /// # Errors
    /// No program is named, or it could not be started.
    fn detach(
        &self,
        folder: &Path,
        out: Option<&Path>,
        argv: &[String],
        env: &[(&str, &str)],
    ) -> io::Result<Child>;
    /// The same, starting once the process `pid` has ended, without the variables `unset`.
    ///
    /// # Errors
    /// It could not be started.
    fn detach_after(
        &self,
        pid: u32,
        folder: &Path,
        argv: &[String],
        unset: &[&str],
    ) -> io::Result<Child>;
    /// A command a person wrote as text, for the system's own shell, with `args` after it. With
    /// `merged`, what it prints as errors joins its output.
    fn owner_command(&self, text: &str, args: &[&str], merged: bool) -> Command;
    /// `run` as one command line that runs `then` once it ended, whatever ended it.
    fn supervised(&self, run: &[String], given: Given<'_>, then: &[String]) -> Supervised;
    /// Where the program called `name` is, as a shell finds it.
    fn on_path(&self, name: &str) -> Option<PathBuf>;
    /// Every place the program called `name` is on `PATH`, first match first. A path is itself,
    /// when it can be run.
    fn all_on_path(&self, name: &str) -> Vec<PathBuf> {
        self.on_path(name).into_iter().collect()
    }
    /// How the program called `name` is started: its file where the system needs that.
    fn invocable(&self, name: &str) -> String;
    /// The POSIX shell called `name`.
    fn posix_shell(&self, name: &str) -> PathBuf;
    /// Windows' own `PowerShell`.
    fn windows_powershell(&self) -> String;
    /// Open an address in the person's browser.
    ///
    /// # Errors
    /// No browser could be started.
    fn open_url(&self, url: &str) -> io::Result<()>;
    /// Show the file or folder at `path` in the system's own file manager, in the folder that holds it.
    ///
    /// # Errors
    /// No file manager could be started.
    fn show_in_folder(&self, path: &Path) -> io::Result<()>;
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_mark_powershell_takes_for_a_quote_is_doubled() {
        assert_eq!(
            super::powershell_literal("it's Dan\u{2019}s \u{2018}x\u{201a}\u{201b}"),
            "'it''s Dan\u{2019}\u{2019}s \u{2018}\u{2018}x\u{201a}\u{201a}\u{201b}\u{201b}'"
        );
    }
}
