//! `ns start-watchman` refuses, and finds a watchman already at work, as the shell does.

use std::path::Path;
use std::process::Command;

use crate::support::{compare_writes, Fixture};

fn plugin() -> std::path::PathBuf {
    std::fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift"))
        .expect("the plugin resolves")
}

fn site(f: &Fixture) {
    f.file("state-version", "3\n");
    f.file("runs/night/punch-list.md", "# Punch List — night\n");
}

fn args(rest: &'static [&'static str]) -> impl Fn(&Path) -> Vec<String> {
    move |p| {
        let mut v = vec!["--project".to_owned(), p.display().to_string()];
        v.extend(rest.iter().map(|s| (*s).to_owned()));
        v
    }
}

#[test]
fn start_watchman_matches_the_shell() {
    std::env::set_var("NIGHTSHIFT_PLUGIN_ROOT", plugin());
    for (name, rest) in [
        ("sw-no-host", &[][..]),
        ("sw-bad-host", &["--host", "nobody"][..]),
        ("sw-bogus", &["--host", "claude", "--bogus"][..]),
        ("sw-no-value", &["--host"][..]),
    ] {
        let rest: &'static [&'static str] = rest;
        compare_writes("start-watchman", name, site, args(rest));
    }
    compare_writes("start-watchman", "sw-no-project", site, |_| {
        vec!["--host".into(), "claude".into()]
    });
    compare_writes(
        "start-watchman",
        "sw-no-state",
        |f| std::fs::remove_dir_all(f.project.join(".nightshift")).expect("the state goes"),
        args(&["--host", "claude"]),
    );
    compare_writes(
        "start-watchman",
        "sw-several",
        |f| {
            site(f);
            f.file("runs/day/punch-list.md", "# Punch List — day\n");
        },
        args(&["--host", "claude"]),
    );
    let mut sleeper = Command::new("sleep")
        .arg("60")
        .spawn()
        .expect("a process to hold the pid file");
    let pid = sleeper.id().to_string();
    let start = nightshift_infra::process::start_time(&pid);
    // The holder is a process this test starts; its pid is this run's own.
    let held = |t: &str| {
        regex::Regex::new(r"\(pid [0-9]+\)")
            .expect("compiles")
            .replace_all(t, "(pid <holder>)")
            .into_owned()
    };
    crate::support::compare_writes_as(
        "start-watchman",
        "sw-held",
        |f| {
            site(f);
            f.file(
                "runs/night/run/.watchman",
                &format!("{pid}\nstart:{start}\nscript:/x/watchman.sh\n"),
            );
        },
        args(&["--host", "claude"]),
        &held,
    );
    sleeper.kill().expect("the sleeper stops");
    sleeper.wait().expect("the sleeper is reaped");
}
