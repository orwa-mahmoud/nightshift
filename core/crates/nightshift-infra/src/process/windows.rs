//! Processes as Windows tells of them, start them and end them.

#[allow(unsafe_code)]
mod native;

use std::fmt::Write as _;
use std::os::windows::process::CommandExt as _;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use nightshift_domain::ports::processes::{Alive, Inside, Listener, Listing, Row, Signal};
use nightshift_domain::ports::programs::{self, powershell_literal as literal, Given, EXIT_STATUS};

use super::table::program;

const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// The fields one WMI row prints, tab separated: pid, command line.
const ROW: &str =
    "ForEach-Object { \"{0}`t{1}\" -f $_.ProcessId, ($_.CommandLine -replace '[\\r\\n\\t]', ' ') }";

/// Nothing: Windows does not tell which folder another process works in. Each folder has to be one
/// that can be read.
pub fn inside(folders: &[PathBuf]) -> Result<Vec<(usize, Inside)>, String> {
    for folder in folders {
        std::fs::read_dir(folder)
            .map_err(|e| format!("{} cannot be read: {e}", folder.display()))?;
    }
    Ok(Vec::new())
}

/// None, as [`inside`] names no process to ask about.
pub fn listeners(_pids: &[u32]) -> Vec<Listener> {
    Vec::new()
}

/// None: Windows tells which files a process has open only to a program with more rights.
pub fn open_files(_pid: u32) -> Vec<PathBuf> {
    Vec::new()
}

/// Runs Windows PowerShell without the module path of the PowerShell that started this process:
/// PowerShell 7 puts its own modules on `PSModulePath`, and Windows PowerShell then fails to load
/// the ones it ships.
fn powershell(script: &str) -> programs::Command {
    let mut cmd = programs::Command::new(super::windows_powershell());
    cmd.env_remove("PSModulePath")
        .args(["-NoProfile", "-NonInteractive", "-Command", script]);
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
    let out = match super::adapter::system_command(&mut powershell(&script))
        .and_then(|mut asks| asks.stdin(Stdio::null()).output())
    {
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
pub fn listing() -> Listing {
    None
}

/// None: Windows gives the time itself, in no language, and it was always kept that way.
pub fn earlier_start_times(_pid: &str) -> impl Iterator<Item = String> {
    std::iter::empty()
}

pub fn started(pid: &str) -> Option<i64> {
    nightshift_domain::calendar::utc_epoch(&start_time(pid))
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
            .is_some_and(|(parent, child)| {
                parent > child + nightshift_domain::ports::processes::AGE_SLACK
            });
        let parent = if reused { 0 } else { found.parent };
        Some((parent, program(&found.exe)))
    }
}

/// The memory the process `pid` holds for itself, in bytes.
pub fn own_memory(pid: u32) -> Option<u64> {
    native::own_memory(pid)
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
                    group: None,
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

/// This system tells no program of another's environment.
pub fn variables(_: &[u32], _: &[&str]) -> Vec<(u32, String, String)> {
    Vec::new()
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
    let found = super::on_path(program);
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

/// Opens the file at `path` for a program to add its output to. A file opened only for adding stays
/// empty when a program of Git for Windows, its `sh` say, is given it, so it is open for writing,
/// at its end.
pub fn open_output(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(path)?;
    std::io::Seek::seek(&mut file, std::io::SeekFrom::End(0))?;
    Ok(file)
}

pub fn keep_own_handles() {
    native::keep_own_handles();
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

pub fn supervised(run: &[String], given: Given<'_>, then: &[String]) -> Vec<String> {
    let mut script = String::new();
    for name in given.unset {
        nightshift_domain::put!(
            script,
            "Remove-Item -LiteralPath {} -ErrorAction SilentlyContinue; ",
            literal(&format!("Env:{name}"))
        );
    }
    for (at, (name, _)) in (0..).zip(given.env) {
        let handed = literal(&format!("Env:{}", super::running::handed(at)));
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
            if w == EXIT_STATUS {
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

pub fn owner_command(text: &str, _args: &[&str], merged: bool) -> programs::Command {
    if merged {
        powershell(&format!("& {{ {text} }} 2>&1"))
    } else {
        powershell(text)
    }
}
