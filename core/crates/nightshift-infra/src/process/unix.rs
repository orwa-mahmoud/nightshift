//! Processes as macOS and Linux tell of them, start them and end them.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::LazyLock;

use nightshift_domain::ports::processes::{Alive, Inside, Listener, Listing, Row, Signal};
use nightshift_domain::ports::programs::{self, Given, EXIT_STATUS};

use super::table::program;
use crate::proc_files::{self, Entry};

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

extern "C" {
    fn kill(pid: i32, signal: i32) -> i32;
}

/// What `kill -0` says, without starting it.
#[allow(unsafe_code)]
fn asked(pid: i32) -> std::io::Result<()> {
    // SAFETY: it reads nothing of this program, and signal 0 is sent to nobody.
    match unsafe { kill(pid, 0) } {
        0 => Ok(()),
        _ => Err(std::io::Error::last_os_error()),
    }
}

/// What macOS itself says of `pid`; `None` on Linux, and for another user's process.
#[cfg(target_os = "macos")]
fn told(pid: &str) -> Option<super::macos::Process> {
    super::macos::process(pid.parse().ok()?)
}

/// The words the process `pid` was started with, as macOS has them.
#[cfg(target_os = "macos")]
fn words(pid: &str) -> Option<super::macos::Words> {
    super::macos::words(pid.parse().ok()?)
}

/// The state of a process as one letter, with what else `ps` adds to it.
fn state(pid: &str) -> Option<String> {
    ps(pid, &["-o", "stat="])
        .map(|s| s.trim().to_owned())
        .or_else(|| Entry::of(pid).map(|e| e.state))
}

/// Whether the process ended and waits to be collected.
fn is_left(pid: &str) -> bool {
    #[cfg(target_os = "macos")]
    if let Some(process) = told(pid) {
        return process.ended;
    }
    state(pid).is_some_and(|s| s.starts_with('Z'))
}

pub fn alive(pid: &str) -> Alive {
    let Ok(id) = pid.parse() else {
        return Alive::Unknown;
    };
    match asked(id) {
        // A process that ended keeps its id until its parent collects it; it runs nothing.
        Ok(()) if is_left(pid) => Alive::No,
        Ok(()) => Alive::Yes,
        Err(e) if e.raw_os_error() == Some(NO_SUCH_PROCESS) => Alive::No,
        Err(_) => Alive::Unknown,
    }
}

/// The system's number for a process that is not there.
const NO_SUCH_PROCESS: i32 = 3;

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

/// A start as `ps` writes it.
#[cfg(target_os = "macos")]
fn as_ps_writes(started: i64) -> String {
    chrono::DateTime::from_timestamp(started, 0)
        .map_or_default(|at| at.format("%a %b %e %H:%M:%S %Y").to_string())
}

/// `ps` writes the time in the language and the time zone of whoever asks, so both are fixed:
/// the same process reads the same from a terminal, a scheduler and the app.
fn start_by_the_clock(pid: &str) -> String {
    #[cfg(target_os = "macos")]
    if let Some(process) = told(pid) {
        return as_ps_writes(process.started);
    }
    let mut cmd = Command::new("ps");
    cmd.args(["-o", "lstart=", "-p", pid])
        .env("LC_ALL", "C")
        .env("TZ", "UTC0");
    said(cmd)
}

/// Every process, as [`alive`] and [`start_time`] tell each: one that ended and was not
/// collected runs nothing, and another user's may not be asked about. macOS leaves those out.
pub fn listing() -> Listing {
    #[cfg(target_os = "macos")]
    return Some(
        super::macos::ids()?
            .into_iter()
            .filter_map(super::macos::process)
            .map(|one| {
                let alive = if one.ended { Alive::No } else { Alive::Yes };
                (one.pid, (alive, as_ps_writes(one.started)))
            })
            .collect(),
    );
    #[cfg(not(target_os = "macos"))]
    listing_by_ps()
}

