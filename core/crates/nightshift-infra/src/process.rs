//! The one place the core asks the system about processes and starts them: is a pid alive and
//! still the process that was recorded, what runs under it, how to stop it, and how to start a
//! program detached or run an owner's command. Every other module goes through these functions,
//! so the platform split lives here alone: `ps`, `kill`, `lsof` and `sh` on Unix, with Linux's own
//! files where `ps` is not installed; on Windows the system's process list, CIM (`Win32_Process`)
//! for command lines, `taskkill` and PowerShell.

mod adapter;
pub(crate) mod find;
#[cfg(target_os = "macos")]
mod macos;
pub(crate) mod own_memory;
mod running;
mod table;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

use nightshift_domain::ports::processes::{Alive, Inside, Listener, Signal};
use nightshift_domain::words::is_digits;

#[cfg(unix)]
use unix as sys;
#[cfg(windows)]
use windows as sys;

pub use adapter::{SystemProcesses, SystemPrograms};
use find::{invocable, on_path};
pub(crate) use running::run_bounded;
use table::{ancestor_named, commands, table, variables};

/// Whether a process with this id is running.
fn pid_alive(pid: &str) -> Alive {
    if !is_digits(pid) {
        return Alive::Invalid;
    }
    sys::alive(pid)
}

/// The start time the system reports for a process, trimmed, or empty.
fn start_time(pid: &str) -> String {
    if !is_digits(pid) {
        return String::new();
    }
    sys::start_time(pid)
}

/// When a process started, in UNIX seconds, to the second or so; `None` when the system cannot say.
fn started(pid: &str) -> Option<i64> {
    is_digits(pid).then(|| sys::started(pid)).flatten()
}

