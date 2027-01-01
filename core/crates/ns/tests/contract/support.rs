//! Runs a verb through the shell runtime and through this binary on the same workspace, and
//! requires the same stdout, stderr and exit status.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

pub use crate::lists::{first_file, read_record, write_record};

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// Remove a test's file or folder; one already gone is fine, anything else fails the test.
pub fn clean(path: &Path) {
    // Windows keeps a file busy for a moment after the process that had it open has ended, and the
    // part of a hook that goes on by itself may still write in a folder that is being removed.
    let tries = 50;
    let mut last = None;
    for _ in 0..tries {
        let link = fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink());
        let result = if path.is_dir() && !link {
            fs::remove_dir_all(path)
        } else {
            fs::remove_file(path)
        };
        match result {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => last = Some(e),
            _ => return,
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let Some(e) = last else { return };
    let message = format!("{} was not removed: {e}", path.display());
    // A test that has already failed is told by its own panic; a second one would abort them all.
    if std::thread::panicking() {
        eprintln!("{message}");
    } else {
        panic!("{message}");
    }
}

/// State one setting of the shift `shift` among its own, as its page does: a change of the project's
/// settings does not reach a shift that has started.
pub fn shift_rule(f: &Fixture, shift: &str, path: &[&str], value: serde_json::Value) {
    let name = format!("shifts/{shift}/rules.json");
    let mut own: serde_json::Value = read_record(f.project.join(".nightshift").join(&name))
        .map_or_else(
            |_| serde_json::json!({}),
            |text| serde_json::from_str(&text).expect("the shift's own settings read"),
        );
    let mut at = &mut own;
    for part in path {
        at = &mut at[*part];
    }
    *at = value;
    f.file(&name, &own.to_string());
}

/// A path as text inside a JSON string: the backslashes of a Windows path escaped.
#[must_use]
pub fn json_path(path: &Path) -> String {
    let quoted = serde_json::to_string(&path.display().to_string()).expect("a string serializes");
    quoted[1..quoted.len() - 1].to_owned()
}

/// Text as the fixtures spell paths: on Windows, each drive path with `/` between its folders and
/// without the `\\?\` in front, written plainly or escaped inside JSON, so a path the core prints
/// there reads as the recorded one. Any other backslash, such as a shell's `\(`, stays. Unchanged
/// elsewhere.
#[must_use]
pub fn spelled(text: &str) -> String {
    static DRIVE_PATH: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"(?:\\\\\\\\\?\\\\|\\\\\?\\)?[A-Za-z]:(?:\\\\|\\|/)[^\s'"<>|*?;,)]*"#)
            .expect("compiles")
    });
    if !cfg!(windows) {
        return text.to_owned();
    }
    DRIVE_PATH
        .replace_all(text, |c: &regex::Captures<'_>| {
            let found = c.get(0).expect("a match");
            // The last letter of a word is no drive, unless it ends an escape such as `\n`.
            let before = &text[..found.start()];
            if before.ends_with(|c: char| c.is_ascii_alphanumeric())
                && ![r"\n", r"\r", r"\t"].iter().any(|e| before.ends_with(e))
            {
                return found.as_str().to_owned();
            }
            // The backslash of an escaped quote right after the path is not the path's.
            let quoted = text[found.end()..].starts_with('"')
                && found
                    .as_str()
                    .bytes()
                    .rev()
                    .take_while(|b| *b == b'\\')
                    .count()
                    % 2
                    == 1;
            let (path, escape) = found.as_str().split_at(found.len() - usize::from(quoted));
            let path = path
                .strip_prefix(r"\\\\?\\")
                .or_else(|| path.strip_prefix(r"\\?\"))
                .unwrap_or(path);
            path.replace(r"\\", "/").replace('\\', "/") + escape
        })
        .into_owned()
}

pub fn fixture_path(path: &Path) -> String {
    path.to_string_lossy()
        .replace(std::path::MAIN_SEPARATOR, "/")
}

/// Files only the core writes and the recorded shell never did: each shift's event logs, its
/// digests of the log lines it wrote, when each receipt was written, the work as a launch found it, the calls under way and the
/// end of the last turn, what the shift uses of the computer, the machine id their writers carry,
/// the owner's messages kept while a shift is armed, and the person's own note of where a
/// session's transcript is. Their own tests check them; a shell comparison leaves them out.
#[must_use]
pub fn native_only(path: &Path) -> bool {
    let path = fixture_path(path);
    // PowerShell can write its startup timings to the isolated fixture profile.
    (cfg!(windows)
        && path
            == ".home/AppData/Local/Microsoft/Windows/PowerShell/StartupProfileData-NonInteractive")
        || path.contains("/runtime/events/")
        || path.contains("/runtime/computer-use/")
        || path.ends_with("/runtime/.shift-log-own")
        || path.ends_with("/runtime/.worker-mark")
        || path.contains("/runtime/.open-calls/")
        || path.ends_with("/runtime/.turn-end")
        || path.ends_with("/usage/first-written.tsv")
        || path.ends_with("/usage/last-written")
        || path.contains("/runtime/owner-requests/")
        || path.contains("/runtime/sign-asks/")
        || path.ends_with(".config/nightshift/machine-id")
        || path.ends_with(".config/nightshift/hooks-seen")
        || path.contains(".config/nightshift/ready-made/")
        || path.contains(".local/share/nightshift/sessions/")
}

/// Whether `path` is one of the files a list is kept in, now or as a recorded shell function kept
/// it, or the home page drawn from them. A comparison with one reads the list with [`list_in`].
#[must_use]
pub fn of_a_list(path: &Path) -> bool {
    path.ends_with("punch-list.md")
        || path.ends_with(nightshift_domain::list_files::CONTRACT_FILE)
        || path.ends_with(nightshift_domain::own_parts::GATES_FILE)
        || path.ends_with("README.md")
        || path.parent().is_some_and(|dir| dir.ends_with("items"))
}

/// Keep the list in `folder` in one file, as the recorded shell functions read and wrote it.
pub fn as_one_file(folder: &Path) {
    let list = folder.join("punch-list.md");
    let text = read_record(&list).expect("the list reads");
    fs::remove_dir_all(folder.join("items")).expect("its items go");
    for drawn in [
        nightshift_domain::list_files::CONTRACT_FILE,
        nightshift_domain::own_parts::GATES_FILE,
        "README.md",
    ] {
        fs::remove_file(folder.join(drawn)).expect("its page goes");
    }
    fs::write(&list, text).expect("the list is one file");
}

