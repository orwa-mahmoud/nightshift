//! The settings a shift works under are told to its agent from what is in force, never from its
//! punch list: with each item, when its work begins, and as soon as one changes, each kept in the
//! shift log with when.

use std::process::Command;

use nightshift_application::project::site::Site;

use crate::support::{execute, Fixture};

const LIST: &str = "# Punch List — night\n\n## Never idle\n\n- Keep going.\n\n## Gates\n\n- `npm test`\n\n## Items\n\n- [ ] **1. Light the lamp.** <!-- id: aa11 -->\n";

fn shift(f: &Fixture) {
    f.file("state-version", "5\n");
    f.file(
        "rules.json",
        r#"{ "shift": { "verificationProfile": "balanced", "push": true } }"#,
    );
    f.file("shifts/night/punch-list.md", LIST);
    f.file(
        "shifts/night/rules.json",
        r#"{ "shift": { "verificationProfile": "strict" }, "askOwner": { "mode": "ask", "waitMinutes": 15, "onTimeout": "defer" } }"#,
    );
    f.file("shifts/night/runtime/.shift-armed", "");
    f.file("shifts/night/runtime/.shift-session", "s1\n\n\n\nclaude\n");
}

fn next_item_command(f: &Fixture) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .args(["punch-list", "next", "--project"])
        .arg(&f.project)
        .current_dir(&f.project)
        .env("HOME", &f.project)
        .env("NIGHTSHIFT_SHIFT", "night");
    command
}

fn next_item(f: &Fixture) -> String {
    let (out, err, code) = execute(next_item_command(f), None);
    assert_eq!(code, 0, "{err}");
    out
}

/// Windows has its zone from the system, not from `TZ`.
#[cfg(unix)]
#[test]
fn a_deadline_written_for_the_hour_the_clocks_skip_still_ends_the_shift() {
    let f = Fixture::new("deadline-clocks-change");
    shift(&f);
    f.file("shifts/night/runtime/deadline", "2099-03-29T02:30:00\n");
    let mut command = next_item_command(&f);
    command.env("TZ", "CET-1CEST,M3.5.0,M10.5.0/3");
    let (out, err, code) = execute(command, None);
    assert_eq!(code, 0, "{err}");
    assert!(
        out.contains("- Length: until 2099-03-29 03:30 (UTC+02:00)"),
        "{out}"
    );
}

fn deadline(f: &Fixture, at: i64) {
    f.file("shifts/night/runtime/deadline", &format!("{at}\n"));
}

#[test]
fn the_agent_is_told_the_settings_in_force_and_each_change_is_kept_with_its_time() {
    let f = Fixture::new("settings-in-force");
    shift(&f);
    // 2099-01-01 10:00 and 12:00 UTC, read at UTC+04:00.
    deadline(&f, 4_070_944_800);

    let printed = next_item(&f);
    assert!(
        printed.contains("settings in force:\n- Questions: ask, wait 15 minutes, then leave it open and go on\n- Checks: after each item\n- Length: until 2099-01-01 14:00 (UTC+04:00), then start nothing new\n- Commit: commit your work, as many commits as you judge unless the contract says\n- Push: push your commits to the branch's remote as you make them, without force\n- Bugs: fix every bug you find on the way, and record it in the snag log with its fix\n"),
        "{printed}"
    );
    assert!(
        printed.ends_with("- [ ] **1. Light the lamp.** <!-- id: aa11 -->\n"),
        "{printed}"
    );

    let site = Site::open(&f.project, Some("night".into())).expect("the site opens");
    let told = nightshift_application::host::pulse::notices_for(&site, "s1", "claude");
    assert!(
        told.contains("settings: in force for this shift — Questions: ask, wait 15 minutes, then leave it open and go on; Checks: after each item; Length: until 2099-01-01 14:00 (UTC+04:00), then start nothing new; Commit: commit your work, as many commits as you judge unless the contract says; Push: push your commits to the branch's remote as you make them, without force; Bugs: fix every bug you find on the way, and record it in the snag log with its fix."),
        "{told}"
    );
    assert!(
        !nightshift_application::host::pulse::notices_for(&site, "s1", "claude")
            .contains("settings:"),
        "said once while nothing changes"
    );

    // The owner gives the shift two more hours, and the project asks no more questions.
    deadline(&f, 4_070_952_000);
    let told = nightshift_application::host::pulse::notices_for(&site, "s1", "claude");
    assert!(
        told.contains("settings: changed — Length: until 2099-01-01 16:00 (UTC+04:00), then start nothing new (was until 2099-01-01 14:00 (UTC+04:00), then start nothing new)."),
        "{told}"
    );
    assert!(!told.contains("Questions:"), "only what changed: {told}");
    assert!(next_item(&f).contains("- Length: until 2099-01-01 16:00 (UTC+04:00)"));

    // The shift's own rules leave its work uncommitted, over the project's.
    f.file(
        "shifts/night/rules.json",
        r#"{ "shift": { "verificationProfile": "strict", "commit": false }, "askOwner": { "mode": "ask", "waitMinutes": 15, "onTimeout": "defer" } }"#,
    );
    let told = nightshift_application::host::pulse::notices_for(&site, "s1", "claude");
    assert!(
        told.contains("settings: changed — Commit: leave your changes uncommitted for the person to review (was commit your work, as many commits as you judge unless the contract says)."),
        "{told}"
    );

    // The project keeps its shifts to what was asked.
    f.file(
        "rules.json",
        r#"{ "shift": { "verificationProfile": "balanced", "push": true, "fixBugs": false } }"#,
    );
    let told = nightshift_application::host::pulse::notices_for(&site, "s1", "claude");
    assert!(
        told.contains("settings: changed — Bugs: fix a bug only in this shift's own work"),
        "{told}"
    );

    let log = crate::support::read_record(
        f.project
            .join(".nightshift/shifts/night/runtime/shift-log.md"),
    )
    .expect("the shift log is written");
    let lines: Vec<&str> = log.lines().filter(|l| l.contains("settings")).collect();
    assert_eq!(lines.len(), 4, "{log}");
    assert!(
        lines[0].contains(" · settings in force: Questions: ask, wait 15 minutes"),
        "{log}"
    );
    assert!(
        lines[1].contains(" · settings changed: Length: until 2099-01-01 16:00 (UTC+04:00), then start nothing new (was until 2099-01-01 14:00 (UTC+04:00), then start nothing new)"),
        "{log}"
    );
    assert!(
        lines[2].contains(" · settings changed: Commit: leave your changes uncommitted"),
        "{log}"
    );
    assert!(
        !crate::support::read_record(f.project.join(".nightshift/shifts/night/punch-list.md"))
            .expect("the list reads")
            .contains("Length"),
        "the punch list never holds them"
    );
}

#[test]
fn a_shift_at_rest_prints_its_item_without_settings() {
    let f = Fixture::new("settings-at-rest");
    shift(&f);
    std::fs::remove_file(
        f.project
            .join(".nightshift/shifts/night/runtime/.shift-armed"),
    )
    .expect("disarmed");
    assert!(!next_item(&f).contains("settings in force"));
}
