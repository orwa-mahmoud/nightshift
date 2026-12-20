//! `ns schedule`: print the config the operating system needs to start a shift at a fixed time,
//! filled in for one project, and the one command that installs it. It registers nothing.
//!
//! `--at HH:MM` prints a launchd, cron or systemd entry; `--list` shows what is registered;
//! `--remove` prints how to unregister it; `--preflight` checks the site and every host that
//! can be scheduled, writing nothing. Exit 0 printed, 1 usage or a missing project, 3 already
//! registered.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use nightshift_domain::punch::{count_boxes, open_boxes_anywhere};
use nightshift_domain::state_kind::{refuse_message, StateKind};
use nightshift_infra::host_adapter;
use nightshift_infra::hosts;
use nightshift_infra::prefs;
use nightshift_infra::shift_end::rule;
use nightshift_infra::site::Site;
use nightshift_infra::work_mode::WorkMode;
use nightshift_infra::workspace::workspace_root;

use super::schedule_path::{agent_program, entry_path, EntryPath};

const USAGE: &str = include_str!("../../usage/schedule.txt");

/// What every entry asks its agent: the skill that starts the shift.
const START: &str = "/nightshift:start";

/// How much of a command cron keeps on macOS and on the systems that share its source; the rest of
/// the line is dropped without a word.
const CRON_COMMAND_MAX: usize = 999;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Generate,
    List,
    Remove,
    Preflight,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Os {
    Launchd,
    Cron,
    Systemd,
    TaskScheduler,
}

struct Args {
    project: PathBuf,
    at: String,
    /// The agent `--agent` names; empty for the scheduled host's own at the chosen access.
    agent: String,
    /// `--access`: `project` or `full`; empty for the project's `schedule.codexAccess`.
    access: String,
    target: String,
    mode: Mode,
}

fn usage(message: &str) -> u8 {
    eprintln!("schedule: {message}");
    print!("{USAGE}");
    1
}

fn fail(message: &str) -> u8 {
    eprintln!("schedule: {message}");
    1
}

fn parse(args: &[String]) -> Result<Args, u8> {
    let mut a = Args {
        project: std::env::current_dir().unwrap_or_default(),
        at: String::new(),
        agent: String::new(),
        access: String::new(),
        target: String::new(),
        mode: Mode::Generate,
    };
    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        match flag {
            "--project" | "--at" | "--agent" | "--access" | "--target" => {
                let value = args
                    .get(i + 1)
                    .cloned()
                    .ok_or_else(|| usage(&format!("{flag} needs a value")))?;
                match flag {
                    "--project" => a.project = PathBuf::from(value),
                    "--at" => a.at = value,
                    "--agent" => a.agent = value,
                    "--access" => a.access = value,
                    _ => a.target = value,
                }
                i += 2;
                continue;
            }
            "--list" => a.mode = Mode::List,
            "--remove" => a.mode = Mode::Remove,
            "--preflight" => a.mode = Mode::Preflight,
            "-h" | "--help" => {
                print!("{USAGE}");
                return Err(1);
            }
            other => return Err(usage(&format!("unknown argument: {other}"))),
        }
        i += 1;
    }
    Ok(a)
}

/// `s` in single quotes, as a shell reads it back.
fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// `s` as one quoted argument of a systemd command line, where `%` and `$` stand for something else
/// even inside quotes.
fn systemd_quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' | '"' => out.extend(['\\', c]),
            '%' | '$' => out.extend([c, c]),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// `s` in single quotes for a command in a crontab. Some crons read a backslash before a `%` or
/// another backslash as their own, so the quotes end and start again after each one.
fn cron_quote(s: &str) -> String {
    let parts: Vec<String> = s
        .split('\\')
        .map(|part| part.replace('\'', r"'\''"))
        .collect();
    format!("'{}'", parts.join(r"\''"))
}

