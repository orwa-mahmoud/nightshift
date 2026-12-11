//! `ns path` answers exactly as the shell runtime does: same output, same messages, same status,
//! on legacy, single-run, several-run and helper workspaces.

mod support;

use support::{compare, Fixture};

#[test]
fn path_matches_the_shell_runtime_on_every_layout() {
    let legacy = Fixture::new("legacy");
    legacy.file("punch-list.md", "# Punch List\n");

    let one = Fixture::new("one-run");
    one.file("state-version", "3\n");
    one.file("runs/night/punch-list.md", "# Punch List — night\n");

    let several = Fixture::new("several");
    several.file("state-version", "3\n");
    several.file("runs/night/punch-list.md", "x\n");
    several.file("runs/day/punch-list.md", "x\n");
    several.file(
        "runs/night/helpers/helper-ab12/run/helper",
        "parent=night\nitem=ab12\n",
    );

    for fixture in [&legacy, &one, &several] {
        for run in [
            None,
            Some("night"),
            Some("day"),
            Some("night-helper-ab12"),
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