/// The list in `folder`, as one text without its blank lines, however it is kept.
#[must_use]
pub fn list_in(folder: &Path) -> Option<String> {
    let text = read_record(folder.join("punch-list.md")).ok()?;
    let lines: Vec<&str> = text.lines().filter(|l| !l.is_empty()).collect();
    Some(lines.join("\n"))
}

/// `text` with the id in the name of each item's file read as `<id>`, for a test in which each side
/// gives an item an id of its own.
#[must_use]
pub fn item_files_read_as_one(text: &str) -> String {
    regex::Regex::new(r"\b([0-9]{2,}-[a-z0-9-]*-)[a-z][a-z0-9]{3}\.md")
        .expect("compiles")
        .replace_all(text, "$1<id>.md")
        .into_owned()
}

#[test]
fn parity_ignores_only_the_powershell_startup_file() {
    let profile = Path::new(".home/AppData/Local/Microsoft/Windows/PowerShell");
    assert_eq!(
        native_only(&profile.join("StartupProfileData-NonInteractive")),
        cfg!(windows)
    );
    assert!(!native_only(&profile.join("other-file")));
}

/// Copy the tree `from` into `to`, keeping each file's modification time, and leaving out every
/// path `skip` names (given relative to `from`).
pub fn copy_tree(from: &Path, to: &Path, skip: &dyn Fn(&Path) -> bool) {
    fn walk(dir: &Path, from: &Path, to: &Path, skip: &dyn Fn(&Path) -> bool) {
        let entries = fs::read_dir(dir).unwrap_or_else(|e| panic!("{} reads: {e}", dir.display()));
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            let rel = path.strip_prefix(from).expect("inside the tree");
            if skip(rel) {
                continue;
            }
            let dest = to.join(rel);
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                fs::create_dir_all(&dest).expect("a folder is made");
                walk(&path, from, to, skip);
            } else if entry.file_type().is_ok_and(|t| t.is_file()) {
                fs::copy(&path, &dest).unwrap_or_else(|e| panic!("{} copies: {e}", path.display()));
                if let Ok(when) = entry.metadata().and_then(|m| m.modified()) {
                    set_modified(&dest, when);
                }
            }
        }
    }
    fs::create_dir_all(to).expect("the copy folder is made");
    walk(from, from, to, skip);
}

/// Every file under `roots` whose path `keep` accepts, sorted.
#[must_use]
pub fn files_under(roots: &[PathBuf], keep: &dyn Fn(&Path) -> bool) -> Vec<PathBuf> {
    fn walk(dir: &Path, keep: &dyn Fn(&Path) -> bool, out: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                walk(&path, keep, out);
            } else if keep(&path) {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    for root in roots {
        walk(root, keep, &mut out);
    }
    out.sort();
    out
}

/// The folders a walk of sample records never enters: shift worktrees, Git's own folder and
/// installed packages.
const UNWALKED: [&str; 3] = ["worktrees", ".git", "node_modules"];

/// Every file under `roots` whose path `keep` accepts, outside the folders in `UNWALKED`,
/// sorted.
#[must_use]
pub fn record_files(roots: &[PathBuf], keep: &dyn Fn(&Path) -> bool) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = roots.to_vec();
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if !entry.file_type().is_ok_and(|t| t.is_dir()) {
                if keep(&path) {
                    out.push(path);
                }
            } else if !UNWALKED.iter().any(|name| path.ends_with(name)) {
                stack.push(path);
            }
        }
    }
    out.sort();
    out
}

/// Set a file's or a folder's modification time.
pub fn set_modified(path: &Path, when: std::time::SystemTime) {
    let mut options = fs::File::options();
    if path.is_dir() {
        // A folder opens for reading on Unix; Windows opens one only with backup semantics.
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt as _;
            options.write(true).custom_flags(0x0200_0000);
        }
        #[cfg(not(windows))]
        options.read(true);
    } else {
        options.write(true);
    }
    options
        .open(path)
        .and_then(|f| f.set_modified(when))
        .unwrap_or_else(|e| panic!("{} takes its time: {e}", path.display()));
}

/// A process that stays alive for a minute, for a test that needs a live pid.
#[must_use]
pub fn sleeper() -> std::process::Child {
    let mut cmd = if cfg!(windows) {
        let mut c = Command::new("powershell.exe");
        c.args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Start-Sleep -Seconds 60",
        ]);
        c
    } else {
        let mut c = Command::new("sleep");
        c.arg("60");
        c
    };
    cmd.spawn().expect("a long-lived process starts")
}

/// End every process that names the test's own folder `project`, and wait until none is left: what
/// a test started, and what that started, may write there until its last one is gone.
#[cfg(unix)]
pub fn end_all_in(project: &Path) {
    use nightshift_application::system::process::{commands, signal, Signal};

    let project =
        nightshift_application::system::fs::resolved(project).expect("the folder resolves");
    let named = project.display().to_string();
    let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
    loop {
        let left: Vec<(u32, String)> = commands()
            .expect("the processes are read")
            .into_iter()
            .filter(|(_, command)| command.contains(&named))
            .collect();
        if left.is_empty() {
            return;
        }
        for (pid, _) in &left {
            // One that ended by itself meanwhile is what was asked for.
            let _ = signal(*pid, Signal::Kill);
        }
        if std::time::Instant::now() > end {
            eprintln!("still at work in {named}: {left:?}");
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// The time zone the fixtures were recorded in, as a POSIX `TZ` string that needs no zone files.
pub const RECORDED_ZONE: &str = "<+04>-04";

/// The day the fixtures were recorded, in that zone.
pub const RECORDED_DATE: &str = "2026-12-12";

/// Today in the recorded zone, which is set before the first date is asked for: a thread keeps the
/// zone it read for a second, so a date asked for earlier could change in the middle of a test.
#[must_use]
pub fn today() -> String {
    git_identity();
    nightshift_application::system::clock::today()
}

/// `text` with today, in the recorded zone, read as the recording day, on both sides of a
/// comparison: the recorded shell took the date from the clock where the core now does, so a
/// comparison holds on any day, and a date a test gives as input reads the same on both sides.
#[must_use]
pub fn dated(text: &str) -> String {
    git_identity();
    text.replace(&today(), RECORDED_DATE)
}

/// A session or lease record names the host process the hooks descend from, its pid on one line
/// and its start time on the next, when one runs above the tests (a run inside a Claude Code
/// session), and leaves both lines empty when none does: a fact of the machine, not of the hook.
/// Both read as absent.
fn host_ancestor(text: &str) -> String {
    let start = regex::Regex::new(r"(?m)^[A-Z][a-z]{2} [A-Z][a-z]{2} +[0-9]+ [0-9:]{8} [0-9]{4}$")
        .expect("compiles");
    let text = start.replace_all(text, "<start>");
    regex::Regex::new(r"(?m)^(?:<n>|[0-9]+)\n<start>$")
        .expect("compiles")
        .replace_all(&text, "\n")
        .into_owned()
}

/// A folder for tests whose folders must not be temporary and must sit outside every repository
/// and state folder, wherever the repository itself lives: `~/.cache/nightshift-contract`.
#[must_use]
pub fn lasting_base() -> PathBuf {
    nightshift_application::project::paths::home()
        .unwrap_or_else(std::env::temp_dir)
        .join(".cache/nightshift-contract")
}

/// One answer of a fake program: what it prints when its first argument is `arg`.
pub struct Answer<'a> {
    pub arg: &'a str,
    pub out: &'a [&'a str],
    pub err: &'a [&'a str],
}