/// A command as a crontab holds it: cron ends one at a `%` with no backslash before it.
fn cron_escape(command: &str) -> String {
    let mut out = String::new();
    for c in command.chars() {
        if c == '%' && !out.ends_with('\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// One project's scheduled entry: where its config lives and what it runs.
struct Entry {
    host: PathBuf,
    project: PathBuf,
    site: Site,
    os: Os,
    label: String,
    marker: String,
    unit: String,
    plist: PathBuf,
    service: PathBuf,
    timer: PathBuf,
    systemd_dir: PathBuf,
    log: String,
    /// The `PATH` the entry gives its agent.
    path: EntryPath,
    /// The Task Scheduler task, the shift it names and the agent it starts.
    task: String,
    shift: String,
    agent: String,
    /// What the owner is told of the access a narrowed scheduled agent runs with; empty for none.
    note: String,
}

fn home() -> PathBuf {
    nightshift_infra::paths::home().unwrap_or_default()
}

/// The scheduler `--target` names, or the system's own when it names none.
fn os_for(target: &str) -> Result<Os, u8> {
    Ok(match target {
        "" if cfg!(target_os = "macos") => Os::Launchd,
        "" if cfg!(windows) => Os::TaskScheduler,
        "" | "cron" => Os::Cron,
        "launchd" => Os::Launchd,
        "systemd" => Os::Systemd,
        "task-scheduler" => Os::TaskScheduler,
        _ => {
            return Err(fail(
                "--target must be launchd, cron, systemd, or task-scheduler",
            ))
        }
    })
}

/// The owner's own `schedule.accessNote`, empty included; `None` when the rules set none.
fn owner_note(site: &Site) -> Option<String> {
    let rules = site.path("rules")?;
    let doc: serde_json::Value = serde_json::from_str(&fs::read_to_string(rules).ok()?).ok()?;
    doc.get("schedule")?
        .get("accessNote")?
        .as_str()
        .map(str::to_owned)
}

/// The agent the entry starts and the note on its access: `--agent` as given, else the scheduled
/// host's own at the access `--access` or the project's `schedule.codexAccess` names, `project`
/// when neither does. A host whose access that narrows carries the owner's `schedule.accessNote`,
/// else the note the host ships.
fn scheduled_agent(a: &Args, site: &Site) -> Result<(String, String), u8> {
    if !a.agent.is_empty() {
        return Ok((a.agent.clone(), String::new()));
    }
    let access = if a.access.is_empty() {
        prefs::pref(site, "schedule", "codexAccess")
    } else {
        a.access.clone()
    };
    let full = match access.as_str() {
        "" | "project" => false,
        "full" => true,
        other => {
            return Err(fail(&format!(
                "--access must be project or full, got {other}"
            )))
        }
    };
    let Some(host) = hosts::schedule_host() else {
        return Ok((String::new(), String::new()));
    };
    let note = if !full && hosts::schedule_access_narrowed(host) {
        owner_note(site)
            .unwrap_or_else(|| hosts::field(host, "SCHEDULE_ACCESS_NOTE").unwrap_or_default())
    } else {
        String::new()
    };
    Ok((hosts::schedule_agent(host, full), note))
}

fn entry(a: &Args) -> Result<Entry, u8> {
    let host = nightshift_infra::paths::resolved(&a.project)
        .map_err(|_| fail(&format!("cannot cd to {}", a.project.display())))?;
    let project = workspace_of(&host)?;
    let site = Site::open(&project, super::named_shift())
        .map_err(|e| fail(&format!("the layout table cannot be read: {e}")))?;
    let id = schedule_id(&project);
    let shift = shift_of(&site, a.mode)?;
    let site = if shift.is_empty() {
        site
    } else {
        site.for_shift(&shift)
    };
    let log = site
        .path("scheduled-log")
        .map_or_default(|p| p.display().to_string());
    let (agent, note) = scheduled_agent(a, &site)?;
    let os = os_for(&a.target)?;
    let label = format!("com.nightshift.{id}");
    let systemd_dir = nightshift_infra::registrations::systemd_folder();
    let unit = format!("nightshift-{id}");
    Ok(Entry {
        path: entry_path(&std::env::var_os("PATH").unwrap_or_default(), &agent),
        plist: home().join(format!("Library/LaunchAgents/{label}.plist")),
        service: systemd_dir.join(format!("{unit}.service")),
        timer: systemd_dir.join(format!("{unit}.timer")),
        marker: format!("# nightshift:{id}"),
        task: nightshift_domain::schedule::task_name(&project.display().to_string()),
        shift,
        agent,
        note,
        host,
        project,
        site,
        os,
        label,
        unit,
        systemd_dir,
        log,
    })
}

/// The workspace `host` names, itself or through its link, once it holds readable records.
fn workspace_of(host: &Path) -> Result<PathBuf, u8> {
    let link = host.join(nightshift_domain::layout::LINK_FILE);
    let project = if link.exists() || link.is_symlink() {
        workspace_root(host).map_err(|_| {
            fail(&format!(
                "invalid .nightshift-link at {} — Nightshift will not guess a workspace",
                host.display()
            ))
        })?
    } else {
        host.to_path_buf()
    };
    if !project
        .join(nightshift_domain::layout::STATE_FOLDER)
        .is_dir()
    {
        return Err(fail(&format!(
            "no .nightshift at {} — run Setup first (/nightshift:setup on Claude Code; ask Nightshift to set up on Codex)",
            project.display()
        )));
    }
    let kind = nightshift_infra::state_dir::kind(&project);
    if matches!(kind, StateKind::Malformed | StateKind::Future) {
        return Err(fail(&refuse_message(kind)));
    }
    Ok(project)
}

/// The entry's id: the project folder's name as a slug, then the checksum of its path.
fn schedule_id(project: &Path) -> String {
    let name = project
        .file_name()
        .map_or_default(|n| n.to_string_lossy().into_owned());
    let slug: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    format!(
        "{}-{}",
        slug.trim_end_matches('-'),
        nightshift_domain::cksum::cksum(project.display().to_string().as_bytes())
    )
}

/// The shift the entry starts; empty for a workspace without shifts. An agent working for a shift is
/// none of its own. Generating an entry with several shifts and none named is refused.
fn shift_of(site: &Site, mode: Mode) -> Result<String, u8> {
    if !site.keeps_shifts() {
        return Ok(String::new());
    }
    let planned = site.planned_shifts();
    let list = planned.join(" ");
    if let Some(named) = super::named_shift().filter(|n| !n.is_empty()) {
        let known = nightshift_domain::layout::shifts(site.state());
        if known.contains(&named) && !planned.contains(&named) {
            return Err(fail(&format!(
                "{named} is an agent of a shift, not a shift: set NIGHTSHIFT_SHIFT to one of {list}"
            )));
        }
        return Ok(site.selected_shift().unwrap_or_default());
    }
    match planned.as_slice() {
        [only] => Ok(only.clone()),
        [_, _, ..] if mode == Mode::Generate => Err(fail(&format!(
            "several shifts and none named: set NIGHTSHIFT_SHIFT to one of {list}"
        ))),
        _ => Ok(String::new()),
    }
}

fn output(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

impl Entry {
    /// The command the entry runs, each text in it quoted by `quote`.
    fn command(&self, quote: fn(&str) -> String) -> String {
        let shift = if self.shift.is_empty() {
            String::new()
        } else {
            format!("NIGHTSHIFT_SHIFT={} ", quote(&self.shift))
        };
        format!(
            "cd {} && PATH={} {shift}{} {} >> {} 2>&1",
            quote(self.workspace_text()),
            quote(&self.path.text),
            self.agent,
            quote(START),
            quote(&self.log)
        )
    }

    /// The command as launchd and systemd hand it to the shell.
    fn line(&self) -> String {
        self.command(shell_quote)
    }

    /// The command as the crontab holds it, its marker included; why when cron would not run it.
    fn cron_command(&self) -> Result<String, String> {
        let command = format!(
            "{}  {}",
            cron_escape(&self.command(cron_quote)),
            self.marker
        );
        if command.contains(['\n', '\r']) {
            return Err("a crontab has no way to write a line break, and this project's path or its agent has one".into());
        }
        if command.len() > CRON_COMMAND_MAX {
            return Err(format!(
                "cron keeps {CRON_COMMAND_MAX} characters of a command and drops the rest, and this one needs {}: use --target {}",
                command.len(),
                if cfg!(target_os = "macos") { "launchd" } else { "systemd" }
            ));
        }
        Ok(command)
    }

    /// The lines of `launchctl list` or `crontab -l` that name this entry.
    fn os_lines(&self) -> Vec<String> {
        let (program, args, needle): (&str, &[&str], &str) = match self.os {
            Os::Launchd => ("launchctl", &["list"], &self.label),
            Os::Cron => ("crontab", &["-l"], &self.marker),
            Os::Systemd | Os::TaskScheduler => return Vec::new(),
        };
        output(program, args)
            .unwrap_or_default()
            .lines()
            .filter(|l| l.contains(needle))
            .map(str::to_owned)
            .collect()
    }

    fn registered(&self) -> bool {
        match self.os {
            Os::Launchd => self.plist.is_file() || !self.os_lines().is_empty(),
            Os::Systemd => self.service.is_file() || self.timer.is_file(),
            Os::Cron => !self.os_lines().is_empty(),
            Os::TaskScheduler => super::schedule_tasks::state(&self.task).is_some(),
        }
    }

    /// This entry as a Windows scheduled task.
    fn windows_task(&self) -> super::schedule_tasks::Task<'_> {
        super::schedule_tasks::Task {
            workspace: self.workspace_text(),
            name: &self.task,
            shift: &self.shift,
            agent: &self.agent,
            prompt: START,
            log: &self.log,
        }
    }

    fn workspace_text(&self) -> &str {
        self.project.to_str().unwrap_or_default()
    }

    fn show_registered(&self) -> String {
        self.registered_lines()
            .into_iter()
            .fold(String::new(), |mut out, (label, value)| {
                for part in ["  ", label, &value, "\n"] {
                    out.push_str(part);
                }
                out
            })
    }

    /// What the scheduler holds of this entry, as labelled values: the files it was written to,
    /// the scheduler's own lines for it, or the task and its state.
    fn registered_lines(&self) -> Vec<(&'static str, String)> {
        let mut found = Vec::new();
        match self.os {
            Os::Launchd => {
                if self.plist.is_file() {
                    found.push(("plist:    ", self.plist.display().to_string()));
                }
                found.extend(self.os_lines().into_iter().map(|l| ("launchd:  ", l)));
            }
            Os::Systemd => {
                for (label, f) in [("service:  ", &self.service), ("timer:    ", &self.timer)] {
                    if f.is_file() {
                        found.push((label, f.display().to_string()));
                    }
                }
            }
            Os::Cron => found.extend(self.os_lines().into_iter().map(|l| ("crontab:  ", l))),
            Os::TaskScheduler => {
                found.push((
                    "task: ",
                    format!("{}{}", super::schedule_tasks::TASK_PATH, self.task),
                ));
                if let Some(state) = super::schedule_tasks::state(&self.task) {
                    found.push(("state: ", state));
                }
            }
        }
        found
    }

    fn open(&self, key: &str, counter: fn(&str) -> usize) -> usize {
        self.site
            .path(key)
            .and_then(|p| fs::read_to_string(p).ok())
            .map_or(0, |t| counter(&t))
    }

    fn open_items(&self) -> usize {
        self.open("punch-list", |t| count_boxes(t, ' '))
    }
}

/// Why a scheduled start would refuse over the work mode or its receipts folder.
fn receipts_refusal(site: &Site) -> Option<&'static str> {
    let Some(mode) = nightshift_infra::work_target::work_mode(site) else {
        return Some("work-mode is malformed");
    };
    let unset = site
        .path("work-mode")
        .and_then(|p| fs::metadata(p).ok())
        .is_none_or(|m| m.len() == 0);
    if unset
        && nightshift_infra::work_mode::propose(site.workspace()).ok() == Some(WorkMode::Artifact)
    {
        return Some("work mode is unset; Setup would propose artifact - a scheduled start will refuse to arm");
    }
    if mode == WorkMode::Workspace && nightshift_infra::repositories::selected(site).is_err() {
        return Some("the workspace's repositories cannot be used as they are chosen; ns doctor names what is wrong - a scheduled start will refuse to arm");
    }
    if mode == WorkMode::Artifact {
        let dir = nightshift_infra::receipts::dir(site);
        if fs::symlink_metadata(&dir).is_ok() && !nightshift_infra::state_dir::is_plain_folder(&dir)
        {
            return Some("artifact receipts path is not a usable directory - a scheduled start will refuse to arm");
        }
    }
    None
}

/// `ns schedule`; the record verbs (`add`, `list`, `show`, ...) go to the schedule records.
pub fn run(args: &[String]) -> u8 {
    if super::schedule_records::is_record(args) {
        return super::schedule_records::run(args);
    }
    let a = match parse(args) {
        Ok(a) => a,
        Err(code) => return code,
    };
    let e = match entry(&a) {
        Ok(e) => e,
        Err(code) => return code,
    };
    match a.mode {
        Mode::List => {
            if e.registered() {
                print!(
                    "Registered for {}:\n{}",
                    e.project.display(),
                    e.show_registered()
                );
            } else {
                println!("Nothing registered for {}", e.project.display());
            }
            0
        }
        Mode::Remove => remove(&e),
        Mode::Preflight => preflight(&e, &e.agent),
        Mode::Generate => generate(&e, &a.at),
    }
}

fn remove(e: &Entry) -> u8 {
    if !e.registered() {
        println!("Nothing registered for {}", e.project.display());
        return 0;
    }
    print!("To unregister:\n\n");
    match e.os {
        Os::Launchd => {
            let q = shell_quote(&e.plist.display().to_string());
            print!("  launchctl unload -w {q} && rm {q}\n\n");
        }
        Os::Systemd => {
            println!("  systemctl --user disable --now {}.timer", e.unit);
            println!(
                "  rm -f {} {}",
                shell_quote(&e.service.display().to_string()),
                shell_quote(&e.timer.display().to_string())
            );
            print!("  systemctl --user daemon-reload\n\n");
        }
        Os::Cron => print!("  crontab -l | grep -vF '{}' | crontab -\n\n", e.marker),
        Os::TaskScheduler => print!("  {}\n\n", e.windows_task().unregister_command()),
    }
    0
}

/// The open work a start would not promote, in the words `line` gives each count.
fn parked_work(
    e: &Entry,
    orders: &dyn Fn(usize) -> String,
    drafts: &dyn Fn(usize) -> String,
) -> Vec<String> {
    let mut out = Vec::new();
    let n = e.open("work-orders", open_boxes_anywhere);
    if n > 0 {
        out.push(orders(n));
    }
    let n = nightshift_infra::drafts::waiting(&e.site).drafts;
    if n > 0 {
        out.push(drafts(n));
    }
    out
}

/// The hosts whose descriptors name a scheduled agent.
fn scheduled_hosts() -> Vec<&'static str> {
    hosts::names()
        .into_iter()
        .filter(|h| hosts::field(h, "SCHEDULE_AGENT").is_some_and(|a| !a.is_empty()))
        .collect()
}

fn on_path(program: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|p| {
        std::env::split_paths(&p)
            .map(|d| d.join(program))
            .find(|f| f.is_file())
    })
}

