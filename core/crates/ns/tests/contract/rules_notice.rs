//! A broken rules file on an armed shift: the read keeps the last rules that read, and the first
//! such read logs one line and parks one notice, as the shell does. A second read stays quiet.
//! Decision ids and times are compared as placeholders.

use std::path::Path;
use std::process::Command;

use crate::support::Fixture;
use nightshift_application::project::site::Site;
use nightshift_application::record::decisions::ParkNotice;
use nightshift_application::rules::rules_loader::{load, Strictness};
use regex::Regex;

fn normal(text: &str) -> String {
    let id = Regex::new(r"-[a-z][a-z0-9]{3}\.md").expect("compiles");
    let time = Regex::new(
        r"[0-9]{4}-[0-9]{2}-[0-9]{2}[ T][0-9]{2}:[0-9]{2}(:[0-9]{2})?( ?[+-][0-9]{2}:?[0-9]{2}|Z)?",
    )
    .expect("compiles");
    // A notice's file name carries the second it was parked, written with dashes.
    let named =
        Regex::new(r"[0-9]{4}-[0-9]{2}-[0-9]{2}-[0-9]{2}-[0-9]{2}-[0-9]{2}").expect("compiles");
    let text = named.replace_all(text, "<time>");
    time.replace_all(&id.replace_all(&text, "-<id>.md"), "<time>")
        .into_owned()
}

fn tree(site: &Fixture) -> Vec<(String, String)> {
    let ns = site.project.join(".nightshift");
    let mut out = Vec::new();
    let mut stack = vec![ns.clone()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir)
            .expect("the folder reads")
            .filter_map(Result::ok)
        {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let rel = crate::support::fixture_path(path.strip_prefix(&ns).expect("under the site"));
            if path.extension().is_some_and(|e| e == "lock") || rel.contains("/.lock") {
                continue;
            }
            if crate::support::native_only(Path::new(&rel)) {
                continue;
            }
            out.push((
                normal(&rel),
                normal(&crate::support::dated(
                    &std::fs::read_to_string(&path).unwrap_or_default(),
                )),
            ));
        }
    }
    out.sort();
    out
}

fn shell_hours(site: &Fixture) -> String {
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift/lib/lib.sh");
    let ns = site.project.join(".nightshift");
    let out = {
        let mut command = Command::new("bash");
        command
            .arg("-c")
            .arg(format!(
                ". '{}'; ns_rules_get_in \"$1/rules.json\" shift hours",
                lib.display()
            ))
            .arg("bash")
            .arg(&ns)
            .env("NIGHTSHIFT_SHIFT", "night")
            .current_dir(&site.project);
        crate::recorded::shell(&mut command)
    };
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn a_broken_rules_file_parks_one_notice_as_the_shell_does() {
    let shell_site = Fixture::new("notice-shell");
    let native_site = Fixture::new("notice-native");
    for site in [&shell_site, &native_site] {
        site.file("state-version", "5\n");
        site.file(
            "shifts/night/punch-list.md",
            "# Punch List — night\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n",
        );
        site.file("shifts/night/runtime/.shift-armed", "");
        site.file(
            "shifts/night/runtime/last-rules.json",
            "{\"shift\": {\"hours\": 4}}\n",
        );
        site.file("rules.json", "{\"shift\": {\"hours\": 2,}}\n");
    }
    std::env::set_var("NIGHTSHIFT_SHIFT", "night");
    let native =
        Site::open(&native_site.project, Some("night".to_owned())).expect("the site opens");
    for _ in 0..2 {
        let expected = shell_hours(&shell_site);
        let ours = load(&native, Strictness::Lenient, &ParkNotice)
            .ok()
            .and_then(|r| r.get_in("shift", "hours"))
            .unwrap_or_default();
        assert_eq!(ours, expected, "the hours the read keeps");
    }
    let parked = tree(&shell_site);
    assert!(
        parked
            .iter()
            .any(|(path, _)| path.contains("inbox/decisions/")),
        "the shell parked a notice: {parked:?}"
    );
    assert_eq!(tree(&native_site), parked);
}

/// A program that cannot check a pattern, one whose `PATH` leads to no working `grep`, holds rules for
/// broken that every other program reads. The two take turns, as an agent and the open app do.
#[cfg(unix)]
#[test]
fn rules_only_one_program_cannot_check_are_told_about_once() {
    let fixture = crate::competition::shift(
        "notice-two-programs",
        "- [ ] **1. One.** <!-- id: aa11 -->\n",
    );
    let rules = |pattern: &str| {
        serde_json::json!({ "elevation": { "sudo": { "pattern": pattern, "policy": "allow" } } })
            .to_string()
    };
    // A shift that started before its settings were copied follows the project's rules.
    std::fs::remove_file(
        fixture
            .project
            .join(".nightshift/shifts/night/runtime/settings-in-force.json"),
    )
    .expect("the shift holds no copy");
    fixture.file("rules.json", &rules("sudo"));
    let bin = fixture.project.join(".home/bin");
    std::fs::create_dir_all(&bin).expect("a folder");
    crate::agents_gone::stand_in(&fixture, &bin.join("grep"), "exit 2\n");
    let path = std::env::var("PATH").unwrap_or_default();
    let without_grep = format!("{}:{path}", bin.display());
    let read = |path: &str| {
        crate::competition::ns_with(
            &fixture,
            &["shift-policy", "resolve", "--table"],
            &[("PATH", path.to_owned())],
        )
    };
    let told = || {
        crate::support::files_under(
            &[fixture
                .project
                .join(".nightshift/shifts/night/inbox/decisions")],
            &|file| file.display().to_string().contains("rules-json-broke"),
        )
        .len()
    };
    let (_, err, code) = read(&path);
    assert_eq!(code, 0, "{err}");
    for _ in 0..3 {
        read(&without_grep);
        read(&path);
    }
    assert_eq!(told(), 1, "one notice about these rules");
    fixture.file("rules.json", &rules("doas"));
    read(&path);
    read(&without_grep);
    assert_eq!(told(), 2, "other rules are told about again");
}

/// A shift that keeps the settings it started with reads the project's rules for new bans alone, and
/// says once when it cannot.
#[cfg(unix)]
#[test]
fn a_started_shift_is_told_once_that_the_projects_rules_cannot_be_read() {
    let fixture =
        crate::competition::shift("notice-frozen", "- [ ] **1. One.** <!-- id: aa11 -->\n");
    let read = || {
        let (out, err, code) =
            crate::competition::ns_with(&fixture, &["shift-policy", "resolve", "--table"], &[]);
        assert_eq!(code, 0, "the shift goes on: {out}{err}");
    };
    let told = || {
        crate::support::files_under(
            &[fixture
                .project
                .join(".nightshift/shifts/night/inbox/decisions")],
            &|file| file.display().to_string().contains("rules-json-broke"),
        )
        .len()
    };
    read();
    assert_eq!(told(), 0, "nothing is wrong yet");
    fixture.file("rules.json", "{ \"forbiddenCommands\": ");
    read();
    read();
    assert_eq!(told(), 1, "one notice about this file");
    fixture.file("rules.json", "{}\n");
    read();
    fixture.file("rules.json", "{ broken again");
    read();
    assert_eq!(told(), 2, "a file that breaks again is told about again");
}