/// Windows PowerShell, from the system folder every Windows install keeps it in, so a `PATH`
/// without it still finds it; the bare name, found on `PATH`, when `SystemRoot` is not set.
fn windows_powershell() -> String {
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
fn posix_shell(name: &str) -> std::path::PathBuf {
    let beside_git = || {
        let git = on_path("git")?;
        git.ancestors()
            .skip(1)
            .map(|dir| dir.join("bin").join(format!("{name}.exe")))
            .find(|shell| shell.is_file())
    };
    cfg!(windows)
        .then(beside_git)
        .flatten()
        .or_else(|| on_path(name))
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
fn parent(pid: &str) -> Option<String> {
    is_digits(pid).then(|| sys::parent(pid)).flatten()
}

/// A process's full command line; `None` when the system cannot say.
fn command_line(pid: &str) -> Option<String> {
    is_digits(pid).then(|| sys::command_line(pid)).flatten()
}

/// A process's working folder; `None` when the system cannot say (Windows does not tell another
/// process's working folder without native calls).
fn cwd(pid: &str) -> Option<String> {
    is_digits(pid).then(|| sys::cwd(pid)).flatten()
}

/// The processes at work inside `folder`, this one left out. Windows does not tell another
/// process's folder and answers none, and refuses to move or remove a folder one works in.
///
/// # Errors
/// The system cannot list what processes have open.
fn inside(folder: &std::path::Path) -> Result<Vec<Inside>, String> {
    let folder = std::fs::canonicalize(folder)
        .map_err(|e| format!("{} cannot be opened: {e}", folder.display()))?;
    Ok(inside_each(&[folder])?.pop().unwrap_or_default())
}

/// As [`inside`], for each of `folders`, whose links are followed already, at the cost of one.
///
/// # Errors
/// The system cannot list what processes have open.
fn inside_each(folders: &[std::path::PathBuf]) -> Result<Vec<Vec<Inside>>, String> {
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

/// Where the processes `pids` wait for TCP connections; none when the system does not tell.
fn listeners(pids: &[u32]) -> Vec<Listener> {
    if pids.is_empty() {
        return Vec::new();
    }
    let mut found = sys::listeners(pids);
    found.sort();
    found.dedup();
    found
}

/// The pids of processes whose program is exactly `name`; `None` when the table cannot be read.
fn named(name: &str) -> Option<Vec<String>> {
    sys::named(name)
}

/// Ask `pid` to end. `true` when the request was delivered.
fn signal(pid: u32, how: Signal) -> bool {
    pid > 1 && sys::signal(pid, how)
}

/// Ask `pid` to end with everything it started: its process group on Unix (the pid alone when it
/// leads none), its process tree on Windows. `true` when the request was delivered.
fn end_group(pid: u32, how: Signal) -> bool {
    pid > 1 && sys::end_group(pid, how)
}

/// Whether a running `pid` has in fact finished and waits only to be reaped.
fn finished(pid: &str) -> bool {
    is_digits(pid) && sys::finished(pid)
}

/// The name of signal `n`, as the system's `kill -l` gives it; empty where processes end without
/// signals.
fn signal_name(n: i32) -> String {
    sys::signal_name(n)
}

/// The operating system's name, as `uname -s` prints it on Unix.
fn system_name() -> String {
    sys::system_name()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use nightshift_domain::ports::programs::{
        Child, Given, Programs as _, Supervised, EXIT_STATUS,
    };

    use super::table::{centiseconds, program};
    use super::{filetime_text, SystemPrograms};

    /// A number no other test's folder has.
    fn test_number() -> u64 {
        use nightshift_domain::ports::random::Random as _;
        crate::random::SystemRandom.number()
    }

    /// Start `made` in `dir`, its output in `out`.
    fn start(made: &Supervised, dir: &Path, out: &Path) -> std::io::Result<Child> {
        let env: Vec<_> = made.env.iter().map(|(k, v)| (&**k, &**v)).collect();
        SystemPrograms.detach(dir, Some(out), &made.argv, &env)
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
    #[cfg(unix)]
    fn only_the_variables_asked_for_are_told_of_a_process() {
        let own = std::process::id();
        let held = std::env::var("PATH").expect("a PATH");
        let first = held.split_whitespace().next().unwrap_or_default();
        assert_eq!(
            super::variables(&[own], &["PATH", "NO_SUCH_VARIABLE"]),
            [(own, "PATH".to_owned(), first.to_owned())]
        );
        assert_eq!(super::variables(&[own], &[]), []);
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
        let left = SystemPrograms.owner_command("echo up; sleep 30 &", &[], false);
        let done = SystemPrograms
            .bounded(left, None, Duration::from_secs(20), 1024)
            .expect("it runs");
        assert_eq!((done.code, done.stdout.as_slice()), (Some(0), &b"up\n"[..]));
        let waits = SystemPrograms.owner_command("echo up; sleep 30 & wait", &[], false);
        let done = SystemPrograms
            .bounded(waits, None, Duration::from_secs(1), 1024)
            .expect("it runs");
        assert!(done.timed_out);
        assert_eq!(done.stdout, b"up\n");
        assert!(
            began.elapsed() < Duration::from_secs(20),
            "{:?}",
            began.elapsed()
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
        let dir = std::env::temp_dir().join(format!("ns-supervised-{}", test_number()));
        std::fs::create_dir_all(&dir).unwrap();
        let (input, out) = (dir.join("it's input"), dir.join("out"));
        std::fs::write(&input, "the prompt").unwrap();
        let says = "cat; echo \" $KEY\"; exit 3";
        let run = ["sh", "-c", says].map(str::to_owned);
        let then = ["sh", "-c", "echo after $1 ${KEY-none}", "sh", EXIT_STATUS];
        let env = [("KEY".to_owned(), "it's $ecret".to_owned())];
        let given = Given {
            env: &env,
            input: Some(&input),
            ..Given::default()
        };
        let made = SystemPrograms.supervised(&run, given, &then.map(str::to_owned));
        assert!(
            !made.argv.iter().any(|a| a.contains("$ecret")),
            "{:?}",
            made.argv
        );
        let code = start(&made, &dir, &out).unwrap().wait().unwrap().code();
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
        let dir = std::env::temp_dir().join(format!("ns-adds-{}", test_number()));
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("out");
        for run in [&["sh", "-c", "echo first"][..], &["git", "--version"]] {
            let argv: Vec<String> = run.iter().map(|w| (*w).to_owned()).collect();
            let mut child = SystemPrograms.detach(&dir, Some(&out), &argv, &[]).unwrap();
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
        let dir = std::env::temp_dir().join(format!("ns-written-{}", test_number()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = |name: &str, text: &str| {
            let file = dir.join(name);
            std::fs::write(&file, text).unwrap();
            ["sh".to_owned(), file.display().to_string()]
        };
        let run = script("run.sh", "echo \"You've hit your limit\"\nexit 3\n");
        let mut then = script("then.sh", "cp out seen\necho \"$1\" >code\n").to_vec();
        then.push(EXIT_STATUS.to_owned());
        let made = SystemPrograms.supervised(&run, Given::default(), &then);
        let ended = start(&made, &dir, &dir.join("out"))
            .unwrap()
            .wait()
            .unwrap();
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
