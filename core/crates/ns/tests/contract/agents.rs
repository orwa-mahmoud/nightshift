//! `ns agents` answers and writes as the shell does: the project defaults, setting a role's host,
//! model and effort (and each refusal), and an item's Builder, Review and Fallback lines read and
//! set in a run's punch list or a plan.

use std::path::Path;

use crate::support::{compare_writes, Fixture};

fn rules() -> String {
    let template = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../plugins/nightshift/config/nightshift-rules-template.json");
    std::fs::read_to_string(template).expect("the rules template reads")
}

const LIST: &str = "# Punch List — night\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n  - Worker: claude\n  - Done when: it works.\n- [ ] **2. Two.** <!-- id: bb22 -->\n";

fn site(f: &Fixture) {
    f.file("state-version", "4\n");
    f.file("rules.json", &rules());
    f.file("shifts/night/punch-list.md", LIST);
    f.file("plans/later/punch-list.md", LIST);
}

fn args(project: &Path, rest: &[&str]) -> Vec<String> {
    let mut a = vec!["--project".to_owned(), project.display().to_string()];
    a.extend(rest.iter().map(|s| (*s).to_owned()));
    a
}

#[test]
fn project_defaults_read_and_set_as_the_shell_does() {
    let cases: [(&str, &[&str]); 9] = [
        ("roles", &[]),
        (
            "set-builder",
            &[
                "--role", "builder", "--host", "cursor", "--model", "grok", "--effort", "xhigh",
            ],
        ),
        ("clear-model", &["--role", "coordinator", "--model", ""]),
        ("effort-alone", &["--role", "reviewer", "--effort", "high"]),
        ("unknown-host", &["--role", "builder", "--host", "vim"]),
        ("bad-model", &["--role", "builder", "--model", "-x"]),
        ("bad-role", &["--role", "boss", "--host", "claude"]),
        ("nothing-named", &["--role", "builder"]),
        ("unknown-flag", &["--colour", "red"]),
    ];
    for (name, rest) in cases {
        compare_writes("agents", &format!("agents-{name}"), site, |p| args(p, rest));
    }
}

#[test]
fn a_default_is_not_changed_while_a_shift_is_armed() {
    compare_writes(
        "agents",
        "agents-armed",
        |f| {
            site(f);
            f.file("shifts/night/runtime/.shift-armed", "");
        },
        |p| args(p, &["--role", "builder", "--host", "codex"]),
    );
}

#[test]
fn an_items_lines_read_and_set_as_the_shell_does() {
    let cases: [(&str, &[&str]); 11] = [
        ("read", &["--shift", "night", "--item", "aa11"]),
        ("read-plan", &["--plan", "later", "--item", "bb22"]),
        (
            "set-all",
            &[
                "--shift",
                "night",
                "--item",
                "bb22",
                "--builder",
                "cursor model grok effort xhigh",
                "--review",
                "none",
                "--fallback",
                "cursor model a then claude",
            ],
        ),
        (
            "replace-remove",
            &[
                "--shift",
                "night",
                "--item",
                "aa11",
                "--builder",
                "",
                "--review",
                "codex model gpt",
            ],
        ),
        (
            "set-plan",
            &["--plan", "later", "--item", "aa11", "--builder", "codex"],
        ),
        (
            "bad-builder",
            &["--shift", "night", "--item", "aa11", "--builder", "none"],
        ),
        (
            "bad-fallback",
            &[
                "--shift",
                "night",
                "--item",
                "aa11",
                "--fallback",
                "claude effort high",
            ],
        ),
        ("no-item", &["--shift", "night", "--item", "zz99"]),
        ("bad-id", &["--shift", "night", "--item", "AA-1"]),
        ("no-run", &["--shift", "day", "--item", "aa11"]),
        (
            "both",
            &["--shift", "night", "--plan", "later", "--item", "aa11"],
        ),
    ];
    for (name, rest) in cases {
        compare_writes("agents", &format!("agents-item-{name}"), site, |p| {
            args(p, rest)
        });
    }
}
