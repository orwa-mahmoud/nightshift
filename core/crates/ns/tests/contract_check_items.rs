//! `ns check-items` reports the same findings as the shell runtime, on real plans, punch lists and
//! drafting tables and on a drafting table built to trip every check.

mod support;

use std::path::PathBuf;

use support::{compare, Fixture};

const EDGE: &str = "# Drafting table\n\nnotes\n\n---\n\n- [ ] **1. Good.**\n  - Verify: `make test` passes\n  - Commit: `feat: x`\n  - Evidence: `shot.png`\n  - Budget: soft 45m / 2M tokens, hard 1h\n- [ ] **2. Vague** <!-- id: ab12 -->\n  - Verify: it works well\n  - Evidence:\n  - Budget: soon\n  - [ ] nested box\n\n- [ ] 3 - Continued verify\n  - Verify:\n    WHEN a THEN b\n  - Receipt: done\n\n<!--\n- [ ] in a comment\n-->\n```\n- [ ] in a fence\n```\n  - [ ] stray indented\nplain line\n- [x] **4. No lines.**\n";

fn corpus() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let mut files = Vec::new();
    for root in [
        home.join("Developer/oss/nightshift/.nightshift"),
        home.join("Developer/sample/.nightshift"),
    ] {
        let mut stack = vec![root];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.filter_map(Result::ok) {
                let path = entry.path();
                if entry.file_type().is_ok_and(|t| t.is_dir()) {
                    if !path.ends_with("worktrees") && !path.ends_with(".git") {
                        stack.push(path);
                    }
                } else if path
                    .file_name()
                    .is_some_and(|n| n == "punch-list.md" || n == "drafting-table.md")
                    || path.parent().is_some_and(|p| p.ends_with("plans"))
                {
                    files.push(path);
                }
            }
        }
    }
    files.sort();
    files
}

#[test]
fn check_items_matches_the_shell_runtime() {
    let site = Fixture::new("check");
    site.file("state-version", "3\n");
    site.file("staging/drafting-table.md", EDGE);
    let dir = site.project.to_string_lossy().into_owned();
    compare("check-items", &site, None, &["--project", &dir]);
    compare(
        "check-items",
        &site,
        None,
        &["--project", &dir, "--file", "/no/such/file.md"],
    );
    compare("check-items", &site, None, &[]);
    compare("check-items", &site, None, &["--bogus"]);
    for file in corpus() {
        let file = file.to_string_lossy().into_owned();
        compare(
            "check-items",
            &site,
            None,
            &["--project", &dir, "--file", &file],
        );
    }
}