/// Words Cursor's CLI prints for `--help`. A fake named `agent` or `cursor-agent` says them, so
/// Nightshift takes it as Cursor's.
const CURSOR_HELP: &str = "Start the Cursor Agent";

/// Whether `name` is a stand-in for Cursor's CLI.
fn cursor_cli(name: &str) -> bool {
    matches!(name, "agent" | "cursor-agent")
}

/// `answers`, with Cursor's `--help` when `name` is its CLI and the answers leave that out.
fn with_cursor_help<'a>(name: &str, answers: &'a [Answer<'a>]) -> Vec<Answer<'a>> {
    let mut all: Vec<Answer<'a>> = answers
        .iter()
        .map(|a| Answer {
            arg: a.arg,
            out: a.out,
            err: a.err,
        })
        .collect();
    if cursor_cli(name) && !all.iter().any(|a| a.arg == "--help") {
        all.insert(
            0,
            Answer {
                arg: "--help",
                out: &[CURSOR_HELP],
                err: &[],
            },
        );
    }
    all
}

/// Write a program `name` into `dir` that prints the answer for its first argument and exits 0:
/// a shell script on Unix, a `.cmd` on Windows.
pub fn fake_program(dir: &Path, name: &str, answers: &[Answer]) {
    let answers = with_cursor_help(name, answers);
    if cfg!(windows) {
        fs::write(dir.join(format!("{name}.cmd")), fake_cmd(&answers))
            .expect("the fake is written");
        return;
    }
    let path = dir.join(name);
    fs::write(&path, fake_script(&answers)).expect("the fake is written");
    let status = Command::new("chmod")
        .arg("+x")
        .arg(&path)
        .status()
        .expect("chmod runs");
    assert!(status.success(), "{} is made runnable", path.display());
}

/// The `.cmd` of a fake program: a jump to each answer by its argument.
fn fake_cmd(answers: &[Answer]) -> String {
    use std::fmt::Write as _;
    let mut body = String::from("@echo off\r\n");
    for (i, a) in answers.iter().enumerate() {
        write!(body, "if \"%~1\"==\"{}\" goto a{i}\r\n", a.arg).expect("a String takes any text");
    }
    body.push_str("exit /b 0\r\n");
    for (i, a) in answers.iter().enumerate() {
        write!(body, ":a{i}\r\n").expect("a String takes any text");
        for line in a.err {
            // The redirection goes first: `echo(old1>&2` would print `old1`.
            write!(body, ">&2 echo({line}\r\n").expect("a String takes any text");
        }
        for line in a.out {
            write!(body, "echo({line}\r\n").expect("a String takes any text");
        }
        body.push_str("exit /b 0\r\n");
    }
    body
}

/// The shell script of a fake program: a `case` arm for each answer by its argument.
fn fake_script(answers: &[Answer]) -> String {
    use std::fmt::Write as _;
    let quote = |t: &str| format!("'{}'", t.replace('\'', "'\\''"));
    let mut body = String::from("#!/bin/sh\ncase \"$1\" in\n");
    for a in answers {
        write!(body, "  {})", quote(a.arg)).expect("a String takes any text");
        for line in a.err {
            write!(body, " printf '%s\\n' {} >&2;", quote(line)).expect("a String takes any text");
        }
        for line in a.out {
            write!(body, " printf '%s\\n' {};", quote(line)).expect("a String takes any text");
        }
        body.push_str(";\n");
    }
    body.push_str("esac\nexit 0\n");
    body
}

/// A `PATH` with `dir` first, then the system's own program folders only.
#[must_use]
pub fn system_path(dir: &Path) -> String {
    let mut dirs = vec![dir.to_path_buf()];
    if cfg!(windows) {
        let root =
            PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()));
        dirs.extend([
            root.join("System32"),
            root.clone(),
            root.join("System32/WindowsPowerShell/v1.0"),
        ]);
        // Git, and the `grep` beside it that Start checks the rules' patterns with, which the
        // system's own folders hold elsewhere.
        if let Some(programs) = std::env::var_os("ProgramFiles") {
            let git = PathBuf::from(programs).join("Git");
            dirs.extend([git.join("cmd"), git.join("usr/bin")]);
        }
    } else {
        dirs.extend([PathBuf::from("/usr/bin"), PathBuf::from("/bin")]);
    }
    std::env::join_paths(dirs)
        .expect("the folders join")
        .to_string_lossy()
        .into_owned()
}

/// A symbolic link at `link` to `target`, a file or a folder.
pub fn symlink(target: &Path, link: &Path) {
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    let made = if target.is_dir() {
        std::os::windows::fs::symlink_dir(target, link)
    } else {
        std::os::windows::fs::symlink_file(target, link)
    };
    made.unwrap_or_else(|e| panic!("{} links to {}: {e}", link.display(), target.display()));
}

/// Where Windows PowerShell keeps its list of every module's commands.
const POWERSHELL_LIST: &str = "PSModuleAnalysisCachePath";

/// Ready the test's process: connect the program's adapters, and give every git the tests run one
/// global config of their own: a test identity and no system
/// config, so no repository a test makes carries the machine's or the person's name. A
/// repository's own identity, where a test sets one, still wins.
pub fn git_identity() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        nightshift_application::connect(nightshift_infra::adapters());
        let config = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/gitconfig");
        std::env::set_var("GIT_CONFIG_GLOBAL", &config);
        std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
        // What a test computes in its own process reads local time as the fixtures do.
        std::env::set_var("TZ", RECORDED_ZONE);
        // To find a command such as Set-Content, Windows PowerShell lists those of every module on
        // the machine, many seconds of the processor, and keeps the list in the user's profile.
        // Every fixture has a profile of its own, so they read the list of the user who runs them,
        // unless the run names another, as CI does.
        if let Some(own) = std::env::var_os("LOCALAPPDATA")
            .filter(|_| cfg!(windows) && std::env::var_os(POWERSHELL_LIST).is_none())
        {
            let list = Path::new(&own).join("Microsoft/Windows/PowerShell/ModuleAnalysisCache");
            std::env::set_var(POWERSHELL_LIST, list);
        }
    });
}