fn shell_parses(line: &str) -> bool {
    Command::new(nightshift_infra::process::posix_shell("bash"))
        .args(["-n", "-c", line])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// The rules lines of the preflight, and whether any failed.
fn rules_lines(e: &Entry, out: &mut Vec<String>) -> bool {
    let rules = e.site.path("rules").filter(|p| p.is_file());
    let Some(rules) = rules else {
        out.push("FAIL rules.json is missing".into());
        return true;
    };
    let object = fs::read_to_string(&rules)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .is_some_and(|v| v.is_object());
    if !object {
        out.push("FAIL rules.json is unreadable or not a JSON object".into());
        return true;
    }
    let wm = rule(&e.site, "watchMinutes", "");
    let Ok(minutes) = wm.parse::<u64>() else {
        out.push("FAIL watchMinutes missing or not a whole number".into());
        return true;
    };
    out.push(format!("OK   rules.json (watchMinutes {wm})"));
    if minutes == 0 {
        return false;
    }
    let expand = |t: &str| {
        nightshift_domain::layout::expand_injected(
            e.site.table(),
            &e.project.display().to_string(),
            nightshift_domain::layout::layout_version(e.site.state()),
            &e.site.selected_shift().unwrap_or_default(),
            t,
        )
    };
    let mut failed = false;
    for (key, env, label) in [
        (
            "watchRetrySeconds",
            "NIGHTSHIFT_WATCH_RETRY",
            "watchRetrySeconds",
        ),
        (
            "revivalPrompt",
            "NIGHTSHIFT_REVIVAL_PROMPT",
            "revivalPrompt",
        ),
        (
            "freshRevivalPrompt",
            "NIGHTSHIFT_FRESH_PROMPT",
            "freshRevivalPrompt",
        ),
    ] {
        let value = rule(&e.site, key, env);
        let value = if key == "watchRetrySeconds" {
            value
        } else {
            expand(&value)
        };
        if value.is_empty() {
            out.push(format!(
                "FAIL {label} is empty — watchman will refuse to arm"
            ));
            failed = true;
        }
    }
    failed
}

fn preflight(e: &Entry, agent: &str) -> u8 {
    let mut out: Vec<String> = vec![
        "Nightshift schedule preflight".into(),
        format!("Host:      {}", e.host.display()),
        format!("Workspace: {}", e.project.display()),
        if e.host == e.project {
            "Link:      none (task root is the workspace)".into()
        } else {
            "Link:      valid".into()
        },
    ];
    let mut failed = false;
    failed |= work_lines(e, &mut out);
    if let Some(why) = receipts_refusal(&e.site) {
        out.push(format!("FAIL {why}"));
        failed = true;
    }
    failed |= rules_lines(e, &mut out);
    let open = e.open_items();
    if open == 0 {
        out.push("FAIL punch list has no open items — a scheduled start promotes nothing".into());
        failed = true;
        out.extend(parked_work(
            e,
            &|n| format!("NOTE {n} parked Hunt work order(s) — start will not promote them"),
            &|n| format!("NOTE {n} draft(s) — start will not promote them"),
        ));
    } else {
        out.push(format!("OK   punch list has {open} open item(s)"));
    }
    let scheduled = scheduled_hosts();
    failed |= if e.os == Os::TaskScheduler {
        task_lines(e, &mut out)
    } else {
        posix_lines(e, &mut out)
    };
    host_lines(e, &scheduled, agent, &mut out);
    if e.registered() {
        out.push(String::new());
        out.push("WARN an entry is already registered for this project — generate will refuse a second one".into());
    }
    out.push(String::new());
    if e.os == Os::TaskScheduler {
        out.push("Task uses the current interactive user token, makes up for a missed start when that user is next logged in, and never wakes a sleeping or powered-off machine.".into());
    }
    out.push("Preflight writes nothing and registers nothing.".into());
    for line in out {
        println!("{line}");
    }
    u8::from(failed)
}

/// The entry's own lines of the preflight on launchd, cron and systemd, and whether any failed.
fn posix_lines(e: &Entry, out: &mut Vec<String>) -> bool {
    let mut failed = false;
    out.push(format!("OK   generated label {}", e.label));
    out.push(format!("OK   output log {}", e.log));
    if shell_parses(&e.line()) {
        out.push("OK   shell entry parses".into());
    } else {
        out.push("FAIL shell entry is not valid shell".into());
        failed = true;
    }
    let (agent, found) = agent_program(&e.agent, e.path.text.as_ref());
    if !found {
        out.push(format!(
            "FAIL the agent {agent} is not on PATH - the entry would start nothing"
        ));
        failed = true;
    }
    if !e.path.note.is_empty() {
        out.push(format!("WARN {}", e.path.note));
    }
    match e.os {
        Os::Launchd => {
            out.push(format!("OK   launchd plist path {}", e.plist.display()));
            failed |= plist_lines(e, out);
        }
        Os::Systemd => out.push(format!("OK   systemd unit path {}", e.service.display())),
        Os::Cron | Os::TaskScheduler => {
            out.push(format!("OK   cron marker {}", e.marker));
            match e.cron_command() {
                Ok(command) => out.push(format!(
                    "OK   cron command of {} characters, within the {CRON_COMMAND_MAX} cron keeps",
                    command.len()
                )),
                Err(why) => {
                    out.push(format!("FAIL {why}"));
                    failed = true;
                }
            }
        }
    }
    failed
}

/// The task's own lines of the preflight on Windows, and whether any failed.
fn task_lines(e: &Entry, out: &mut Vec<String>) -> bool {
    out.push(format!(
        "OK   task path {}{}",
        super::schedule_tasks::TASK_PATH,
        e.task
    ));
    out.push(format!("OK   output log {}", e.log));
    let bin = e.agent.split_whitespace().next().unwrap_or_default();
    let bin = bin.trim_matches(['\'', '"']);
    out.push(if on_path(bin).is_some() {
        format!("OK   selected agent executable {bin}")
    } else {
        format!("WARN selected agent {bin} is not on PATH - a scheduled start cannot start it")
    });
    false
}

/// Each scheduled host's section of the preflight: its binary, and its own checks.
fn host_lines(e: &Entry, scheduled: &[&str], agent: &str, out: &mut Vec<String>) {
    for h in scheduled {
        let title = hosts::field(h, "TITLE").unwrap_or_default();
        let host_agent = hosts::field(h, "SCHEDULE_AGENT").unwrap_or_default();
        let bin = host_agent.split(' ').next().unwrap_or_default();
        out.push(String::new());
        out.push(title.clone());
        match on_path(bin) {
            Some(path) => out.push(format!("OK   binary {}", path.display())),
            None => out.push(format!(
                "WARN {bin} is not on PATH — a scheduled start cannot start {}",
                title.split(' ').next().unwrap_or_default()
            )),
        }
        if let Some(adapter) = host_adapter::for_host(h) {
            out.extend(adapter.schedule_check(&e.project, &e.host, agent));
        }
    }
}

/// The work target's lines of the preflight, and whether it failed.
fn work_lines(e: &Entry, out: &mut Vec<String>) -> bool {
    if let Ok(t) = nightshift_infra::work_target::work_target(&e.site) {
        out.push(format!("Work:      {}", t.display()));
        return false;
    }
    out.push("Work:      unresolved (workspace itself will be the cwd)".into());
    out.push(
        "FAIL work target could not be resolved - a scheduled start will refuse to arm".into(),
    );
    true
}

/// The entry's plist checked with `plutil` where macOS has it, else by its shape.
fn plist_lines(e: &Entry, out: &mut Vec<String>) -> bool {
    let sample = plist(e, "4", "5");
    if on_path("plutil").is_some() {
        let file =
            std::env::temp_dir().join(format!("nightshift-preflight.{}", std::process::id()));
        let linted = fs::write(&file, &sample).is_ok()
            && Command::new("plutil")
                .arg("-lint")
                .arg(&file)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success());
        if let Err(err) = fs::remove_file(&file) {
            eprintln!("schedule: {} was not removed: {err}", file.display());
        }
        out.push(
            if linted {
                "OK   launchd plist syntax"
            } else {
                "FAIL launchd plist syntax"
            }
            .into(),
        );
        return !linted;
    }
    let shaped = sample.contains("<key>Label</key>") && sample.contains("</plist>");
    out.push(
        if shaped {
            "OK   launchd plist structure"
        } else {
            "FAIL launchd plist structure"
        }
        .into(),
    );
    !shaped
}

