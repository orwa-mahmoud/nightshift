//! The commands the operating system's own schedulers hold for one project, read from launchd's
//! agents, the crontab, the user's systemd units and Task Scheduler. Nothing is registered,
//! changed or removed.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::LazyLock;

use nightshift_domain::replaced::{self, Simple};
use regex::Regex;

/// One command a scheduler holds, and where it is kept, as a person finds it again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registration {
    pub kept: String,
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
                path.is_absolute()
                    && folders.iter().any(|folder| {
                        path.starts_with(folder)
                            || crate::paths::resolved(&path).is_ok_and(|p| p.starts_with(folder))
                    })
            })
    }
}

/// The path `word` names, its leading `~` or `$HOME` read as the shell reads it.
#[must_use]
pub fn from_home(word: &str) -> PathBuf {
    let rest = ["~", "$HOME", "${HOME}"].iter().find_map(|lead| {
        word.strip_prefix(lead)
            .filter(|rest| rest.is_empty() || rest.starts_with('/'))
    });
    match (rest, crate::paths::home()) {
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
    let Some(home) = crate::paths::home() else {
        return (found, problems);
    };
    for file in files(&home.join("Library/LaunchAgents"), "plist") {
        match plist_text(&file) {
            Ok(text) => found.push(Registration {
                kept: format!("the launchd agent {}", file.display()),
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

/// What a property list starts: the folder it starts in, the variables it sets, and its program.
fn plist_commands(plist: &str) -> Vec<Simple> {
    let settings = SETTING.captures_iter(plist).map(|pair| {
        let value = unescaped(&pair[2]);
        if &pair[1] == "WorkingDirectory" {
            vec!["cd".to_owned(), value]
        } else {
            vec![format!("{}={value}", &pair[1])]
        }
    });
    let program = ARGUMENTS.captures(plist).map(|array| {
        STRING
            .captures_iter(&array[1])
            .map(|s| unescaped(&s[1]))
            .collect::<Vec<_>>()
    });
    settings
        .chain(program)
        .flat_map(|words| replaced::program(&words))
        .collect()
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
    (lines.lines().filter_map(cron_line).collect(), Vec::new())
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
        kept: format!("the crontab line `{line}`"),
        commands: replaced::commands(rest),
    })
}

/// The user's own systemd services.
fn systemd() -> Read {
    let (mut found, mut problems) = (Vec::new(), Vec::new());
    for file in files(&systemd_folder(), "service") {
        match fs::read_to_string(&file) {
            Ok(text) => found.push(Registration {
                kept: format!("the systemd unit {}", file.display()),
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
    std::env::var_os("XDG_CONFIG_HOME")
        .map_or_else(
            || crate::paths::home().unwrap_or_default().join(".config"),
            PathBuf::from,
        )
        .join("systemd/user")
}

/// What a unit starts, the folder it starts in and the variables it sets, `%%` being how systemd
/// writes a percent sign.
fn unit_commands(text: &str) -> Vec<Simple> {
    text.lines()
        .filter_map(|l| {
            let (key, value) = l.trim().split_once('=')?;
            let value = value.replace("%%", "%");
            match key {
                "WorkingDirectory" => Some(format!("cd {value}")),
                "ExecStart" | "Environment" => Some(value),
                _ => None,
            }
        })
        .flat_map(|line| replaced::commands(&line))
        .collect()
}

/// Each task in Task Scheduler's root folder with what it starts, the action in base64 of UTF-16
/// so that no quote or line break is lost on the way.
const TASKS: &str = "Get-ScheduledTask -TaskPath '\\' -ErrorAction SilentlyContinue | ForEach-Object { $name = $_.TaskName; $_.Actions | Where-Object { $_.Execute } | ForEach-Object { $name + \"`t\" + [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($_.Execute + ' ' + $_.Arguments)) } }";

/// The tasks in Task Scheduler's root folder.
fn task_scheduler() -> Read {
    if !cfg!(windows) {
        return Read::default();
    }
    let out = crate::process::windows_powershell_command()
        .args(["-NoProfile", "-NonInteractive", "-Command", TASKS])
        .stdin(Stdio::null())
        .output();
    match out {
        Ok(out) if out.status.success() => (
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .filter_map(task_line)
                .collect(),
            Vec::new(),
        ),
        Ok(out) => (
            Vec::new(),
            vec![format!(
                "Task Scheduler cannot be read: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            )],
        ),
        Err(e) => (
            Vec::new(),
            vec![format!("Task Scheduler cannot be read: {e}")],
        ),
    }
}

fn task_line(line: &str) -> Option<Registration> {
    let (name, action) = line.trim_end().split_once('\t')?;
    Some(Registration {
        kept: format!("the scheduled task {name}"),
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
        assert_eq!(task.kept, "the scheduled task Nightly");
        assert!(words(&task.commands).ends_with("C:\\ns\\ns.ps1 start-run"));
    }

    #[test]
    fn a_registration_is_a_projects_own_only_when_it_names_its_folder() {
        let held = |line: &str| Registration {
            kept: String::new(),
            commands: nightshift_domain::replaced::commands(line),
        };
        let project = Path::new("/w/api");
        assert!(held("cd '/w/api' && ns start-run").concerns(&[project]));
        assert!(held("claude -p go >> /w/api/.nightshift/runtime/l").concerns(&[project]));
        assert!(!held("cd /w/api-2 && ns start-run").concerns(&[project]));
        assert!(!held("ns start-run --plan api").concerns(&[project]));
    }
}