/// A throwaway project whose state lives under `.nightshift/`.
pub struct Fixture {
    pub project: PathBuf,
}

impl Fixture {
    pub fn new(name: &str) -> Self {
        git_identity();
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let project =
            std::env::temp_dir().join(format!("ns-contract-{}-{n}-{name}", std::process::id()));
        clean(&project);
        fs::create_dir_all(project.join(".nightshift")).expect("the fixture folder is created");
        let project = nightshift_application::system::fs::resolved(&project)
            .expect("the fixture folder resolves");
        Self { project }
    }

    /// Write `text` at `rel` under `.nightshift/`; a `.nightshift-link` goes at the project root.
    pub fn file(&self, rel: &str, text: &str) {
        let path = if rel == ".nightshift-link" {
            self.project.join(rel)
        } else {
            self.project.join(".nightshift").join(rel)
        };
        fs::create_dir_all(path.parent().expect("a file has a folder"))
            .expect("the folder is created");
        if path.ends_with("punch-list.md") && self.item_files() {
            write_record(&path, text).expect("the list is written");
            return;
        }
        fs::write(path, text).expect("the file is written");
    }

    /// Whether the fixture's layout keeps a list as a contract and a file for each item.
    fn item_files(&self) -> bool {
        fs::read_to_string(self.project.join(".nightshift/state-version"))
            .is_ok_and(|v| v.trim() == nightshift_domain::layout::LAYOUT_VERSION.to_string())
    }
}

/// Whether the record `path` is there; a list, written `…/punch-list.md`, in either way it is kept.
pub fn has_record(path: impl AsRef<Path>) -> bool {
    first_file(path.as_ref()).is_file()
}

impl Drop for Fixture {
    fn drop(&mut self) {
        clean(&self.project);
    }
}

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// Run `command` in the fixture's project, for the shift `named`: its output, its errors and its
/// exit code.
pub fn run(mut command: Command, fixture: &Fixture, named: Option<&str>) -> (String, String, i32) {
    command
        .current_dir(&fixture.project)
        .env_remove("NIGHTSHIFT_SHIFT")
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR")
        .env_remove("CURSOR_PROJECT_DIR");
    if let Some(run) = named {
        command.env("NIGHTSHIFT_SHIFT", run);
    }
    isolate(&mut command, fixture);
    execute(command, None)
}

/// Give a command the fixture's own home and config folder, unless the test named one, so neither
/// runtime reads the person's own settings, catalogs or conversations.
fn isolate(command: &mut Command, fixture: &Fixture) {
    let named = |key: &str| {
        command
            .get_envs()
            .any(|(k, _)| k == std::ffi::OsStr::new(key))
    };
    let (home, config) = (named("HOME"), named("XDG_CONFIG_HOME"));
    let own = fixture.project.join(".home");
    if !home {
        fs::create_dir_all(&own).expect("the fixture's home is made");
        command.env("HOME", &own);
    }
    if !config {
        command.env("XDG_CONFIG_HOME", own.join(".config"));
    }
}

fn windows_fixture_folders(command: &mut Command) {
    let value = |key: &str| {
        command
            .get_envs()
            .find(|(name, _)| *name == std::ffi::OsStr::new(key))
            .and_then(|(_, value)| value)
            .map(PathBuf::from)
    };
    let home = value("HOME");
    let config = value("XDG_CONFIG_HOME").or_else(|| home.as_ref().map(|p| p.join(".config")));
    let data = value("XDG_DATA_HOME").or_else(|| home.as_ref().map(|p| p.join(".local/share")));
    for (key, folder) in [
        ("USERPROFILE", home),
        ("APPDATA", config),
        ("LOCALAPPDATA", data),
    ] {
        if let Some(folder) = folder {
            let named = command
                .get_envs()
                .any(|(name, _)| name.eq_ignore_ascii_case(std::ffi::OsStr::new(key)));
            if !named {
                command.env(key, folder);
            }
        }
    }
}

#[test]
fn windows_fixture_folders_follow_the_named_home_and_config() {
    let mut command = Command::new("ns");
    command
        .env("HOME", "fixture-home")
        .env("XDG_CONFIG_HOME", "fixture-config")
        .env("LOCALAPPDATA", "explicit-data");
    windows_fixture_folders(&mut command);
    let value = |key: &str| {
        command
            .get_envs()
            .find(|(name, _)| *name == std::ffi::OsStr::new(key))
            .and_then(|(_, value)| value)
    };
    assert_eq!(
        value("USERPROFILE"),
        Some(std::ffi::OsStr::new("fixture-home"))
    );
    assert_eq!(
        value("APPDATA"),
        Some(std::ffi::OsStr::new("fixture-config"))
    );
    assert_eq!(
        value("LOCALAPPDATA"),
        Some(std::ffi::OsStr::new("explicit-data"))
    );
}

/// A shift policy as composing a shift writes it, with the owner's defaults.
pub const POLICY: &str = r#"{"schemaVersion":1,"shiftId":"9f2c40ab77e51d63","createdAt":"2026-12-12T00:00:00Z","source":"composition","deadlineEpoch":null,"verificationLevel":"final","toolingPolicy":"existing-tools"}"#;

/// Run a command and give its output and status. The core runs live; anything else is the shell
/// runtime, answered from its recorded fixture (see `recorded`).
/// What marks a process as a shift's own worker. A test run from inside a shift would hand them
/// to every command it starts, which would then answer as that shift's worker and not as the
/// test's.
pub const WORKER_MARKS: [&str; 5] = [
    "NIGHTSHIFT_REVIVAL",
    "NIGHTSHIFT_LEASE_NONCE",
    "NIGHTSHIFT_LEASE_GENERATION",
    "NIGHTSHIFT_WORKER_MODEL",
    "NIGHTSHIFT_WORKER_EFFORT",
];

/// Leave the marks of the shift a test may be running inside out of `command`, and what names the
/// conversation that works it, except those the test set for itself.
pub fn without_worker_marks(command: &mut Command) {
    without_conversation_ids(command);
    let own: Vec<std::ffi::OsString> = command.get_envs().map(|(k, _)| k.to_owned()).collect();
    for mark in WORKER_MARKS {
        if !own.iter().any(|k| k == std::ffi::OsStr::new(mark)) {
            command.env_remove(mark);
        }
    }
}