/// The hour and minute of a 24-hour `HH:MM`; `None` after a refusal when `at` is not one on the clock.
fn hour_minute(at: &str) -> Option<(&str, &str)> {
    let b = at.as_bytes();
    let shaped = b.len() == 5
        && b[2] == b':'
        && (b'0'..=b'2').contains(&b[0])
        && b[1].is_ascii_digit()
        && (b'0'..=b'5').contains(&b[3])
        && b[4].is_ascii_digit();
    if !shaped {
        fail(&format!(
            "--at needs a 24-hour HH:MM, got {}",
            if at.is_empty() { "nothing" } else { at }
        ));
        return None;
    }
    let (hh, mm) = (&at[..2], &at[3..]);
    if hh > "23" {
        fail(&format!("{hh} is not a valid hour"));
        return None;
    }
    Some((hh, mm))
}

fn generate(e: &Entry, at: &str) -> u8 {
    let Some((hh, mm)) = hour_minute(at) else {
        return 1;
    };
    if e.registered() {
        print!(
            "Already registered for this project — nothing to install.\n\n{}",
            e.show_registered()
        );
        println!("\nTwo entries would put two agents on one punch list. Use --remove first to replace it.");
        return 3;
    }
    if let Some(why) = receipts_refusal(&e.site) {
        return fail(why);
    }
    if nightshift_infra::work_target::work_target(&e.site).is_err() {
        return fail("work target could not be resolved - a scheduled start will refuse to arm");
    }
    if e.open_items() == 0 {
        println!(
            "Note: the punch list has no open items. A scheduled start works the list it finds and"
        );
        println!(
            "promotes nothing, so queue the work before {at} or the start will find nothing to do."
        );
        for line in parked_work(
            e,
            &|n| format!("Parked Hunt work orders: {n} (start will not promote them)."),
            &|n| format!("Drafting-table items: {n} (start will not promote them)."),
        ) {
            println!("{line}");
        }
        println!();
    }
    let cron = if e.os == Os::Cron {
        match e.cron_command() {
            Ok(command) => command,
            Err(why) => return fail(&why),
        }
    } else {
        String::new()
    };
    print!("Scheduled start for {} at {at}\n\n", e.project.display());
    if !e.note.is_empty() {
        print!("Note: {}\n\n", e.note);
    }
    if e.os != Os::TaskScheduler && !e.path.note.is_empty() {
        print!("Note: {}\n\n", e.path.note);
    }
    let (h, m) = (
        hh.strip_prefix('0').unwrap_or(hh),
        mm.strip_prefix('0').unwrap_or(mm),
    );
    match e.os {
        Os::Launchd => {
            print!("{}", launchd_text(e, h, m));
            println!("A Mac that is asleep at {at} starts nothing — launchd defers the start to the next wake.");
            println!(
                "To have the machine wake for it: sudo pmset repeat wakeorpoweron MTWRFSU {at}:00"
            );
        }
        Os::Systemd => print!("{}", systemd_text(e, hh, mm)),
        Os::Cron => {
            print!("{}", cron_text(&cron, h, m));
            println!("A machine that is asleep or off at {at} starts nothing — cron does not make up for a missed start.");
        }
        Os::TaskScheduler => {
            let Some(text) = task_text(e, hh, mm) else {
                return fail(&format!("{at} is not a time on the clock"));
            };
            print!("{text}");
            println!("The task starts only in the current user session. StartWhenAvailable catches a missed time after login, but Nightshift does not wake or power on the machine.");
        }
    }
    let program = std::env::current_exe().unwrap_or_default();
    println!(
        "\nCheck what is registered: {} schedule --project {} --list",
        shell_quote(&program.display().to_string()),
        shell_quote(&e.project.display().to_string())
    );
    println!("Output of each start lands in {}", e.log);
    0
}

