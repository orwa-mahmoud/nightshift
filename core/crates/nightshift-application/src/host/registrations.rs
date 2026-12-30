//! The commands the operating system's own schedulers hold for one project, read from launchd's
//! agents, the crontab, the user's systemd units and Task Scheduler. Nothing is registered,
//! changed or removed.

use crate::system::fs;
use crate::system::process::{Command, Run as _, Stdio};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

use nightshift_domain::replaced::{self, Simple};
use regex::Regex;

/// Where a scheduler keeps a command, as a person finds it again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kept {
    /// A launchd agent's file.
    Launchd(PathBuf),
    /// One crontab line.
    Crontab(String),
    /// A crontab line and the variable line above it that it takes.
    CrontabPair { above: String, line: String },
    /// A user systemd unit's file.
    Systemd(PathBuf),
    /// A Task Scheduler task, by name.
    Task(String),
}

impl std::fmt::Display for Kept {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Launchd(file) => write!(f, "the launchd agent {}", file.display()),
            Self::Crontab(line) => write!(f, "the crontab line `{line}`"),
            Self::CrontabPair { above, line } => {
                write!(f, "the crontab lines `{above}` and `{line}`")
            }
            Self::Systemd(file) => write!(f, "the systemd unit {}", file.display()),
            Self::Task(name) => write!(f, "the scheduled task {name}"),
        }
    }
}

/// One command a scheduler holds, and where it is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registration {
    pub kept: Kept,
    pub commands: Vec<Simple>,
}

impl Registration {
    /// Whether a command names one of `folders` or something inside one.
    fn concerns(&self, folders: &[&Path]) -> bool {
        self.commands
            .iter()
            .flat_map(|c| c.words.iter().chain(&c.outputs))
            .any(|word| {
                let path = from_home(word);
                path.is_absolute() && folders.iter().any(|folder| inside(&path, folder))
            })
    }

    /// Each file the commands write their output to, as the entry writes it and in full: a relative
    /// one is in the folder the commands changed into before it.
    #[must_use]
    pub fn outputs(&self) -> Vec<(&str, PathBuf)> {
        let mut at = PathBuf::new();
        let mut files = Vec::new();
        for command in &self.commands {
            if let [first, .., folder] = command.words.as_slice() {
                if CHANGES_FOLDER.contains(&first.as_str()) {
                    at.push(from_home(folder));
                }
            }
            files.extend(
                command
                    .outputs
                    .iter()
                    .map(|file| (file.as_str(), at.join(from_home(file)))),
            );
        }
        files
    }
}

/// The commands that change the folder the ones after them work in.
const CHANGES_FOLDER: [&str; 2] = ["cd", "Set-Location"];

/// Whether `path` is `folder` or in it, read as written or through the links on the way.
#[must_use]
pub fn inside(path: &Path, folder: &Path) -> bool {
    let resolved = crate::project::paths::resolved_as_far;
    path.starts_with(folder) || resolved(path).starts_with(resolved(folder))
}

/// Starting in `folder`, as the command that does it.
fn starts_in(folder: &str) -> Simple {
    Simple {
        words: vec![CHANGES_FOLDER[0].to_owned(), folder.to_owned()],
        outputs: Vec::new(),
    }
}

/// Sending a program's output to `file`, with no command of its own.
fn writes_to(file: &str) -> Simple {
    Simple {
        words: Vec::new(),
        outputs: vec![file.to_owned()],
    }
}

/// The path `word` names, its leading `~` or `$HOME` read as the shell reads it.
#[must_use]
pub fn from_home(word: &str) -> PathBuf {
    let rest = ["~", "$HOME", "${HOME}"].iter().find_map(|lead| {
        word.strip_prefix(lead)
            .filter(|rest| rest.is_empty() || rest.starts_with('/'))
    });
    match (rest, crate::project::paths::home()) {
        (Some(rest), Some(home)) => home.join(rest.trim_start_matches('/')),
        _ => PathBuf::from(word),
    }
}