#[cfg(not(target_os = "macos"))]
fn listing_by_ps() -> Listing {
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
    let told = |(pid, user, state, start): (u32, &str, &str, &str)| -> (u32, (Alive, String)) {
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
#[cfg(not(target_os = "macos"))]
const ROOT: &str = "0";

/// The id, the user, the state and the start in one line of [`listing`]. The start holds
/// spaces, and keeps them as [`start_time`] does.
#[cfg(not(target_os = "macos"))]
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
    #[cfg(target_os = "macos")]
    if let Some(process) = told(pid) {
        return Some(process.started);
    }
    let lived = match ps(pid, &["-o", "etime="]) {
        Some(said) => super::table::centiseconds(&said)? / 100,
        None => Entry::of(pid)?.age()?,
    };
    Some(crate::clock::epoch_now() - lived)
}

pub fn parent(pid: &str) -> Option<String> {
    #[cfg(target_os = "macos")]
    if let Some(process) = told(pid) {
        return Some(process.parent.to_string());
    }
    ps(pid, &["-o", "ppid="])
        .map(|p| p.chars().filter(|c| !c.is_whitespace()).collect())
        .or_else(|| Entry::of(pid).map(|e| e.parent.to_string()))
}

/// A command line as `ps` shows it: a tab or a line end inside a word is its code, so it does not read
/// as the end of the word.
#[cfg(target_os = "macos")]
fn as_ps_shows(line: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(line.len());
    for c in line.chars() {
        if c.is_ascii_control() {
            let _ = write!(out, "\\{:03o}", u32::from(c));
        } else {
            out.push(c);
        }
    }
    out
}

pub fn command_line(pid: &str) -> Option<String> {
    #[cfg(target_os = "macos")]
    if let Some(words) = words(pid) {
        return Some(as_ps_shows(&words.given.join(" ")));
    }
    ps(pid, &["-ww", "-o", "args="])
        .or_else(|| proc_files::command_line(pid))
        .filter(|a| !a.is_empty())
}

pub fn cwd(pid: &str) -> Option<String> {
    #[cfg(target_os = "macos")]
    if let Some(folder) = pid.parse().ok().and_then(super::macos::cwd) {
        return Some(folder.display().to_string());
    }
    if let Ok(p) = std::fs::read_link(format!("/proc/{pid}/cwd")) {
        return Some(p.display().to_string());
    }
    lsof(&["-a", "-p", pid, "-d", "cwd", "-Fn"])?
        .lines()
        .find_map(|l| l.strip_prefix('n').map(str::to_owned))
}

/// Folders, and the place each has among those asked about.
struct Holders<'a>(HashMap<&'a Path, usize>);

impl<'a> Holders<'a> {
    fn of(folders: &'a [PathBuf]) -> Self {
        let mut places = HashMap::with_capacity(folders.len());
        for (at, folder) in folders.iter().enumerate() {
            places.entry(folder.as_path()).or_insert(at);
        }
        Self(places)
    }

    /// The place of the first of them that is or holds `path`.
    fn holder(&self, path: &Path) -> Option<usize> {
        path.ancestors()
            .filter_map(|folder| self.0.get(folder).copied())
            .min()
    }
}

/// As `/proc` has it: what may not be read belongs to another user.
fn inside_proc(folders: &[PathBuf]) -> Vec<(usize, Inside)> {
    let holders = Holders::of(folders);
    let leads = |link: &Path| holders.holder(&std::fs::read_link(link).ok()?);
    let mut out = Vec::new();
    for pid in proc_files::ids().unwrap_or_default() {
        let own = Path::new("/proc").join(pid.to_string());
        let name = std::fs::read_to_string(own.join("comm")).unwrap_or_default();
        let mut found = |at: Option<usize>, runs: bool| {
            out.extend(at.map(|at| {
                let name = name.trim().to_owned();
                (at, Inside { pid, name, runs })
            }));
        };
        found(leads(&own.join("cwd")), true);
        found(leads(&own.join("exe")), true);
        let open = std::fs::read_dir(own.join("fd")).into_iter().flatten();
        for fd in open.flatten() {
            found(leads(&fd.path()), false);
        }
    }
    out
}

