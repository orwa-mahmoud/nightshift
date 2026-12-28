//! The one place the core asks the system about processes and starts them: is a pid alive and
//! still the process that was recorded, what runs under it, how to stop it, and how to start a
//! program detached or run an owner's command. Every other module goes through these functions,
//! so the platform split lives here alone: `ps`, `kill`, `lsof` and `sh` on Unix, with Linux's own
//! files where `ps` is not installed; on Windows the system's process list, CIM (`Win32_Process`)
//! for command lines, `taskkill` and PowerShell.

pub mod own_memory;
mod running;
mod table;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

use std::collections::HashMap;
use std::process::Command;
use std::sync::{Arc, LazyLock};

#[cfg(unix)]
use unix as sys;
#[cfg(windows)]
use windows as sys;

pub use running::{
    all_it_said, awaited, detach, detach_after, end_gently, open_url, owner_command,
    owner_command_merged, run_bounded, run_bounded_on, supervised, Finished, Given, Supervised,
    EXIT_STATUS,
};
pub use table::{ancestor, ancestor_named, centiseconds, commands, parents, table, tree, Row};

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

fn numeric(pid: &str) -> bool {
    !pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit())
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
    /// The folder is its working folder, or holds its program: it runs from there. Else it only has
    /// a file there open.
    pub runs: bool,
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
    Ok(inside_each(&[folder])?.pop().unwrap_or_default())
}

/// As [`inside`], for each of `folders`, whose links are followed already, at the cost of one.
///
/// # Errors
/// The system cannot list what processes have open.
pub fn inside_each(folders: &[std::path::PathBuf]) -> Result<Vec<Vec<Inside>>, String> {
    let mut found: Vec<Vec<Inside>> = vec![Vec::new(); folders.len()];
    for (at, one) in sys::inside(folders)? {
        if one.pid == std::process::id() {
            continue;
        }
        match found[at].iter_mut().find(|known| known.pid == one.pid) {
            Some(known) => known.runs |= one.runs,
            None => found[at].push(one),
        }
    }
    for all in &mut found {
        all.sort_by_key(|one| one.pid);
    }
    Ok(found)
}

/// An address a process waits for connections at.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Listener {
    pub pid: u32,
    pub ip: std::net::IpAddr,
    pub port: u16,
}

/// Where the processes `pids` wait for TCP connections; none when the system does not tell.
#[must_use]
pub fn listeners(pids: &[u32]) -> Vec<Listener> {
    if pids.is_empty() {
        return Vec::new();
    }
    let mut found = sys::listeners(pids);
    found.sort();
    found.dedup();
    found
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

#[cfg(test)]
mod tests {
    use super::table::{centiseconds, program, tree, Row};
    use super::{filetime_text, parents};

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

    /// A server that a command leaves running keeps the command's output open.
    #[cfg(unix)]
    #[test]
    fn a_command_that_leaves_a_server_running_is_answered_when_it_ends() {
        use std::time::Duration;
        let began = std::time::Instant::now();
        let left = super::owner_command("echo up; sleep 30 &", &[]);
        let done = super::run_bounded(left, Duration::from_secs(20), 1024).expect("it runs");
        assert_eq!((done.code, done.stdout.as_slice()), (Some(0), &b"up\n"[..]));
        let waits = super::owner_command("echo up; sleep 30 & wait", &[]);
        let done = super::run_bounded(waits, Duration::from_secs(1), 1024).expect("it runs");
        assert!(done.timed_out);
        assert_eq!(done.stdout, b"up\n");
        assert!(
            began.elapsed() < Duration::from_secs(20),
            "{:?}",
            began.elapsed()
        );
    }

    #[test]
    fn every_mark_powershell_takes_for_a_quote_is_doubled() {
        assert_eq!(
            super::powershell_literal("it's Dan\u{2019}s \u{2018}x\u{201a}\u{201b}"),
            "'it''s Dan\u{2019}\u{2019}s \u{2018}\u{2018}x\u{201a}\u{201a}\u{201b}\u{201b}'"
        );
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

    /// Each start of an agent adds to the output of the one before, whoever writes it.
    #[test]
    fn a_program_started_again_adds_to_its_output() {
        let dir = std::env::temp_dir().join(format!("ns-adds-{}", crate::ids::random_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("out");
        for run in [&["sh", "-c", "echo first"][..], &["git", "--version"]] {
            let argv: Vec<String> = run.iter().map(|w| (*w).to_owned()).collect();
            let mut child = super::detach(&dir, Some(&out), &argv, &[]).unwrap();
            assert!(child.wait().unwrap().success());
        }
        let said = std::fs::read_to_string(&out).unwrap();
        let lines: Vec<&str> = said.lines().collect();
        assert!(
            matches!(lines[..], ["first", version] if version.starts_with("git version")),
            "{said}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// What records a program's end reads why it failed from its output, so all of it is written by
    /// then, on every system.
    #[test]
    fn a_supervised_program_has_written_its_output_when_its_end_is_recorded() {
        let dir = std::env::temp_dir().join(format!("ns-written-{}", crate::ids::random_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = |name: &str, text: &str| {
            let file = dir.join(name);
            std::fs::write(&file, text).unwrap();
            ["sh".to_owned(), file.display().to_string()]
        };
        let run = script("run.sh", "echo \"You've hit your limit\"\nexit 3\n");
        let mut then = script("then.sh", "cp out seen\necho \"$1\" >code\n").to_vec();
        then.push(super::EXIT_STATUS.to_owned());
        let made = super::supervised(&run, super::Given::default(), &then);
        let ended = made.detach(&dir, &dir.join("out")).unwrap().wait().unwrap();
        let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap_or_default();
        assert_eq!(
            (read("seen").trim(), read("code").trim(), ended.code()),
            ("You've hit your limit", "3", Some(3)),
            "in the end: {}",
            read("out")
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_program_name_drops_its_folder_and_exe() {
        assert_eq!(program("/usr/local/bin/claude"), "claude");
        assert_eq!(program("C:\\Tools\\Codex.EXE"), "Codex");
        assert_eq!(program("node"), "node");
    }
}