/// Every registration whose command names one of `folders`, or why a scheduler could not be read.
#[must_use]
pub fn naming(folders: &[&Path]) -> (Vec<Registration>, Vec<String>) {
    let mut problems = Vec::new();
    let found = [launchd(), cron(), systemd(), task_scheduler()]
        .into_iter()
        .flat_map(|read| {
            let (found, failed) = read;
            problems.extend(failed);
            found
        })
        .filter(|r| r.concerns(folders))
        .collect();
    (found, problems)
}

type Read = (Vec<Registration>, Vec<String>);

/// The files in `dir` ending in `end`, sorted; none when there is no such folder.
fn files(dir: &Path, end: &str) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(dir).map_or_default(|all| {
        all.filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == end))
            .collect()
    });
    found.sort();
    found
}

static ARGUMENTS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)<key>\s*ProgramArguments\s*</key>\s*<array>(.*?)</array>")
        .expect("a fixed pattern compiles")
});
static STRING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<string>(.*?)</string>").expect("a fixed pattern compiles"));
static SETTING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)<key>([^<]*)</key>\s*<string>(.*?)</string>")
        .expect("a fixed pattern compiles")
});

/// The user's own launchd agents.
fn launchd() -> Read {
    let (mut found, mut problems) = (Vec::new(), Vec::new());
    let Some(home) = crate::project::paths::home() else {
        return (found, problems);
    };
    for file in files(&home.join("Library/LaunchAgents"), "plist") {
        match plist_text(&file) {
            Ok(text) => found.push(Registration {
                kept: Kept::Launchd(file.clone()),
                commands: plist_commands(&text),
            }),
            Err(why) => problems.push(format!("{} cannot be read: {why}", file.display())),
        }
    }
    (found, problems)
}

/// A property list as XML, whichever form it is kept in.
fn plist_text(file: &Path) -> Result<String, String> {
    let bytes = fs::read(file).map_err(|e| e.to_string())?;
    if !bytes.starts_with(b"bplist") {
        return String::from_utf8(bytes).map_err(|e| e.to_string());
    }
    let out = Command::new("plutil")
        .args(["-convert", "xml1", "-o", "-"])
        .arg(file)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("plutil: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
    }
    String::from_utf8(out.stdout).map_err(|e| e.to_string())
}

/// What a property list starts: the folder it starts in, the variables it sets, and its program. The
/// files it names for its output are left out: launchd makes their folder when it is gone.
fn plist_commands(plist: &str) -> Vec<Simple> {
    let (mut folder, mut rest) = (Vec::new(), Vec::new());
    for pair in SETTING.captures_iter(plist) {
        let value = unescaped(&pair[2]);
        if &pair[1] == "WorkingDirectory" {
            folder.push(starts_in(&value));
        } else {
            rest.extend(replaced::program(&[format!("{}={value}", &pair[1])]));
        }
    }
    let program = ARGUMENTS.captures(plist).map_or_default(|array| {
        STRING
            .captures_iter(&array[1])
            .map(|s| unescaped(&s[1]))
            .collect::<Vec<_>>()
    });
    folder.extend(rest);
    folder.extend(replaced::program(&program));
    folder
}