/// What names the conversation a command runs in to the host's own record of it, and the project that
/// conversation is open in. A test run from inside a conversation would hand them to every command it
/// starts, which would then read that conversation's record, or work on that project, and not the
/// test's.
const CONVERSATION_IDS: [&str; 5] = [
    "CLAUDE_CODE_SESSION_ID",
    "CODEX_THREAD_ID",
    "CLAUDE_PROJECT_DIR",
    "CODEX_PROJECT_DIR",
    "CURSOR_PROJECT_DIR",
];

/// Leave what names the conversation a test may be running inside out of `command`, except what the
/// test set for itself.
pub fn without_conversation_ids(command: &mut Command) {
    let own: Vec<std::ffi::OsString> = command.get_envs().map(|(k, _)| k.to_owned()).collect();
    for id in CONVERSATION_IDS {
        if !own.iter().any(|k| k == std::ffi::OsStr::new(id)) {
            command.env_remove(id);
        }
    }
}

/// Runs the core, with `stdin` when the test gives one.
fn run_core(command: &mut Command, stdin: Option<&[u8]>) -> crate::recorded::Ran {
    use std::io::Write as _;
    // The fixtures were recorded at UTC+04:00; the core prints local times in that zone too,
    // on any machine, unless a test names its own.
    if !command
        .get_envs()
        .any(|(k, _)| k == std::ffi::OsStr::new("TZ"))
    {
        command.env("TZ", RECORDED_ZONE);
    }
    command
        .stdin(if stdin.is_some() {
            std::process::Stdio::piped()
        } else {
            std::process::Stdio::null()
        })
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let mut child = command.spawn().expect("the command runs");
    if let Some(input) = stdin {
        let written = child.stdin.take().expect("stdin is piped").write_all(input);
        // A command that refuses before reading its input closes the pipe; that is its answer.
        if let Err(e) = written {
            assert!(
                e.kind() == std::io::ErrorKind::BrokenPipe,
                "the input is written: {e}"
            );
        }
    }
    let out = child.wait_with_output().expect("the command ends");
    crate::recorded::Ran::new(out.stdout, out.stderr, out.status.code().unwrap_or(-1))
}

pub fn execute(mut command: Command, stdin: Option<&[u8]>) -> (String, String, i32) {
    git_identity();
    without_worker_marks(&mut command);
    if cfg!(windows) {
        windows_fixture_folders(&mut command);
    }
    let stopping = command.get_args().any(|arg| {
        arg == std::ffi::OsStr::new("stop-shift") || arg == std::ffi::OsStr::new("reset-shift")
    });
    let project = command.get_current_dir().map(Path::to_path_buf);
    // By itself, or started by another program, such as a sandbox.
    let core = std::ffi::OsStr::new(env!("CARGO_BIN_EXE_ns"));
    let ran = if command.get_program() == core || command.get_args().any(|arg| arg == core) {
        run_core(&mut command, stdin)
    } else {
        crate::recorded::shell_with_input(&mut command, stdin)
    };
    if stopping {
        if let Some(project) = project.as_deref() {
            wait_stop_settled(project);
        }
    }
    (
        dated(&spelled(&ran.stdout_text())),
        dated(&spelled(&ran.stderr_text())),
        ran.code().unwrap_or(-1),
    )
}

