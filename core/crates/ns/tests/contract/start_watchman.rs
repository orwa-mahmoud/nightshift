//! `ns start-watchman` refuses, and finds a watchman already at work, as the shell does.

use crate::support::{compare_writes, plugin_root, project_args, Fixture};

fn site(f: &Fixture) {
    f.file("state-version", "4\n");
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
