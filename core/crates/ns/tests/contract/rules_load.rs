//! The effective rules match the shell runtime: the team's file, the member settings a run
//! selected and the run's own file, read value by value, and the same reason when a strict read
//! refuses a layer.

use std::path::Path;
use std::process::Command;

use crate::support::Fixture;
use nightshift_application::project::site::Site;
use nightshift_application::rules::rules_loader::{load, NoNotice, Strictness};

fn shell(project: &Path, run: Option<&str>, call: &str) -> String {
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift/lib/lib.sh");
    let mut command = Command::new("bash");
    command
        .arg("-c")
        .arg(format!(". '{}'; {call}", lib.display()));
    command
        .env_remove("NIGHTSHIFT_SHIFT")
        .env("NS_RULES_NO_COPY", "1");
    if let Some(run) = run {
        command.env("NIGHTSHIFT_SHIFT", run);
    }
    command.current_dir(project);
    crate::recorded::shell(&mut command).stdout_text()
}

fn native_get(project: &Path, run: Option<&str>, block: &str, key: &str) -> String {
    let site = Site::open(project, run.map(str::to_owned)).expect("the site opens");
    load(&site, Strictness::Lenient, &NoNotice)
        .ok()
        .and_then(|rules| rules.get_in(block, key))
        .unwrap_or_default()
}

fn native_check(project: &Path, run: Option<&str>) -> String {
    let site = Site::open(project, run.map(str::to_owned)).expect("the site opens");
    match load(&site, Strictness::Strict, &NoNotice) {
        Ok(_) => String::new(),
        Err(reason) => {
            if let Some((path, detail)) = reason.split_once(": ") {
                format!(
                    "{}: {detail}\n",
                    crate::support::fixture_path(Path::new(path))
                )
            } else {
                format!("{reason}\n")
            }
        }
    }
}

#[test]
fn layered_rules_read_as_the_shell_reads_them() {
    let site = Fixture::new("layers");
    site.file("state-version", "5\n");
    site.file(
        "rules.json",
        "{\n  \"shift\": {\"hours\": 2, \"copyIn\": [\".env\", \"a\"]},\n  \"receipts\": {\"progressMinutes\": 20},\n  \"agents\": {\"coordinator\": {\"model\": \"\", \"fallback\": [{\"host\": \"cursor\"}]}}\n}\n",
    );
    site.file("settings/alice.json", "{\"shift\": {\"hours\": 3}, \"agents\": {\"coordinator\": {\"model\": \"opus\", \"fallback\": []}}}\n");
    site.file("shifts/night/punch-list.md", "# Punch List — night\n");
    site.file("shifts/night/runtime/member-settings", "alice\n");
    site.file(
        "shifts/night/rules.json",
        "{\"shift\": {\"copyIn\": [\"b\"]}}\n",
    );
    site.file("shifts/day/punch-list.md", "# Punch List — day\n");
    site.file("shifts/gone/punch-list.md", "# Punch List — gone\n");
    site.file("shifts/gone/runtime/member-settings", "bob\n");
    site.file("shifts/bad/punch-list.md", "# Punch List — bad\n");
    site.file("shifts/bad/rules.json", "{\"shift\": {\"hours\": 1,}}\n");

    let rules = site.project.join(".nightshift/rules.json");
    let rules = rules.to_string_lossy();
    for run in [Some("night"), Some("day"), Some("gone"), Some("bad"), None] {
        for (block, key) in [
            ("shift", "hours"),
            ("shift", "copyIn"),
            ("receipts", "progressMinutes"),
            ("agents", "coordinator.model"),
            ("agents", "coordinator.fallback"),
            ("shift", "absent"),
        ] {
            let expected = shell(
                &site.project,
                run,
                &format!("ns_rules_get_in '{rules}' {block} {key}"),
            );
            assert_eq!(
                native_get(&site.project, run, block, key),
                expected,
                "{block}.{key} for run {run:?}"
            );
        }
        let expected = shell(
            &site.project,
            run,
            &format!("ns_rules_check '{}'", site.project.display()),
        );
        assert_eq!(
            native_check(&site.project, run),
            expected,
            "the strict read for run {run:?}"
        );
    }
}

#[test]
fn a_project_not_moved_yet_keeps_its_rules_under_the_names_they_had() {
    let site = Fixture::new("earlier-names");
    site.file("state-version", "3\n");
    site.file(
        "rules.json",
        "{\"forbiddenCommands\": \"git push\", \"runs\": {\"layout\": \"date-name\"}, \"workers\": {\"helper\": {\"model\": \"opus\", \"fallback\": []}}}\n",
    );
    site.file("runs/night/punch-list.md", "# Punch List — night\n");
    let get = |block: &str, key: &str| native_get(&site.project, Some("night"), block, key);
    assert_eq!(get("agents", "builder.model"), "opus");
    assert_eq!(get("shifts", "layout"), "date-name");
    let open = Site::open(&site.project, Some("night".to_owned())).expect("the site opens");
    let rules = load(&open, Strictness::Lenient, &NoNotice).expect("the rules read");
    assert_eq!(
        rules.get_scalar("forbiddenCommands").as_deref(),
        Some("git push")
    );
}

/// A frozen shift whose project rules cannot be read keeps the copy it started with, not a later
/// project value.
#[test]
fn a_frozen_shift_keeps_its_copy_when_the_project_rules_cannot_be_read() {
    let site = Fixture::new("frozen-unreadable");
    site.file("state-version", "5\n");
    site.file(
        "rules.json",
        "{\"stallMax\": 2, \"forbiddenCommands\": \"git tag\"}\n",
    );
    site.file(
        "shifts/night/punch-list.md",
        "# Punch List — night\n\n## Items\n\n- [ ] **1. Open.** <!-- id: aa11 -->\n",
    );
    site.file("shifts/night/runtime/.shift-armed", "");
    site.file(
        "shifts/night/runtime/settings-in-force.json",
        r#"{
  "schemaVersion": 1,
  "profileKey": null,
  "profileTitle": null,
  "profileCopy": null,
  "rules": {"stallMax": 2, "forbiddenCommands": "git tag"},
  "projectRules": {"stallMax": 2, "forbiddenCommands": "git tag"},
  "beneathMember": {"stallMax": 2, "forbiddenCommands": "git tag"},
  "member": null,
  "memberRules": {},
  "settings": [
    {"name": "stallMax", "value": 2, "source": "project", "from": null, "builtIn": 0},
    {"name": "forbiddenCommands", "value": "git tag", "source": "project", "from": null, "builtIn": ""}
  ],
  "bansFromProject": {"forbiddenCommands": "git tag", "neverCommitPatterns": "", "protectedDirs": "", "elevation": []},
  "picks": []
}
"#,
    );
    site.file(
        "rules.json",
        "{\"stallMax\": 9, \"forbiddenCommands\": \"git push\"}\n",
    );
    site.file("rules.json", "{ this is not json\n");
    let open = Site::open(&site.project, Some("night".to_owned())).expect("the site opens");
    let rules = load(&open, Strictness::Lenient, &NoNotice).expect("the freeze still reads");
    assert_eq!(
        rules.get_scalar("forbiddenCommands").as_deref(),
        Some("git tag")
    );
    assert_eq!(rules.get_scalar("stallMax").as_deref(), Some("2"));
}
