//! `ns schedule`: print the config the operating system needs to start a shift at a fixed time,
//! filled in for one project, and the one command that installs it. It registers nothing.
//!
//! `--at HH:MM` prints a launchd, cron or systemd entry; `--list` shows what is registered;
//! `--remove` prints how to unregister it; `--preflight` checks the site and every host that
//! can be scheduled, writing nothing. Exit 0 printed, 1 usage or a missing project, 3 already
//! registered.

mod checks;
mod written;

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use crate::system::process::{Command, Run as _, Stdio};
use std::path::{Path, PathBuf};

use crate::host::hosts;
use crate::project::site::Site;
use crate::project::work_mode::WorkMode;
use crate::project::workspace::{records_folder, records_name, workspace_root};
use crate::rules::prefs;
use crate::rules::rule_change;
use nightshift_domain::punch::{count_boxes, open_boxes_anywhere};
use nightshift_domain::state_kind::{refuse_message, StateKind};

use super::schedule_path::{entry_path, EntryPath};
use checks::preflight;
use written::{
    cron_escape, cron_quote, cron_text, launchd_text, shell_quote, systemd_text, task_text,
    CRON_COMMAND_MAX,
};

const USAGE: &str = include_str!("../../usage/schedule.txt");

/// What every entry asks its agent: the skill that starts the shift.
const START: &str = "/nightshift:start";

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
        project: crate::system::env::current_dir().unwrap_or_default(),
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
    crate::project::paths::home().unwrap_or_default()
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
    let doc = rule_change::document(&rules).ok()?;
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
    let host = crate::system::fs::resolved(&a.project)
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
    let systemd_dir = crate::host::registrations::systemd_folder();
    let unit = format!("nightshift-{id}");
    Ok(Entry {
        path: entry_path(
            &crate::system::env::var_os("PATH").unwrap_or_default(),
            &agent,
        ),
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
    let project = workspace_root(host).map_err(|e| fail(&e.to_string()))?;
    if !records_folder(&project).holds_folder() {
        return Err(fail(&format!(
            "no {} at {} — run Setup first (/nightshift:setup on Claude Code; ask Nightshift to set up on Codex)",
            records_name(&project),
            project.display()
        )));
    }
    let kind = crate::project::state_dir::kind(&project);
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
            Os::Launchd => self.plist.holds_file() || !self.os_lines().is_empty(),
            Os::Systemd => self.service.holds_file() || self.timer.holds_file(),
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
                if self.plist.holds_file() {
                    found.push(("plist:    ", self.plist.display().to_string()));
                }
                found.extend(self.os_lines().into_iter().map(|l| ("launchd:  ", l)));
            }
            Os::Systemd => {
                for (label, f) in [("service:  ", &self.service), ("timer:    ", &self.timer)] {
                    if f.holds_file() {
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
            .and_then(|p| crate::shift::punch_file::read(&p).ok())
            .map_or(0, |t| counter(&t))
    }

    fn open_items(&self) -> usize {
        self.open("punch-list", |t| count_boxes(t, ' '))
    }
}

/// Why a scheduled start would refuse over the work mode or its receipts folder.
fn receipts_refusal(site: &Site) -> Option<&'static str> {
    let Some(mode) = crate::checkout::work_target::work_mode(site) else {
        return Some("work-mode is malformed");
    };
    let unset = site
        .path("work-mode")
        .and_then(|p| fs::metadata(p).ok())
        .is_none_or(|m| m.len() == 0);
    if unset
        && crate::project::work_mode::propose(site.workspace()).ok() == Some(WorkMode::Artifact)
    {
        return Some("work mode is unset; Setup would propose artifact - a scheduled start will refuse to arm");
    }
    if mode == WorkMode::Workspace && crate::checkout::repositories::selected(site).is_err() {
        return Some("the workspace's repositories cannot be used as they are chosen; ns doctor names what is wrong - a scheduled start will refuse to arm");
    }
    if mode == WorkMode::Artifact {
        let dir = crate::receipt::receipts::dir(site);
        if dir.is_named() && !crate::project::state_dir::is_plain_folder(&dir) {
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
    let n = crate::planning::drafts::waiting(&e.site).drafts;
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
    if crate::checkout::work_target::work_target(&e.site).is_err() {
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
        Os::Systemd => {
            print!("{}", systemd_text(e, hh, mm));
            println!("A user timer and what it started run only while you are logged in, unless `loginctl enable-linger` keeps them after you log out.");
        }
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
    let program = crate::system::env::current_exe().unwrap_or_default();
    println!(
        "\nCheck what is registered: {} schedule --project {} --list",
        shell_quote(&program.display().to_string()),
        shell_quote(&e.project.display().to_string())
    );
    println!("Output of each start lands in {}", e.log);
    0
}
