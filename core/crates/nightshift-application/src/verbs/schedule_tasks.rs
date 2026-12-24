//! A Windows scheduled start: one Task Scheduler task per workspace, generated for the owner to
//! register. Its action runs PowerShell with an encoded command, so paths with spaces and quotes
//! survive; it starts once a day as the user who registers it, makes up for a missed start once that
//! user is logged in again, and never starts a second agent beside one still working.

use std::process::Stdio;

/// The folder Task Scheduler keeps the task in: its root, which needs no folder of its own.
pub const TASK_PATH: &str = "\\";

/// The marks PowerShell takes for a single quote: the straight one and the typographic ones.
const SINGLE_QUOTES: [char; 5] = ['\'', '\u{2018}', '\u{2019}', '\u{201a}', '\u{201b}'];

/// One PowerShell literal: single quotes, an inner quote doubled.
fn literal(s: &str) -> String {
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

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// `text` as PowerShell's `-EncodedCommand` and `FromBase64String` read it: UTF-16LE, base64.
fn encoded(text: &str) -> String {
    let bytes: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    nightshift_domain::base64::encode(&bytes)
}

/// What one scheduled start runs.
pub struct Task<'a> {
    pub workspace: &'a str,
    pub name: &'a str,
    /// The shift it starts, named now so one added later does not change it; empty for none.
    pub shift: &'a str,
    pub agent: &'a str,
    pub prompt: &'a str,
    pub log: &'a str,
}

impl Task<'_> {
    /// The PowerShell the task's action runs.
    #[must_use]
    pub fn script(&self) -> String {
        let shift = if self.shift.is_empty() {
            String::new()
        } else {
            format!("$env:NIGHTSHIFT_SHIFT = {}; ", literal(self.shift))
        };
        format!(
            "& {{ Set-Location -LiteralPath {}; {shift}{} {} *>> {} }}",
            literal(self.workspace),
            self.agent,
            literal(self.prompt),
            literal(self.log)
        )
    }

    /// The task's definition, first started at `start` (`YYYY-MM-DDTHH:MM:SS`, local) as `user`.
    #[must_use]
    pub fn xml(&self, start: &str, user: &str) -> String {
        format!(
            r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.4" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Start the Nightshift shift of {workspace}</Description>
    <URI>{uri}</URI>
  </RegistrationInfo>
  <Triggers>
    <CalendarTrigger>
      <StartBoundary>{start}</StartBoundary>
      <Enabled>true</Enabled>
      <ScheduleByDay><DaysInterval>1</DaysInterval></ScheduleByDay>
    </CalendarTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>{user}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>LeastPrivilege</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>true</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>
    <IdleSettings>
      <StopOnIdleEnd>false</StopOnIdleEnd>
      <RestartOnIdle>false</RestartOnIdle>
    </IdleSettings>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <RunOnlyIfIdle>false</RunOnlyIfIdle>
    <WakeToRun>false</WakeToRun>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>powershell.exe</Command>
      <Arguments>-NoProfile -NonInteractive -ExecutionPolicy Bypass -EncodedCommand {command}</Arguments>
      <WorkingDirectory>{workspace}</WorkingDirectory>
    </Exec>
  </Actions>
</Task>
"#,
            workspace = xml_escape(self.workspace),
            uri = xml_escape(&format!("{TASK_PATH}{}", self.name)),
            user = xml_escape(user),
            command = encoded(&self.script()),
        )
    }

    /// The one PowerShell command that registers the task from `xml`.
    #[must_use]
    pub fn register_command(&self, xml: &str) -> String {
        format!(
            "$xml = [Text.Encoding]::Unicode.GetString([Convert]::FromBase64String('{}')); Register-ScheduledTask -TaskPath '{TASK_PATH}' -TaskName {} -Xml $xml",
            encoded(xml),
            literal(self.name)
        )
    }

    /// The one PowerShell command that unregisters the task.
    #[must_use]
    pub fn unregister_command(&self) -> String {
        format!(
            "Unregister-ScheduledTask -TaskPath '{TASK_PATH}' -TaskName {} -Confirm:$false",
            literal(self.name)
        )
    }
}

/// The account a task runs as: the user who generates it, `DOMAIN\user` where Windows names one.
#[must_use]
pub fn user() -> String {
    let name = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_default();
    match std::env::var("USERDOMAIN") {
        Ok(domain) if !domain.is_empty() => format!("{domain}\\{name}"),
        _ => name,
    }
}

/// The state Task Scheduler reports for the task named `name` (`Ready`, `Running`, `Disabled`),
/// `None` when no such task is registered or Task Scheduler cannot be asked.
#[must_use]
pub fn state(name: &str) -> Option<String> {
    // Asked through Task Scheduler's own interface, whose states are numbers: loading the module
    // behind `Get-ScheduledTask` can take many seconds.
    let script = format!(
        "$s = [Activator]::CreateInstance([type]::GetTypeFromProgID('Schedule.Service')); $s.Connect(); try {{ $t = $s.GetFolder('{TASK_PATH}').GetTask({}) }} catch {{ exit 0 }}; @('Unknown', 'Disabled', 'Queued', 'Ready', 'Running')[$t.State]",
        literal(name)
    );
    let out = nightshift_infra::process::windows_powershell_command()
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let state = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (out.status.success() && !state.is_empty()).then_some(state)
}

#[cfg(test)]
mod tests {
    use super::{encoded, literal, Task};

    fn task() -> Task<'static> {
        Task {
            workspace: "C:\\Work\\it's mine",
            name: "Nightshift-it-s-mine-0a1b2c3d4e5f",
            shift: "",
            agent: "claude -p",
            prompt: "/nightshift:start",
            log: "C:\\Work\\it's mine\\.nightshift\\runtime\\scheduled.log",
        }
    }

    #[test]
    fn the_action_quotes_every_path() {
        assert_eq!(
            task().script(),
            "& { Set-Location -LiteralPath 'C:\\Work\\it''s mine'; claude -p '/nightshift:start' *>> 'C:\\Work\\it''s mine\\.nightshift\\runtime\\scheduled.log' }"
        );
        assert_eq!(literal("Dan\u{2019}s"), "'Dan\u{2019}\u{2019}s'");
        let named = Task {
            shift: "night-1",
            ..task()
        };
        assert!(named
            .script()
            .contains("$env:NIGHTSHIFT_SHIFT = 'night-1'; claude"));
    }

    #[test]
    fn the_definition_escapes_and_encodes() {
        let xml = task().xml("2026-12-13T04:05:00", "PC\\me");
        assert!(xml.contains(
            "<Description>Start the Nightshift shift of C:\\Work\\it&apos;s mine</Description>"
        ));
        assert!(xml.contains("<URI>\\Nightshift-it-s-mine-0a1b2c3d4e5f</URI>"));
        assert!(xml.contains("<MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>"));
        assert!(xml.contains(&format!(
            "-EncodedCommand {}</Arguments>",
            encoded(&task().script())
        )));
        assert_eq!(encoded("A"), "QQA=");
    }
}