/// After Stop, the item's figures close in a process of their own: wait until it has ended.
pub fn wait_stop_settled(project: &Path) {
    let name = project
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .expect("a project has a name");
    let settling = || {
        nightshift_application::system::process::commands().is_some_and(|rows| {
            rows.iter().any(|(_, command)| {
                command.contains(nightshift_application::shift::gate_usage::SETTLE_STOP)
                    && command.contains(&name)
            })
        })
    };
    let limit = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while settling() {
        assert!(
            std::time::Instant::now() < limit,
            "the stopped shift's figures were still being read in {}",
            project.display()
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// Run `verb` with `args` both ways and require the same answer.
pub fn compare(verb: &str, fixture: &Fixture, named: Option<&str>, args: &[&str]) {
    let script = repo().join(format!("plugins/nightshift/runtime/{verb}.sh"));
    let mut shell = Command::new("bash");
    shell.arg(&script).args(args);
    let mut native = Command::new(env!("CARGO_BIN_EXE_ns"));
    native.arg(verb).args(args);
    let expected = run(shell, fixture, named);
    let actual = run(native, fixture, named);
    assert_eq!(
        actual,
        expected,
        "ns {verb} {args:?} with NIGHTSHIFT_SHIFT={named:?} in {}",
        fixture.project.display()
    );
}

/// Every file under `root` with its text, paths relative to it, the fixture's own path written as
/// `<project>` so twin fixtures compare.
pub fn tree(root: &Path, project: &Path) -> Vec<(String, String)> {
    fn walk(dir: &Path, root: &Path, project: &Path, out: &mut Vec<(String, String)>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            let relative = path.strip_prefix(root).unwrap_or(&path);
            let rel = fixture_path(relative);
            if rel == ".git" || rel.starts_with(".git/objects") || rel.starts_with(".git/hooks") {
                continue;
            }
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                walk(&path, root, project, out);
            } else if !native_only(relative) {
                let text = fs::read_to_string(&path).unwrap_or_else(|_| "<binary>".into());
                let text =
                    spelled(&text).replace(&spelled(&project.to_string_lossy()), "<project>");
                let text = if rel.ends_with(".plan-id") {
                    plan_identity_read_as_one(&text)
                } else {
                    text
                };
                out.push((dated(&rel), dated(&text)));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, project, &mut out);
    out.sort();
    out
}

/// A plan's identity file with its random id read as `<plan-id>` and without the time the plan was
/// made, so two twin fixtures that each gave their plan a fresh identity compare; a `source=` line
/// stays as written.
pub fn plan_identity_read_as_one(text: &str) -> String {
    let undated = regex::Regex::new(r"(?m)^created=.*\n")
        .expect("compiles")
        .replace_all(text, "");
    regex::Regex::new(r"(?m)^id=[0-9a-f]+$")
        .expect("compiles")
        .replace_all(&undated, "id=<plan-id>")
        .into_owned()
}

/// `text` with the random id of each snag file it names read as `<id>`, so two runs that each gave a
/// snag its file compare.
pub fn snag_ids_read_as_one(text: &str) -> String {
    regex::Regex::new(r"(snags/[a-z0-9-]*?-)[a-z][a-z0-9]{3}\.md")
        .expect("compiles")
        .replace_all(text, "$1<id>.md")
        .into_owned()
}

#[test]
fn fixture_tree_compares_relative_paths_with_forward_slashes() {
    let fixture = Fixture::new("fixture-tree");
    fixture.file("shifts/night/runtime/events/step.jsonl", "{}");
    fixture.file("shifts/night/receipt.md", "receipt");
    let root = fixture.project.join(".nightshift");

    assert_eq!(
        tree(&root, &fixture.project),
        vec![("shifts/night/receipt.md".to_owned(), "receipt".to_owned())]
    );
}

/// Build two identical fixtures with `build`, run `verb` through the shell in one and through
/// this binary in the other, with `args(project)`, and require the same answer and the same files
/// afterwards, each fixture's own path read as `<project>`.
pub fn compare_writes(
    verb: &str,
    name: &str,
    build: impl Fn(&Fixture),
    args: impl Fn(&Path) -> Vec<String>,
) {
    compare_writes_as(verb, name, build, args, &|text: &str| text.to_owned());
}

/// `compare_writes` with every output and file passed through `normal` first, for what the two
/// runs read from the clock seconds apart.
pub fn compare_writes_as(
    verb: &str,
    name: &str,
    build: impl Fn(&Fixture),
    args: impl Fn(&Path) -> Vec<String>,
    normal: &dyn Fn(&str) -> String,
) {
    compare_writes_named(verb, name, None, build, args, normal);
}

/// `compare_writes_as` with `NIGHTSHIFT_SHIFT` set to `selected` for both runs.
pub fn compare_writes_named(
    verb: &str,
    name: &str,
    selected: Option<&str>,
    build: impl Fn(&Fixture),
    args: impl Fn(&Path) -> Vec<String>,
    normal: &dyn Fn(&str) -> String,
) {
    compare_writes_env(verb, name, selected, build, args, &|_| Vec::new(), normal);
}

/// `compare_writes_named` with the variables `env(project)` gives each run set, so a verb that
/// reads a user-level file reads one inside its own fixture.
pub fn compare_writes_env(
    verb: &str,
    name: &str,
    selected: Option<&str>,
    build: impl Fn(&Fixture),
    args: impl Fn(&Path) -> Vec<String>,
    env: &dyn Fn(&Path) -> Vec<(String, String)>,
    normal: &dyn Fn(&str) -> String,
) {
    let shell_fixture = Fixture::new(&format!("{name}-shell"));
    let native_fixture = Fixture::new(&format!("{name}-native"));
    build(&shell_fixture);
    build(&native_fixture);
    let script = repo().join(format!("plugins/nightshift/runtime/{verb}.sh"));
    let mut shell = Command::new("bash");
    shell
        .arg(&script)
        .args(args(&shell_fixture.project))
        .envs(env(&shell_fixture.project));
    let mut native = Command::new(env!("CARGO_BIN_EXE_ns"));
    native
        .arg(verb)
        .args(args(&native_fixture.project))
        // This checkout's plugin, whatever copy another test of this process names for itself.
        .env("NIGHTSHIFT_PLUGIN_ROOT", plugin_root())
        .envs(env(&native_fixture.project));
    let scrub = |(out, err, code): (String, String, i32), project: &Path| {
        let p = project.to_string_lossy();
        (
            normal(&spelled(&out).replace(&spelled(&p), "<project>")),
            normal(&spelled(&err).replace(&spelled(&p), "<project>")),
            code,
        )
    };
    let expected = scrub(run(shell, &shell_fixture, selected), &shell_fixture.project);
    let actual = scrub(
        run(native, &native_fixture, selected),
        &native_fixture.project,
    );
    assert_eq!(
        actual, expected,
        "ns {verb} answers as the shell does ({name})"
    );
    let files = |f: &Fixture| -> Vec<(String, String)> {
        tree(&f.project, &f.project)
            .into_iter()
            .map(|(p, t)| (normal(&p), normal(&t)))
            .collect()
    };
    let (ours, theirs) = (files(&native_fixture), files(&shell_fixture));
    let names = |t: &[(String, String)]| t.iter().map(|(p, _)| p.clone()).collect::<Vec<_>>();
    assert_eq!(
        names(&ours),
        names(&theirs),
        "ns {verb} leaves the same files as the shell does ({name})"
    );
    for ((path, a), (_, b)) in ours.iter().zip(&theirs) {
        assert_eq!(a, b, "ns {verb} writes {path} as the shell does ({name})");
    }
}

/// One hook call: the host, the hook, its payload on stdin (`<project>` stands for each fixture's
/// own folder) and the variables its host sets.
pub struct HookCall<'a> {
    pub host: &'a str,
    pub hook: &'a str,
    pub payload: &'a str,
    pub env: &'a dyn Fn(&Path) -> Vec<(String, String)>,
}

fn hook_command(
    mut command: Command,
    fixture: &Fixture,
    call: &HookCall<'_>,
) -> (String, String, i32) {
    command
        .current_dir(&fixture.project)
        .env_remove("NIGHTSHIFT_SHIFT")
        .env_remove("NIGHTSHIFT_REVIVAL")
        .env_remove("NIGHTSHIFT_LEASE_NONCE")
        .env_remove("NIGHTSHIFT_LEASE_GENERATION")
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR")
        .env_remove("CURSOR_PROJECT_DIR")
        .env_remove("CLAUDE_PLUGIN_ROOT")
        .envs((call.env)(&fixture.project));
    isolate(&mut command, fixture);
    let payload = call
        .payload
        .replace("<project>", &json_path(&fixture.project));
    execute(command, Some(payload.as_bytes()))
}

/// Run `call` through `ns hook` alone in `fixture`: its reply, its errors and its exit code.
pub fn native_hook(fixture: &Fixture, call: &HookCall<'_>) -> (String, String, i32) {
    let mut native = Command::new(env!("CARGO_BIN_EXE_ns"));
    native
        .args(["hook", call.host, call.hook])
        .env("NIGHTSHIFT_PLUGIN_ROOT", plugin_root());
    hook_command(native, fixture, call)
}

/// Start `call` through `ns hook` without waiting, with its payload already written.
pub fn start_native_hook(fixture: &Fixture, call: &HookCall<'_>) -> std::process::Child {
    use std::io::Write as _;
    let mut native = Command::new(env!("CARGO_BIN_EXE_ns"));
    native
        .args(["hook", call.host, call.hook])
        .env("NIGHTSHIFT_PLUGIN_ROOT", plugin_root());
    native
        .current_dir(&fixture.project)
        .env_remove("NIGHTSHIFT_SHIFT")
        .env_remove("NIGHTSHIFT_REVIVAL")
        .env_remove("NIGHTSHIFT_LEASE_NONCE")
        .env_remove("NIGHTSHIFT_LEASE_GENERATION")
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR")
        .env_remove("CURSOR_PROJECT_DIR")
        .env_remove("CLAUDE_PLUGIN_ROOT")
        .envs((call.env)(&fixture.project));
    isolate(&mut native, fixture);
    git_identity();
    without_worker_marks(&mut native);
    without_conversation_ids(&mut native);
    if cfg!(windows) {
        windows_fixture_folders(&mut native);
    }
    if !native
        .get_envs()
        .any(|(k, _)| k == std::ffi::OsStr::new("TZ"))
    {
        native.env("TZ", RECORDED_ZONE);
    }
    native
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let payload = call
        .payload
        .replace("<project>", &json_path(&fixture.project));
    let mut child = native.spawn().expect("the command runs");
    let written = child
        .stdin
        .take()
        .expect("stdin is piped")
        .write_all(payload.as_bytes());
    if let Err(e) = written {
        assert!(
            e.kind() == std::io::ErrorKind::BrokenPipe,
            "the input is written: {e}"
        );
    }
    child
}

/// Wait for a hook started by [`start_native_hook`]: its reply, its errors and its exit code.
pub fn finish_native_hook(child: std::process::Child) -> (String, String, i32) {
    let out = child.wait_with_output().expect("the command ends");
    let ran = crate::recorded::Ran::new(out.stdout, out.stderr, out.status.code().unwrap_or(-1));
    (
        dated(&spelled(&ran.stdout_text())),
        dated(&spelled(&ran.stderr_text())),
        ran.code().unwrap_or(-1),
    )
}

/// Build twin fixtures, run `call` through `hooks/run.sh` in one and through `ns hook` in the
/// other, and require the same reply and the same files, each fixture's path read as
/// `<project>` and every text passed through `normal`.
pub fn compare_hook(
    name: &str,
    build: impl Fn(&Fixture),
    call: &HookCall<'_>,
    normal: &dyn Fn(&str) -> String,
) {
    let shell_fixture = Fixture::new(&format!("{name}-shell"));
    let native_fixture = Fixture::new(&format!("{name}-native"));
    build(&shell_fixture);
    build(&native_fixture);
    let plugin = repo().join("plugins/nightshift");
    let mut shell = Command::new("bash");
    shell
        .arg(plugin.join("hooks/run.sh"))
        .args([call.host, call.hook]);
    let mut native = Command::new(env!("CARGO_BIN_EXE_ns"));
    native
        .args(["hook", call.host, call.hook])
        .env("NIGHTSHIFT_PLUGIN_ROOT", &plugin);
    let plugin_text = nightshift_application::system::fs::resolved(&plugin)
        .expect("the plugin resolves")
        .display()
        .to_string();
    let scrub = |(out, err, code): (String, String, i32), project: &Path| {
        let p = project.to_string_lossy();
        (
            normal(&spelled(&out).replace(&spelled(&p), "<project>")),
            normal(&spelled(&err).replace(&spelled(&p), "<project>")),
            code,
        )
    };
    let expected = scrub(
        hook_command(shell, &shell_fixture, call),
        &shell_fixture.project,
    );
    let actual = scrub(
        hook_command(native, &native_fixture, call),
        &native_fixture.project,
    );
    wait_stop_settled(&native_fixture.project);
    assert_eq!(
        actual, expected,
        "ns hook {} {} answers as the shell does ({name})",
        call.host, call.hook
    );
    let files = |f: &Fixture| -> Vec<(String, String)> {
        tree(&f.project, &f.project)
            .into_iter()
            .map(|(p, t)| {
                let t = normal(&t.replace(&plugin_text, "<plugin>"));
                (normal(&p), host_ancestor(&t))
            })
            .collect()
    };
    let (ours, theirs) = (files(&native_fixture), files(&shell_fixture));
    let names = |t: &[(String, String)]| t.iter().map(|(p, _)| p.clone()).collect::<Vec<_>>();
    assert_eq!(
        names(&ours),
        names(&theirs),
        "ns hook {} {} leaves the same files ({name})",
        call.host,
        call.hook
    );
    for ((path, a), (_, b)) in ours.iter().zip(&theirs) {
        assert_eq!(
            a, b,
            "ns hook {} {} writes {path} as the shell does ({name})",
            call.host, call.hook
        );
    }
}

/// One watchman run: the host, its flags (`<project>` stands for each fixture's own folder), and
/// the variables set for it.
pub struct WatchCall<'a> {
    pub host: &'a str,
    pub args: &'a [&'a str],
    pub env: &'a [(String, String)],
}

