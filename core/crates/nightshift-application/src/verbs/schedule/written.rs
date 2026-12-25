//! What a schedule is written as: launchd, systemd, cron and Task Scheduler text, with each one's quoting.

use std::path::Path;

use super::Entry;
use crate::verbs::schedule_tasks;

/// How much of a command cron keeps on macOS and on the systems that share its source; the rest of
/// the line is dropped without a word.
pub(super) const CRON_COMMAND_MAX: usize = 999;

/// `s` in single quotes, as a shell reads it back.
pub(super) fn shell_quote(s: &str) -> String {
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
pub(super) fn cron_quote(s: &str) -> String {
    let parts: Vec<String> = s
        .split('\\')
        .map(|part| part.replace('\'', r"'\''"))
        .collect();
    format!("'{}'", parts.join(r"\''"))
}

/// A command as a crontab holds it: cron ends one at a `%` with no backslash before it.
pub(super) fn cron_escape(command: &str) -> String {
    let mut out = String::new();
    for c in command.chars() {
        if c == '%' && !out.ends_with('\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The task and the command that registers it; `None` when no such time is on the clock.
pub(super) fn task_text(e: &Entry, hh: &str, mm: &str) -> Option<String> {
    let start = nightshift_infra::clock::next_local(hh.parse().ok()?, mm.parse().ok()?)?;
    let task = e.windows_task();
    let xml = task.xml(&start, &schedule_tasks::user());
    Some(format!(
        "Task: {}{}\n\nRun this PowerShell command to register it:\n\n  {}\n\nGenerated Task Scheduler XML:\n\n{xml}\n",
        schedule_tasks::TASK_PATH,
        e.task,
        task.register_command(&xml)
    ))
}

/// The launchd agent that starts the entry every day at the hour `h` and the minute `m`.
pub(super) fn plist(e: &Entry, h: &str, m: &str) -> String {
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

pub(super) fn launchd_text(e: &Entry, h: &str, m: &str) -> String {
    format!(
        "Write this to {}:\n\n{}\nThen install it:\n\n  launchctl load -w {}\n\n",
        e.plist.display(),
        plist(e, h, m),
        shell_quote(&e.plist.display().to_string())
    )
}

pub(super) fn systemd_text(e: &Entry, hh: &str, mm: &str) -> String {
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
# The watchman outlives the agent it brings back.
KillMode=process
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

pub(super) fn cron_text(command: &str, h: &str, m: &str) -> String {
    let line = format!("{m} {h} * * * {command}");
    format!(
        "Add this line to your crontab (`crontab -e`):\n\n  {line}\n\nOr install it in one command:\n\n  ( crontab -l 2>/dev/null; printf '%s\\n' {} ) | crontab -\n\n",
        shell_quote(&line)
    )
}