/// The task and the command that registers it; `None` when no such time is on the clock.
fn task_text(e: &Entry, hh: &str, mm: &str) -> Option<String> {
    let start = nightshift_infra::clock::next_local(hh.parse().ok()?, mm.parse().ok()?)?;
    let task = e.windows_task();
    let xml = task.xml(&start, &super::schedule_tasks::user());
    Some(format!(
        "Task: {}{}\n\nRun this PowerShell command to register it:\n\n  {}\n\nGenerated Task Scheduler XML:\n\n{xml}\n",
        super::schedule_tasks::TASK_PATH,
        e.task,
        task.register_command(&xml)
    ))
}

/// The launchd agent that starts the entry every day at the hour `h` and the minute `m`.
fn plist(e: &Entry, h: &str, m: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>{label}</string>
  <key>ProgramArguments</key>
  <array>
    <string>/bin/sh</string>
    <string>-c</string>
    <string>{run}</string>
  </array>
  <key>StartCalendarInterval</key>
  <dict>
    <key>Hour</key><integer>{h}</integer>
    <key>Minute</key><integer>{m}</integer>
  </dict>
  <key>RunAtLoad</key><false/>
</dict>
</plist>
"#,
        label = e.label,
        run = xml_escape(&e.line()),
    )
}

fn launchd_text(e: &Entry, h: &str, m: &str) -> String {
    format!(
        "Write this to {}:\n\n{}\nThen install it:\n\n  launchctl load -w {}\n\n",
        e.plist.display(),
        plist(e, h, m),
        shell_quote(&e.plist.display().to_string())
    )
}