fn watch_command(
    mut command: Command,
    fixture: &Fixture,
    call: &WatchCall<'_>,
) -> (String, String, i32) {
    let p = fixture.project.to_string_lossy().into_owned();
    // On Windows the core runs each agent's PowerShell twin; the recorded shell call keeps its own.
    let native = command.get_program() == std::ffi::OsStr::new(env!("CARGO_BIN_EXE_ns"));
    let agent = |a: &str| {
        let a = a.replace("<project>", &p);
        match a.strip_prefix("bash ").and_then(|s| s.strip_suffix(".sh")) {
            Some(script) if native && cfg!(windows) => {
                format!("powershell.exe -NoProfile -ExecutionPolicy Bypass -File {script}.ps1")
            }
            _ => a,
        }
    };
    command
        .args(["--project", &p, "--interval", "20"])
        .args(call.args.iter().map(|a| agent(a)))
        .env("NIGHTSHIFT_WATCH_SLEEP", "0")
        .env("NIGHTSHIFT_WATCH_RETRY", "0 0")
        .env("CLAUDE_CONFIG_DIR", fixture.project.join("claude-config"))
        .env_remove("NIGHTSHIFT_WATCH_AGENT")
        .env_remove("NIGHTSHIFT_WATCH")
        .env_remove("NIGHTSHIFT_LEASE_NONCE")
        .env_remove("NIGHTSHIFT_LEASE_GENERATION")
        .env_remove("NIGHTSHIFT_REVIVAL")
        .env_remove("CURSOR_PROJECT_DIR")
        .envs(call.env.iter().cloned());
    run(command, fixture, None)
}

/// Run `call` through `ns watchman` alone in `fixture`: its output, its errors and its exit code.
pub fn native_watchman(fixture: &Fixture, call: &WatchCall<'_>) -> (String, String, i32) {
    let mut native = Command::new(env!("CARGO_BIN_EXE_ns"));
    native
        .args(["watchman", "--host", call.host])
        .env("NIGHTSHIFT_PLUGIN_ROOT", plugin_root());
    watch_command(native, fixture, call)
}

