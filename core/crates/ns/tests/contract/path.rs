//! `ns path` answers exactly as the shell runtime does: same output, same messages, same status,
//! on legacy, single-run, several-run and agent workspaces.

use crate::support::{compare, Fixture};

#[test]
fn path_matches_the_shell_runtime_on_every_layout() {
    let legacy = Fixture::new("legacy");
    legacy.file("punch-list.md", "# Punch List\n");

    let one = Fixture::new("one-run");
    one.file("state-version", "4\n");
    one.file("shifts/night/punch-list.md", "# Punch List — night\n");

    let several = Fixture::new("several");
    several.file("state-version", "4\n");
    several.file("shifts/night/punch-list.md", "x\n");
    several.file("shifts/day/punch-list.md", "x\n");
    several.file(
        "shifts/night/agents/builder-ab12/runtime/agent",
        "parent=night\nitem=ab12\n",
    );

    for fixture in [&legacy, &one, &several] {
        for run in [
            None,
            Some("night"),
            Some("day"),
            Some("night-builder-ab12"),
            Some(".bad"),
        ] {
            for args in [
                vec!["--list"],
                vec!["punch-list", "armed", "receipts"],
                vec!["usage"],
                vec!["no-such-key"],
                vec![],
                vec!["--bogus"],
                vec!["--project"],
                vec!["--help"],
            ] {
                compare("path", fixture, run, &args);
            }
        }
    }
}

#[test]
fn path_refuses_a_link_it_cannot_trust_as_the_shell_does() {
    let project = Fixture::new("linked");
    project.file(".nightshift-link", "relative/path\n");
    compare("path", &project, None, &["punch-list"]);
}

#[test]
fn the_only_shift_is_meant_while_its_agents_work_and_none_is_once_there_are_two() {
    let f = Fixture::new("path-agents");
    f.file("state-version", "4\n");
    f.file("shifts/night/punch-list.md", "# Punch List — night\n");
    f.file(
        "shifts/night/agents/builder-ab12/runtime/agent",
        "parent=night\nitem=ab12\n",
    );
    let path = || {
        let mut ns = std::process::Command::new(env!("CARGO_BIN_EXE_ns"));
        ns.args(["path", "rules", "punch-list"])
            .current_dir(&f.project)
            .env("HOME", f.project.join(".home"))
            .env_remove("NIGHTSHIFT_SHIFT")
            .env_remove("CLAUDE_PROJECT_DIR")
            .env_remove("CODEX_PROJECT_DIR");
        crate::support::execute(ns, None)
    };
    let (out, _, code) = path();
    assert_eq!(code, 0);
    assert!(
        out.ends_with(".nightshift/shifts/night/punch-list.md\n"),
        "{out}"
    );
    f.file("shifts/day/punch-list.md", "# Punch List — day\n");
    let (out, err, code) = path();
    assert_eq!(code, 1, "{out}");
    assert!(err.contains("NIGHTSHIFT_SHIFT: day night\n"), "{err}");
    assert!(!out.contains(".unnamed"), "{out}");
}