/// The files a process has open, where this user may see them.
pub fn open_files(pid: u32) -> Vec<PathBuf> {
    #[cfg(target_os = "macos")]
    return super::macos::open_files(pid);
    #[cfg(not(target_os = "macos"))]
    std::fs::read_dir(format!("/proc/{pid}/fd"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|fd| std::fs::read_link(fd.path()).ok())
        .filter(|path| path.is_absolute())
        .collect()
}

/// Whether Linux's own files tell of processes.
fn has_proc() -> bool {
    std::fs::symlink_metadata("/proc/self/cwd").is_ok()
}

/// The processes inside each of `folders`, by the folder's place among them. One process may come
/// several times.
pub fn inside(folders: &[PathBuf]) -> Result<Vec<(usize, Inside)>, String> {
    if has_proc() {
        return Ok(inside_proc(folders));
    }
    #[cfg(target_os = "macos")]
    let found = inside_macos(folders);
    #[cfg(not(target_os = "macos"))]
    let found = None;
    found.ok_or_else(|| "the system did not say what processes there are".to_owned())
}

/// As macOS has it: another user's process is left out.
#[cfg(target_os = "macos")]
fn inside_macos(folders: &[PathBuf]) -> Option<Vec<(usize, Inside)>> {
    use super::macos;
    let holders = Holders::of(folders);
    let mut out = Vec::new();
    for one in macos::ids()?.into_iter().filter_map(macos::process) {
        let runs_from = macos::cwd(one.pid)
            .into_iter()
            .chain(macos::loaded(one.pid))
            .map(|path| (path, true));
        let has_open = macos::open_files(one.pid).into_iter().map(|p| (p, false));
        out.extend(runs_from.chain(has_open).filter_map(|(path, runs)| {
            let (pid, name) = (one.pid, one.name.clone());
            Some((holders.holder(&path)?, Inside { pid, name, runs }))
        }));
    }
    Some(out)
}

/// As `/proc` has it: the sockets that listen, each found again among a process's open files.
fn listeners_proc(pids: &[u32]) -> Vec<Listener> {
    let sockets: Vec<(String, IpAddr, u16)> = ["/proc/net/tcp", "/proc/net/tcp6"]
        .into_iter()
        .filter_map(|table| std::fs::read_to_string(table).ok())
        .flat_map(|text| {
            text.lines()
                .filter_map(proc_files::listening)
                .collect::<Vec<_>>()
        })
        .collect();
    let mut out = Vec::new();
    for &pid in pids {
        let open = std::fs::read_dir(format!("/proc/{pid}/fd"));
        for fd in open.into_iter().flatten().flatten() {
            let Ok(link) = std::fs::read_link(fd.path()) else {
                continue;
            };
            let link = link.to_string_lossy();
            let found = sockets
                .iter()
                .find(|(inode, ..)| link == format!("socket:[{inode}]"));
            out.extend(found.map(|&(_, ip, port)| Listener { pid, ip, port }));
        }
    }
    out
}

/// The address in a line of `lsof`: `*:3000`, `127.0.0.1:3000` or `[::1]:3000`.
fn address(said: &str) -> Option<(IpAddr, u16)> {
    let (ip, port) = said.rsplit_once(':')?;
    let ip = match ip.trim_start_matches('[').trim_end_matches(']') {
        "*" => IpAddr::V4(Ipv4Addr::UNSPECIFIED),
        ip => ip.parse().ok()?,
    };
    Some((ip, port.parse().ok()?))
}

pub fn listeners(pids: &[u32]) -> Vec<Listener> {
    if has_proc() {
        return listeners_proc(pids);
    }
    let of = pids
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let args = [
        "-nP",
        "-w",
        "-a",
        "-iTCP",
        "-sTCP:LISTEN",
        "-Fpn",
        "-p",
        &of,
    ];
    let said = lsof(&args).unwrap_or_default();
    let mut pid = 0;
    let mut out = Vec::new();
    for line in said.lines() {
        match line.split_at_checked(1) {
            Some(("p", id)) => pid = id.parse().unwrap_or(0),
            Some(("n", at)) => {
                out.extend(address(at).map(|(ip, port)| Listener { pid, ip, port }));
            }
            _ => {}
        }
    }
    out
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
        #[cfg(target_os = "macos")]
        if let Some((process, words)) = told(&pid).zip(words(&pid)) {
            return Some((process.parent, program(words.given.first()?)));
        }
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
        group: Some(entry.group),
        cpu: Some(entry.cpu),
        memory: proc_files::memory(&id),
        age: entry.age(),
        name: program(&entry.name),
    })
}