fn systemd_text(e: &Entry, hh: &str, mm: &str) -> String {
    let q = |p: &Path| shell_quote(&p.display().to_string());
    format!(
        r"Proposed unit files (Nightshift writes none of these):

  {service}
  {timer}

# {unit}.service
[Unit]
Description=Nightshift scheduled start

[Service]
Type=oneshot
ExecStart=/bin/sh -c {exec}

# {unit}.timer
[Unit]
Description=Nightshift scheduled start

[Timer]
OnCalendar=*-*-* {hh}:{mm}:00
Persistent=true

[Install]
WantedBy=timers.target

Owner actions — Nightshift runs none of these:

  mkdir -p {qdir}
  # write the two unit files above to those paths
  systemctl --user daemon-reload
  systemctl --user enable --now {unit}.timer
  systemctl --user list-timers {unit}.timer
  systemctl --user disable --now {unit}.timer
  rm -f {qservice} {qtimer}
  systemctl --user daemon-reload

",
        service = e.service.display(),
        timer = e.timer.display(),
        exec = systemd_quote(&e.line()),
        qdir = q(&e.systemd_dir),
        unit = e.unit,
        qservice = q(&e.service),
        qtimer = q(&e.timer),
    )
}

fn cron_text(command: &str, h: &str, m: &str) -> String {
    let line = format!("{m} {h} * * * {command}");
    format!(
        "Add this line to your crontab (`crontab -e`):\n\n  {line}\n\nOr install it in one command:\n\n  ( crontab -l 2>/dev/null; printf '%s\\n' {} ) | crontab -\n\n",
        shell_quote(&line)
    )
}
