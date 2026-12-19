//! `ns path` answers exactly as the shell runtime does: same output, same messages, same status,
//! on legacy, single-run, several-run and helper workspaces.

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
        "shifts/night/agents/builder-ab12/runtime/helper",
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