fn unescaped(xml: &str) -> String {
    xml.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// The user's crontab. A computer with no `crontab`, or a user with none, has no line.
fn cron() -> Read {
    if cfg!(windows) {
        return Read::default();
    }
    let out = Command::new("crontab")
        .arg("-l")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    let lines = out
        .ok()
        .filter(|o| o.status.success())
        .map_or_default(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    (crontab(&lines), Vec::new())
}

/// The entries of a crontab. A line that sets a variable holds for every entry after it, so an entry
/// that gets a name `ns` no longer takes from one is kept in both lines.
fn crontab(text: &str) -> Vec<Registration> {
    let mut set: Option<(&str, Vec<Simple>)> = None;
    let mut found = Vec::new();
    for line in text.lines().map(str::trim) {
        if let Some(variable) = cron_variable(line) {
            let commands = replaced::program(&[variable]);
            if !replaced::in_commands(&commands).is_empty() {
                set = Some((line, commands));
            }
            continue;
        }
        let Some(mut entry) = cron_line(line) else {
            continue;
        };
        if let Some((above, variable)) = &set {
            let with: Vec<Simple> = variable.iter().chain(&entry.commands).cloned().collect();
            if replaced::in_commands(&with) != replaced::in_commands(&entry.commands) {
                entry = Registration {
                    kept: Kept::CrontabPair {
                        above: (*above).to_owned(),
                        line: line.to_owned(),
                    },
                    commands: with,
                };
            }
        }
        found.push(entry);
    }
    found
}

/// The variable a crontab line sets for the entries after it, as `NAME=value`.
fn cron_variable(line: &str) -> Option<String> {
    if line.starts_with(|c: char| c.is_ascii_digit() || "*@#".contains(c)) {
        return None;
    }
    let bare = |s: &str| s.trim().trim_matches(['"', '\'']).to_owned();
    let (name, value) = line.split_once('=')?;
    Some(format!("{}={}", bare(name), bare(value)))
}

/// What a crontab line runs: what follows its five fields, or its `@daily` and the like.
fn cron_line(line: &str) -> Option<Registration> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let fields = if line.starts_with('@') { 1 } else { 5 };
    let mut rest = line;
    for _ in 0..fields {
        rest = rest.split_once(char::is_whitespace)?.1.trim_start();
    }
    Some(Registration {
        kept: Kept::Crontab(line.to_owned()),
        commands: replaced::commands(&cron_command(rest)),
    })
}

/// The command cron hands its shell: `\%` is a percent sign, and a bare one ends the command.
fn cron_command(written: &str) -> String {
    let mut command = String::new();
    for c in written.chars() {
        if c == '%' {
            if !command.ends_with('\\') {
                break;
            }
            command.pop();
        }
        command.push(c);
    }
    command
}

/// The user's own systemd services.
fn systemd() -> Read {
    let (mut found, mut problems) = (Vec::new(), Vec::new());
    for file in files(&systemd_folder(), "service") {
        match fs::read_to_string(&file) {
            Ok(text) => found.push(Registration {
                kept: Kept::Systemd(file.clone()),
                commands: unit_commands(&text),
            }),
            Err(e) => problems.push(format!("{} cannot be read: {e}", file.display())),
        }
    }
    (found, problems)
}

/// Where the user's own systemd units are.
#[must_use]
pub fn systemd_folder() -> PathBuf {
    crate::system::env::var_os("XDG_CONFIG_HOME")
        .map_or_else(
            || {
                crate::project::paths::home()
                    .unwrap_or_default()
                    .join(".config")
            },
            PathBuf::from,
        )
        .join("systemd/user")
}

/// What a unit starts, the folder it starts in, the files it sends its output to and the variables it
/// sets, `%%` and `$$` being how systemd writes a percent and a dollar sign.
fn unit_commands(text: &str) -> Vec<Simple> {
    let (mut folder, mut rest) = (Vec::new(), Vec::new());
    for line in unit_lines(text) {
        let Some((key, value)) = line.trim().split_once('=') else {
            continue;
        };
        // `%h` is the person's home folder.
        let value = value
            .trim()
            .split("%%")
            .map(|part| part.replace("%h", "$HOME"));
        let value = value.collect::<Vec<_>>().join("%");
        match key.trim_end() {
            "WorkingDirectory" => {
                folder.push(starts_in(value.trim_start_matches('-').trim_matches('"')));
            }
            "StandardOutput" | "StandardError" => {
                let file = ["append:", "file:", "truncate:"]
                    .iter()
                    .find_map(|way| value.strip_prefix(way));
                rest.extend(file.map(writes_to));
            }
            "Environment" => rest.extend(replaced::commands(&value)),
            key if key.starts_with("ExecStart") => {
                let program = value.trim_start_matches(['-', '+', '!', ':', '@']);
                rest.extend(replaced::commands(&program.replace("$$", "$")));
            }
            _ => {}
        }
    }
    folder.extend(rest);
    folder
}

/// The settings of a unit, one a line: a line that ends in a backslash goes on in the next one that
/// is no comment.
fn unit_lines(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut goes_on = false;
    for line in text.lines() {
        if line.trim_start().starts_with(['#', ';']) {
            continue;
        }
        let (part, more) = line
            .strip_suffix('\\')
            .map_or((line, false), |part| (part, true));
        match lines.last_mut().filter(|_| goes_on) {
            Some(last) => {
                last.push(' ');
                last.push_str(part);
            }
            None => lines.push(part.to_owned()),
        }
        goes_on = more;
    }
    lines
}

/// Each task in Task Scheduler's root folder with what it starts, the action in base64 of UTF-16
/// so that no quote or line break is lost on the way.
///
/// Task Scheduler is asked through its own interface and without a cmdlet: the first one that a
/// module holds, `New-Object` among them, has Windows PowerShell look through every installed
/// module, which can take longer than a person waits for a page. An action of type 0 starts a
/// program, and a listing of 1 holds the hidden tasks too.
const TASKS: &str = "$s = [Activator]::CreateInstance([type]::GetTypeFromProgID('Schedule.Service')); $s.Connect(); foreach ($t in $s.GetFolder('\\').GetTasks(1)) { foreach ($a in $t.Definition.Actions) { if ($a.Type -eq 0 -and $a.Path) { $t.Name + \"`t\" + [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($a.Path + ' ' + $a.Arguments)) } } }";

/// How long Task Scheduler may take to answer, which is at once unless something holds it: a page
/// that shows more than schedules does not wait for it.
const TASKS_TIMEOUT: Duration = Duration::from_secs(4);
const TASKS_OUTPUT: usize = 4 * 1024 * 1024;

/// The tasks in Task Scheduler's root folder.
fn task_scheduler() -> Read {
    if !cfg!(windows) {
        return Read::default();
    }
    let unread = |why: &str| {
        (
            Vec::new(),
            vec![format!("Task Scheduler cannot be read: {why}")],
        )
    };
    let mut command = crate::system::process::windows_powershell_command();
    command.args(["-NoProfile", "-NonInteractive", "-Command", TASKS]);
    match crate::system::process::run_bounded(command, TASKS_TIMEOUT, TASKS_OUTPUT) {
        Ok(out) if out.timed_out => unread("it did not answer in time"),
        Ok(out) if out.code == Some(0) => (
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .filter_map(task_line)
                .collect(),
            Vec::new(),
        ),
        Ok(out) => unread(String::from_utf8_lossy(&out.stderr).trim()),
        Err(e) => unread(&e.to_string()),
    }
}

fn task_line(line: &str) -> Option<Registration> {
    let (name, action) = line.trim_end().split_once('\t')?;
    Some(Registration {
        kept: Kept::Task(name.to_owned()),
        commands: replaced::commands(&replaced::decoded(action)?),
    })
}

#[cfg(test)]
mod tests {
    use super::{cron_line, plist_commands, task_line, unit_commands, Registration};
    use std::path::Path;

    /// The words of every command, for a test to look through.
    fn words(commands: &[nightshift_domain::replaced::Simple]) -> String {
        commands
            .iter()
            .map(|c| c.words.join(" "))
            .collect::<Vec<_>>()
            .join(" ; ")
    }

    #[test]
    fn each_scheduler_gives_the_command_it_holds() {
        let plist = "<plist><dict><key>Label</key><string>x</string><key>WorkingDirectory</key><string>/w</string><key>ProgramArguments</key>\n<array>\n<string>/bin/sh</string><string>-c</string><string>cd &apos;/w/a&amp;b&apos; &amp;&amp; ns start-run</string></array></dict></plist>";
        assert!(words(&plist_commands(plist)).ends_with("cd /w/a&b ; ns start-run"));
        assert!(words(&plist_commands(plist)).contains("cd /w ;"));
        let line =
            cron_line("5 4 * * * cd '/w' && ns start-run  # nightshift:w-1").expect("a line");
        assert_eq!(words(&line.commands), "cd /w ; ns start-run");
        assert_eq!(
            words(&cron_line("@daily ns start-run").expect("a line").commands),
            "ns start-run"
        );
        assert_eq!(cron_line("# 5 4 * * * ns start-run"), None);
        assert!(words(&unit_commands(
            "[Service]\nExecStart=/bin/sh -c 'ns start-run --plan 5%%'\n"
        ))
        .ends_with("ns start-run --plan 5%"));
        let action = nightshift_domain::base64::encode(
            &"powershell.exe -Command \"& 'C:\\ns\\ns.ps1' start-run\""
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<u8>>(),
        );
        let task = task_line(&format!("Nightly\t{action}\r")).expect("a task");
        assert_eq!(task.kept.to_string(), "the scheduled task Nightly");
        assert!(words(&task.commands).ends_with("C:\\ns\\ns.ps1 start-run"));
    }

    #[test]
    fn a_registration_is_a_projects_own_only_when_it_names_its_folder() {
        let held = |line: &str| Registration {
            kept: super::Kept::Task(String::new()),
            commands: nightshift_domain::replaced::commands(line),
        };
        // A whole path names its drive on Windows.
        let w = if cfg!(windows) { "C:/w" } else { "/w" };
        let project = format!("{w}/api");
        let project = Path::new(&project);
        assert!(held(&format!("cd '{w}/api' && ns start-run")).concerns(&[project]));
        assert!(
            held(&format!("claude -p go >> {w}/api/.nightshift/runtime/l")).concerns(&[project])
        );
        assert!(!held(&format!("cd {w}/api-2 && ns start-run")).concerns(&[project]));
        assert!(!held("ns start-run --plan api").concerns(&[project]));
    }

    #[cfg(unix)]
    #[test]
    fn a_crontab_is_read_as_cron_reads_it() {
        use super::crontab;
        let held = crontab("MAILTO = \"a b c d e f\"\n0 1 * * * claude -p first\nNIGHTSHIFT_RUN=night\n0 2 * * * cd '/w/50\\%' && claude -p go\n0 3 * * * NIGHTSHIFT_SHIFT=night claude -p go\n0 4 * * * mail me%ns start-run\n");
        let kept: Vec<String> = held.iter().map(|r| r.kept.to_string()).collect();
        assert_eq!(held.len(), 4, "{kept:?}");
        assert!(
            kept[1].contains("`NIGHTSHIFT_RUN=night` and `0 2"),
            "{kept:?}"
        );
        assert!(held[1].concerns(&[Path::new("/w/50%")]));
        assert!(kept[2].starts_with("the crontab line `0 3"), "{kept:?}");
        assert!(words(&held[3].commands).ends_with("mail me"));
    }

    #[test]
    fn a_unit_is_read_as_systemd_reads_it() {
        let held = Registration {
            kept: super::Kept::Task(String::new()),
            commands: unit_commands("[Service]\nExecStart=-/bin/sh -c \"echo $$HOME 5%% \\\n# a comment\n  && ns start-run >> out/log\"\nWorkingDirectory=/w/a b\nStandardOutput=append:/w/a b/run/log\n"),
        };
        assert!(words(&held.commands).contains("echo $HOME 5% ; ns start-run"));
        let outputs: Vec<_> = held.outputs().into_iter().map(|(_, f)| f).collect();
        assert!(outputs.contains(&"/w/a b/out/log".into()), "{outputs:?}");
        assert!(outputs.contains(&"/w/a b/run/log".into()), "{outputs:?}");
    }
}
