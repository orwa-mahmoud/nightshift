//! `ns scaffold` writes and keeps the same files as the shell: what every shift uses, the files
//! written on request, a first run claimed for a workspace with none, and every refusal.

use crate::support::{compare_writes, project_args, Fixture};

fn one_run(f: &Fixture) {
    f.file("state-version", "4\n");
    f.file("shifts/night/.shift-id", "unknown\n");
}

#[test]
fn scaffold_matches_the_shell() {
    compare_writes("scaffold", "sc-fresh", one_run, project_args(&[]));
    compare_writes(
        "scaffold",
        "sc-kept",
        |f| {
            one_run(f);
            f.file("shifts/night/punch-list.md", "mine\n");
            f.file("shifts/night/inbox/snag-log.md", "mine too\n");
        },
        project_args(&[]),
    );
    compare_writes(
        "scaffold",
        "sc-request",
        one_run,
        project_args(&["work-orders", "product", "plan-record", "shared"]),
    );
    compare_writes(
        "scaffold",
        "sc-first-run",
        |f| f.file("state-version", "4\n"),
        project_args(&[]),
    );
    compare_writes(
        "scaffold",
        "sc-no-state",
        |f| std::fs::remove_dir_all(f.project.join(".nightshift")).expect("the state goes"),
        project_args(&[]),
    );
    compare_writes(
        "scaffold",
        "sc-several",
        |f| {
            one_run(f);
            f.file("shifts/day/.shift-id", "unknown\n");
        },
        project_args(&[]),
    );
    compare_writes(
        "scaffold",
        "sc-legacy",
        |f| f.file("state-version", "2\n"),
        project_args(&[]),
    );
    for (name, flags) in [
        ("sc-list", &["--list"][..]),
        ("sc-help", &["--help"][..]),
        ("sc-bogus", &["--bogus"][..]),
        ("sc-unknown", &["receipts"][..]),
        ("sc-no-value", &["--project"][..]),
    ] {
        let flags: &'static [&'static str] = flags;
        compare_writes("scaffold", name, one_run, move |p| {
            if flags == ["--project"] {
                return vec!["--project".to_owned()];
            }
            let mut v = vec!["--project".to_owned(), p.display().to_string()];
            v.extend(flags.iter().map(|s| (*s).to_owned()));
            v
        });
    }
    compare_writes("scaffold", "sc-missing", one_run, |p| {
        vec!["--project".into(), p.join("gone").display().to_string()]
    });
}
