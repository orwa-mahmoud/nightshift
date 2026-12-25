//! What `--preflight` looks at, the project and every agent a schedule can start.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use nightshift_infra::shift_end::rule;
use nightshift_infra::{host_adapter, hosts, rule_change};

use super::written::{plist, CRON_COMMAND_MAX};
use super::{parked_work, receipts_refusal, scheduled_hosts, Entry, Os};
use crate::verbs::schedule_path::agent_program;
use crate::verbs::schedule_tasks;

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
    if rule_change::document(&rules).is_err() {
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
            e.site.expand(&value)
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

pub(super) fn preflight(e: &Entry, agent: &str) -> u8 {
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
        schedule_tasks::TASK_PATH,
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
