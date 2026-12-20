//! `ns export-support` writes the bundle as the shell does: a full run with every marker, a lease,
//! long and free-form settings redacted, a legacy workspace, a broken rules file and policy, a
//! linked task root, and the refusals.

use std::path::Path;

use regex::Regex;

use crate::support::{compare_writes_env, Fixture};

const TEMPLATE: &str =
    include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json");

/// The bundle's time, and the system it was made on, which is the recording machine's.
fn stamp(t: &str) -> String {
    let t = Regex::new(r"[0-9]{8}T[0-9]{6}Z")
        .expect("compiles")
        .replace_all(t, "<stamp>");
    Regex::new(r"(?m)^uname: .*$")
        .expect("compiles")
        .replace_all(&t, "uname: <system>")
        .into_owned()
}

fn plugin(_: &Path) -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift");
    vec![(
        "NIGHTSHIFT_PLUGIN_ROOT".to_owned(),
        nightshift_infra::paths::resolved(root)
            .expect("the plugin")
            .display()
            .to_string(),
    )]
}

fn case(name: &str, build: &dyn Fn(&Fixture), args: impl Fn(&Path) -> Vec<String>) {
    compare_writes_env(
        "export-support",
        name,
        Some("night"),
        build,
        args,
        &plugin,
        &stamp,
    );
}

fn project(p: &Path) -> Vec<String> {
    vec!["--project".to_owned(), p.display().to_string()]
}

fn full(f: &Fixture) {
    f.file("state-version", "4\n");
    f.file(
        "rules.json",
        &TEMPLATE.replacen(
            "\"expectedEmail\": \"\"",
            "\"expectedEmail\": \"owner@example.invalid\"",
            1,
        ),
    );
    f.file(
        "shifts/night/punch-list.md",
        "## Items\n\n- [ ] **1. One.**\n",
    );
    f.file("shifts/night/runtime/.shift-armed", "");
    f.file("shifts/night/STOP", "");
    f.file("shifts/night/runtime/.shift-pulse", "1735689600 s\n");
    f.file(
        "shifts/night/runtime/.shift-session",
        "sid\n/t\n\n\nclaude\n",
    );
    f.file(
        "shifts/night/runtime/.shift-lease",
        "sid\nclaude\n4\nn0nce\n999999\n\n",
    );
    f.file("shifts/night/runtime/.watchman", "999999\n");
    f.file("shifts/night/runtime/.watch-reason", "usage-limit\n");
    f.file(
        "shifts/night/runtime/capabilities.json",
        "{\"items\": [1, 2, 3]}\n",
    );
}

#[test]
fn export_support_answers_as_the_shell_does() {
    case("es-full", &full, project);
    let legacy = |f: &Fixture| {
        f.file("punch-list.md", "## Items\n");
        f.file("rules.json", "{ broken");
        f.file("shift-policy.json", "[]\n");
        f.file(".shift-lease", "garbage\n");
    };
    case("es-legacy", &legacy, project);
    let linked = |f: &Fixture| {
        full(f);
        f.file(".nightshift-link", &format!("{}\n", f.project.display()));
    };
    case("es-linked", &linked, project);
    case(
        "es-bad-link",
        &|f: &Fixture| f.file(".nightshift-link", "relative\n"),
        project,
    );
    case(
        "es-no-state",
        &|f: &Fixture| std::fs::remove_dir_all(f.project.join(".nightshift")).expect("removed"),
        project,
    );
    for (name, argv) in [
        ("es-bogus", vec!["--bogus"]),
        ("es-help", vec!["--help"]),
        ("es-no-value", vec!["--project"]),
    ] {
        case(name, &full, move |_| {
            argv.iter().map(|s| (*s).to_owned()).collect()
        });
    }
}
