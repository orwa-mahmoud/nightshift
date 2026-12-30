//! `ns start-watchman` refuses, and finds a watchman already at work, as the shell does; inside an
//! agent's sandbox it says what the watchman it starts cannot do.

use std::process::Command;

use nightshift_application::system::process::{signal, Signal};

use crate::support::{compare_writes, execute, plugin_root, project_args, Fixture};

pub(crate) const RULES: &str =
    include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json");

fn site(f: &Fixture) {
    f.file("state-version", "5\n");
    f.file("shifts/night/punch-list.md", "# Punch List — night\n");
}

#[test]
fn start_watchman_matches_the_shell() {
    std::env::set_var("NIGHTSHIFT_PLUGIN_ROOT", plugin_root());
    for (name, rest) in [
        ("sw-no-host", &[][..]),
        ("sw-bad-host", &["--host", "nobody"][..]),
        ("sw-bogus", &["--host", "claude", "--bogus"][..]),
        ("sw-no-value", &["--host"][..]),
    ] {
        let rest: &'static [&'static str] = rest;
        compare_writes("start-watchman", name, site, project_args(rest));
    }
    compare_writes("start-watchman", "sw-no-project", site, |_| {
        vec!["--host".into(), "claude".into()]
    });
    compare_writes(
        "start-watchman",
        "sw-no-state",
        |f| std::fs::remove_dir_all(f.project.join(".nightshift")).expect("the state goes"),
        project_args(&["--host", "claude"]),
    );
    compare_writes(
        "start-watchman",
        "sw-several",
        |f| {
            site(f);
            f.file("shifts/day/punch-list.md", "# Punch List — day\n");
        },
        project_args(&["--host", "claude"]),
    );
    let mut sleeper = crate::support::sleeper();
    let pid = sleeper.id().to_string();
    let start = nightshift_application::system::process::start_time(&pid);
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
                "shifts/night/runtime/.watchman",
                &format!("{pid}\nstart:{start}\nscript:/x/watchman.sh\n"),
            );
        },
        project_args(&["--host", "claude"]),
        &held,
    );
    sleeper.kill().expect("the sleeper stops");
    sleeper.wait().expect("the sleeper is reaped");
}

/// What `ns start-watchman --host codex` prints in `f`, run by a command that the agent's sandbox
/// holds when `inside`.
fn codex_watchman(f: &Fixture, inside: bool) -> String {
    let mut start = Command::new(env!("CARGO_BIN_EXE_ns"));
    start
        .args(["start-watchman", "--host", "codex", "--project"])
        .arg(&f.project)
        .env("NIGHTSHIFT_PLUGIN_ROOT", plugin_root())
        .env_remove("CODEX_SANDBOX_NETWORK_DISABLED")
        .env("CODEX_SANDBOX", if inside { "seatbelt" } else { "" });
    let (said, err, code) = execute(start, None);
    assert_eq!(code, 0, "{said}{err}");
    said
}

#[test]
fn a_watchman_started_inside_a_sandbox_says_it_revives_nothing() {
    for (name, inside) in [("sw-sandboxed", true), ("sw-outside", false)] {
        let f = Fixture::new(name);
        site(&f);
        f.file("rules.json", RULES);
        let started = codex_watchman(&f, inside);
        let own = started.lines().last().unwrap_or_default();
        let pid = own
            .strip_prefix("watchman started (pid ")
            .and_then(|rest| rest.strip_suffix(')'))
            .and_then(|pid| pid.parse().ok())
            .unwrap_or_else(|| panic!("the watchman's own line comes last: {started}"));
        // The second start finds the first one's watchman, and says the same of it.
        let found = codex_watchman(&f, true);
        assert!(signal(pid, Signal::Term), "the watchman {pid} is ended");
        for said in [&started, &found] {
            assert_eq!(said.contains("warn recovery "), inside, "{said}");
        }
        let own = format!("watchman already watching (pid {pid})\n");
        assert!(found.ends_with(&own), "{found}");
    }
}