/// Build twin fixtures, run the host's shell watchman in one and `ns watchman` in the other, and
/// require the same answer and the same files, each fixture's path read as `<project>` and every
/// text passed through `normal`.
pub fn compare_watchman(
    name: &str,
    build: impl Fn(&Fixture),
    call: &WatchCall<'_>,
    normal: &dyn Fn(&str) -> String,
) {
    let shell_fixture = Fixture::new(&format!("{name}-shell"));
    let native_fixture = Fixture::new(&format!("{name}-native"));
    build(&shell_fixture);
    build(&native_fixture);
    let plugin = repo().join("plugins/nightshift");
    let mut shell = Command::new("bash");
    shell.arg(plugin.join(format!("runtime/{}/watchman.sh", call.host)));
    let mut native = Command::new(env!("CARGO_BIN_EXE_ns"));
    native
        .args(["watchman", "--host", call.host])
        .env("NIGHTSHIFT_PLUGIN_ROOT", &plugin);
    let scrub = |(out, err, code): (String, String, i32), project: &Path| {
        let p = project.to_string_lossy();
        (
            normal(&spelled(&out).replace(&spelled(&p), "<project>")),
            normal(&spelled(&err).replace(&spelled(&p), "<project>")),
            code,
        )
    };
    let expected = scrub(
        watch_command(shell, &shell_fixture, call),
        &shell_fixture.project,
    );
    let actual = scrub(
        watch_command(native, &native_fixture, call),
        &native_fixture.project,
    );
    assert_eq!(
        actual, expected,
        "ns watchman --host {} answers as the shell does ({name})",
        call.host
    );
    let files = |f: &Fixture| -> Vec<(String, String)> {
        tree(&f.project, &f.project)
            .into_iter()
            .map(|(p, t)| (normal(&p), normal(&t)))
            .collect()
    };
    let (ours, theirs) = (files(&native_fixture), files(&shell_fixture));
    let names = |t: &[(String, String)]| t.iter().map(|(p, _)| p.clone()).collect::<Vec<_>>();
    assert_eq!(
        names(&ours),
        names(&theirs),
        "ns watchman --host {} leaves the same files ({name})",
        call.host
    );
    for ((path, a), (_, b)) in ours.iter().zip(&theirs) {
        assert_eq!(
            a, b,
            "ns watchman --host {} writes {path} as the shell does ({name})",
            call.host
        );
    }
}

/// The sample workspaces the corpus tests read: the repository's own, kept beside the app.
pub fn sample_workspaces() -> Vec<PathBuf> {
    ["harbor", "keel"]
        .iter()
        .map(|w| repo().join("app/fixtures").join(w))
        .collect()
}

/// The state folders of the sample workspaces.
pub fn sample_states() -> Vec<PathBuf> {
    sample_workspaces()
        .into_iter()
        .map(|w| w.join(".nightshift"))
        .collect()
}

/// The sample transcripts and rollouts the usage tests read.
pub fn sample_transcripts() -> PathBuf {
    repo().join("tests/fixtures/usage")
}

/// A verb's arguments for the fixture's project: `--project <dir>` and then `rest`.
pub fn project_args(rest: &'static [&'static str]) -> impl Fn(&Path) -> Vec<String> {
    move |p| {
        let mut v = vec!["--project".to_owned(), p.display().to_string()];
        v.extend(rest.iter().map(|s| (*s).to_owned()));
        v
    }
}

/// The project's own profile, chosen for it, whose four picks are entries no catalog holds.
pub fn profile_of_missing_entries(f: &Fixture) {
    f.file(
        "catalogs/profiles/night.md",
        "# Night\n\nPlan item: gone-item\nPlan contract: gone-contract\nReceipt: gone-receipt\nMorning report: gone-report\n\n## When to use\n\nLong nights.\n",
    );
    f.file("rules.json", "{\"plan\": {\"profile\": \"night\"}}\n");
}

/// `ns verb args` in `fixture`: its output, its errors and its exit code.
pub fn native(fixture: &Fixture, verb: &str, args: &[&str]) -> (String, String, i32) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .arg(verb)
        .args(args)
        .env("NIGHTSHIFT_PLUGIN_ROOT", plugin_root());
    run(command, fixture, None)
}

/// Give what a test computes in its own process the plugin folder of the repository.
pub fn name_plugin() {
    std::env::set_var("NIGHTSHIFT_PLUGIN_ROOT", plugin_root());
}

/// The plugin folder of the repository, resolved.
pub fn plugin_root() -> PathBuf {
    git_identity();
    nightshift_application::system::fs::resolved(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift"),
    )
    .expect("the plugin resolves")
}

/// `call` run by bash with the plugin's shell library sourced, after `args`, answered from its
/// recorded fixture; its standard output.
fn lib_call(call: &str, args: &[std::ffi::OsString], run: Option<&str>) -> String {
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift/lib/lib.sh");
    let mut command = Command::new("bash");
    command
        .arg("-c")
        .arg(format!(". '{}'; {call}", lib.display()))
        .arg("bash")
        .args(args);
    if let Some(run) = run {
        command.env("NIGHTSHIFT_SHIFT", run);
    }
    String::from_utf8_lossy(&crate::recorded::shell(&mut command).stdout).into_owned()
}

/// A shell library function called with `args` alone.
pub fn lib_shell(call: &str, args: &[&str]) -> String {
    lib_call(
        call,
        &args
            .iter()
            .map(std::ffi::OsString::from)
            .collect::<Vec<_>>(),
        None,
    )
}

/// A shell library function called on the fixture's site, for its run `night`, with `args` after it.
pub fn lib_shell_on(site: &Fixture, call: &str, args: &[&str]) -> String {
    let mut all = vec![site.project.join(".nightshift").into_os_string()];
    all.extend(args.iter().map(std::ffi::OsString::from));
    lib_call(call, &all, Some("night"))
}

/// An agent of the run at work on item `bb22`, alive until the sleeper is stopped.
pub fn agent_at_work(site: &Fixture) -> std::process::Child {
    let sleeper = sleeper();
    let pid = sleeper.id().to_string();
    let start = nightshift_application::system::process::start_time(&pid);
    site.file(
        "shifts/night/agents/builder-bb22/runtime/agent",
        "parent=night\nitem=bb22\n",
    );
    site.file(
        "shifts/night/agents/builder-bb22/runtime/.shift-lease",
        &format!("s1\nclaude\n1\n\n{pid}\n{start}\n"),
    );
    sleeper
}
