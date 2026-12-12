//! `ns remote-control` and `ns park-needs` answer as the shell does. Remote Control is read and
//! turned on in a settings file inside each fixture: missing, empty, flipped from false, added
//! first, already on, and refused for a broken file, a non-object, a value that is not a boolean
//! and a folder. Items with denied elevation are parked once, as decision files or as lot lines.

use std::path::Path;

use crate::support::{compare_writes_env, compare_writes_named, Fixture};

const TEMPLATE: &str =
    include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json");

fn same(t: &str) -> String {
    t.to_owned()
}

/// A decision file's random id read as one.
fn ids(t: &str) -> String {
    regex::Regex::new(r"-[a-z0-9]{4}\.md")
        .expect("compiles")
        .replace_all(t, "-<id>.md")
        .into_owned()
}

fn config(p: &Path) -> Vec<(String, String)> {
    vec![(
        "CLAUDE_CONFIG_DIR".to_owned(),
        p.join("claude-config").display().to_string(),
    )]
}

fn settings(text: &'static str) -> impl Fn(&Fixture) {
    move |f| {
        let dir = f.project.join("claude-config");
        std::fs::create_dir_all(&dir).expect("a folder");
        std::fs::write(dir.join("settings.json"), text).expect("written");
    }
}

fn rc(name: &str, build: &dyn Fn(&Fixture), on: bool) {
    let argv = move |_: &Path| {
        if on {
            vec!["--on".to_owned()]
        } else {
            Vec::new()
        }
    };
    compare_writes_env("remote-control", name, None, build, argv, &config, &same);
}

#[test]
fn remote_control_answers_as_the_shell_does() {
    for on in [false, true] {
        let tag = if on { "on" } else { "read" };
        rc(&format!("rc-missing-{tag}"), &|_| {}, on);
        rc(&format!("rc-empty-{tag}"), &settings("{ }\n"), on);
        rc(
            &format!("rc-false-{tag}"),
            &settings("{\n  \"theme\": \"dark\",\n  \"remoteControlAtStartup\" :  false\n}\n"),
            on,
        );
        rc(
            &format!("rc-absent-{tag}"),
            &settings("{\n  \"theme\": \"dark\"\n}\n"),
            on,
        );
        rc(
            &format!("rc-true-{tag}"),
            &settings("{\"remoteControlAtStartup\": true}"),
            on,
        );
        rc(&format!("rc-broken-{tag}"), &settings("{ nope"), on);
        rc(&format!("rc-array-{tag}"), &settings("[1]"), on);
        rc(
            &format!("rc-other-{tag}"),
            &settings("{\"remoteControlAtStartup\": \"yes\"}"),
            on,
        );
    }
    let folder = |f: &Fixture| {
        std::fs::create_dir_all(f.project.join("claude-config/settings.json")).expect("a folder");
    };
    rc("rc-folder", &folder, true);
    compare_writes_env(
        "remote-control",
        "rc-bogus",
        None,
        |_| {},
        |_| vec!["--off".into()],
        &config,
        &same,
    );
    compare_writes_env(
        "remote-control",
        "rc-two",
        None,
        |_| {},
        |_| vec!["--on".into(), "--on".into()],
        &config,
        &same,
    );
}

fn denied(f: &Fixture) {
    let rules = TEMPLATE.replace("\"policy\": \"allow\"", "\"policy\": \"deny\"");
    f.file("rules.json", &rules);
}

#[test]
fn park_needs_answers_as_the_shell_does() {
    let runs = |f: &Fixture| {
        f.file("state-version", "3\n");
        denied(f);
        f.file(
            "runs/night/punch-list.md",
            "## Items\n\n- [ ] **1. Ship.** <!-- id: aa11 -->\n  - Run `docker compose up` then `brew install jq`.\n- [ ] **2. Plain.**\n",
        );
    };
    let args = |p: &Path| vec!["--project".to_owned(), p.display().to_string()];
    compare_writes_named(
        "park-needs",
        "pn-decisions",
        Some("night"),
        runs,
        args,
        &ids,
    );
    let already = |f: &Fixture| {
        runs(f);
        f.file(
            "runs/night/inbox/parking-lot.md",
            "# Parking lot\n\n---\n\n**needs allowance: containers** — item \"1. Ship. <!-- id: aa11 -->\" needs the containers elevation category, which is denied for this shift. Default: parked, worked last if the owner allows it before then.\n",
        );
    };
    compare_writes_named(
        "park-needs",
        "pn-already",
        Some("night"),
        already,
        args,
        &ids,
    );
    let legacy = |f: &Fixture| {
        denied(f);
        f.file(
            "punch-list.md",
            "## Items\n\n- [ ] **1. Root.**\n  - `sudo make install`\n",
        );
    };
    compare_writes_named("park-needs", "pn-legacy", None, legacy, args, &ids);
    let allowed = |f: &Fixture| {
        f.file("rules.json", TEMPLATE);
        f.file(
            "punch-list.md",
            "## Items\n\n- [ ] **1. Root.**\n  - `sudo make install`\n",
        );
    };
    compare_writes_named("park-needs", "pn-allowed", None, allowed, args, &ids);
    for (name, argv) in [
        ("pn-bogus", vec!["--bogus"]),
        ("pn-help", vec!["--help"]),
        ("pn-no-value", vec!["--project"]),
    ] {
        compare_writes_named(
            "park-needs",
            name,
            None,
            legacy,
            move |_| argv.iter().map(|s| (*s).to_owned()).collect(),
            &ids,
        );
    }
    compare_writes_named(
        "park-needs",
        "pn-no-state",
        None,
        |f| std::fs::remove_dir_all(f.project.join(".nightshift")).expect("removed"),
        args,
        &same,
    );
}