pub fn table() -> Option<Vec<Row>> {
    let mut cmd = ps_naming();
    cmd.args([
        "-ax", "-o", "pid=", "-o", "ppid=", "-o", "pgid=", "-o", "time=", "-o", "rss=", "-o",
        "etime=", "-o", "comm=",
    ]);
    let Some(out) = quiet(cmd).filter(|out| out.status.success()) else {
        return Some(proc_files::ids()?.into_iter().filter_map(row).collect());
    };
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    Some(
        text.lines()
            .filter_map(|line| {
                let mut f = line.split_whitespace();
                let (pid, parent, group) = (f.next()?, f.next()?, f.next()?);
                let (time, resident, elapsed) = (f.next()?, f.next()?, f.next()?);
                let comm: Vec<&str> = f.collect();
                Some(Row {
                    pid: pid.parse().ok()?,
                    parent: parent.parse().ok()?,
                    group: group.parse().ok(),
                    cpu: super::table::centiseconds(time),
                    memory: resident.parse::<u64>().ok().map(|kib| kib * 1024),
                    age: super::table::centiseconds(elapsed).map(|c| c / 100),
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

/// The variables `names` among the words of one process's environment.
fn picked<'a>(
    pid: u32,
    words: impl Iterator<Item = &'a str>,
    names: &[&str],
) -> Vec<(u32, String, String)> {
    words
        .filter_map(|word| word.split_once('='))
        .filter(|(name, value)| names.contains(name) && !value.is_empty())
        .map(|(name, value)| {
            let value = value.split_whitespace().next().unwrap_or_default();
            (pid, name.to_owned(), value.to_owned())
        })
        .collect()
}

pub fn variables(pids: &[u32], names: &[&str]) -> Vec<(u32, String, String)> {
    if pids.is_empty() || names.is_empty() {
        return Vec::new();
    }
    if proc_files::ids().is_some() {
        return pids
            .iter()
            .filter_map(|pid| Some((*pid, proc_files::environment(&pid.to_string())?)))
            .flat_map(|(pid, held)| picked(pid, held.split('\0'), names))
            .collect();
    }
    #[cfg(target_os = "macos")]
    return pids
        .iter()
        .filter_map(|pid| Some((*pid, super::macos::words(*pid)?.environment)))
        .flat_map(|(pid, held)| picked(pid, held.iter().map(String::as_str), names))
        .collect();
    #[cfg(not(target_os = "macos"))]
    variables_by_ps(pids, names)
}

#[cfg(not(target_os = "macos"))]
fn variables_by_ps(pids: &[u32], names: &[&str]) -> Vec<(u32, String, String)> {
    let ids: Vec<String> = pids.iter().map(u32::to_string).collect();
    let mut cmd = ps_naming();
    cmd.args(["eww", "-o", "pid=", "-o", "command=", "-p", &ids.join(",")]);
    let Some(out) = quiet(cmd) else {
        return Vec::new();
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| {
            let (pid, rest) = line.trim_start().split_once(char::is_whitespace)?;
            Some(picked(pid.parse().ok()?, rest.split_whitespace(), names))
        })
        .flatten()
        .collect()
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
    #[cfg(target_os = "macos")]
    if let Some(process) = told(pid) {
        return process.ended;
    }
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

/// Starts a session of its own, and closes every file its starter left open.
const PERL_SESSION: &str =
    "POSIX::setsid(); POSIX::close($_) for 3..1023; exec @ARGV or die \"exec: $!\\n\"";
/// Closes the files a shell can name, where no `perl` is installed.
const SHELL_CLOSES: &str = "exec 3>&- 4>&- 5>&- 6>&- 7>&- 8>&- 9>&-; exec \"$@\"";

/// A command that runs `program` in a session of its own: through `nohup`, and `perl`'s or
/// `setsid`'s session start where one is installed, else in a process group of its own. It keeps no
/// file its starter was given: whoever reads a pipe among them would wait for it to end.
pub fn detached(program: &str, args: &[String]) -> Command {
    let mut cmd = Command::new("nohup");
    if super::on_path("perl").is_some() {
        cmd.args(["perl", "-MPOSIX", "-e", PERL_SESSION]);
    } else {
        if super::on_path("setsid").is_some() {
            cmd.arg("setsid");
        } else {
            use std::os::unix::process::CommandExt as _;
            cmd.process_group(0);
        }
        cmd.args(["sh", "-c", SHELL_CLOSES, "ns-detached"]);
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

/// Opens the file at `path` for a program to add its output to.
pub fn open_output(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
}

pub fn supervised(run: &[String], given: Given<'_>, then: &[String]) -> Vec<String> {
    let mut script = String::from("trap : TERM INT HUP; ");
    if !given.unset.is_empty() {
        script.push_str("unset ");
        script.push_str(&given.unset.join(" "));
        script.push_str("; ");
    }
    // The program's own shell, so what it is given stays out of what runs after it.
    script.push_str("rc=127; if [ \"$#\" -gt 0 ]; then ( ");
    for (at, (name, _)) in (0..).zip(given.env) {
        let handed = super::running::handed(at);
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
        nightshift_domain::put!(script, " unset {};", super::running::handed(at));
    }
    for w in then {
        script.push(' ');
        if w == EXIT_STATUS {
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

pub fn owner_command(text: &str, args: &[&str], merged: bool) -> programs::Command {
    let mut cmd = programs::Command::new("sh");
    let script = if merged {
        format!("exec 2>&1; {text}")
    } else {
        text.to_owned()
    };
    cmd.arg("-c").arg(script).arg("nightshift").args(args);
    cmd
}
