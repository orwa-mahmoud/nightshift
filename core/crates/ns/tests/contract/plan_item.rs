//! `ns plan-item` moves and copies an item between plans as `runtime/plan-item.sh` does: into an
//! existing plan, into a plan it starts, a copy under a fresh id, a move that already reached the
//! target, and each refusal (a ticked item, an item not there, a live run's punch list, the same
//! plan, a target that already holds a different item of that id).

use std::path::Path;
use std::process::Command;

use regex::Regex;

use crate::support::{compare_writes_as, plugin_root, read_record, run, Fixture};

const PLAN: &str = "# Punch List — Later\n\n## Shift contract\n\nBe careful.\n\n## Items\n\n- [x] **1. Done.** <!-- id: aa11 -->\n  - a note\n\n- [ ] **2. Open one.** <!-- id: bb22 -->\n  - Done when: it works.\n- [ ] **3. Open two.** <!-- id: cc33 -->\n\n## Notes\n\nAfter the items.\n";

const OTHER: &str = "# Punch List — Other\n\n## Items\n\n- [ ] **1. Theirs.** <!-- id: dd44 -->\n";

fn plugin() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift");
    std::env::set_var(
        "NIGHTSHIFT_PLUGIN_ROOT",
        nightshift_application::system::fs::resolved(root).expect("the plugin resolves"),
    );
}

fn site(f: &Fixture) {
    f.file("state-version", "5\n");
    f.file("plans/later/punch-list.md", PLAN);
    f.file("plans/other/punch-list.md", OTHER);
    f.file(
        "shifts/busy/punch-list.md",
        "# Punch List — Busy\n\n## Items\n\n- [ ] **1. A.** <!-- id: ee55 -->\n",
    );
    f.file("shifts/busy/runtime/.shift-armed", "");
}

/// A copy's id is drawn at random; the two runs each draw their own.
fn normal(t: &str) -> String {
    let t = Regex::new(r"copied cc33 [a-z0-9]+")
        .expect("compiles")
        .replace_all(t, "copied cc33 <id>");
    let t = crate::support::item_files_read_as_one(&t);
    // The copy's own file: `other`'s second item.
    Regex::new(r"(?s)^(# 3\. Open two\..*\[← [^\n]*theirs-<id>\.md\).*<!-- id: )[a-z0-9]+")
        .expect("compiles")
        .replace_all(&t, "$1<id>")
        .into_owned()
}

/// A case: its name, the verb's arguments after `--project`, and a file to write over the
/// fixture's first.
type Case<'a> = (&'a str, &'a [&'a str], Option<(&'a str, &'a str)>);

#[test]
fn items_move_and_copy_as_the_shell_moves_them() {
    plugin();
    let cases: [Case<'_>; 11] = [
        ("move", &["bb22", "--from", "later", "--to", "other"], None),
        (
            "move-new",
            &["bb22", "--from", "later", "--to", "Next week"],
            None,
        ),
        (
            "copy",
            &["cc33", "--from", "later", "--to", "other", "--copy"],
            None,
        ),
        (
            "finish-move",
            &["dd44", "--from", "other", "--to", "later"],
            Some((
                "plans/later/punch-list.md",
                "# Punch List — Later\n\n## Items\n\n- [ ] **1. Theirs.** <!-- id: dd44 -->\n",
            )),
        ),
        (
            "clash",
            &["dd44", "--from", "other", "--to", "later"],
            Some((
                "plans/later/punch-list.md",
                "# Punch List — Later\n\n## Items\n\n- [ ] **9. Mine.** <!-- id: dd44 -->\n",
            )),
        ),
        (
            "ticked",
            &["aa11", "--from", "later", "--to", "other"],
            None,
        ),
        (
            "no-item",
            &["zz99", "--from", "later", "--to", "other"],
            None,
        ),
        (
            "no-plan",
            &["bb22", "--from", "gone", "--to", "other"],
            None,
        ),
        (
            "live-run",
            &["bb22", "--from", "later", "--to", "Busy"],
            None,
        ),
        (
            "same-plan",
            &["bb22", "--from", "later", "--to", "Later"],
            None,
        ),
        (
            "bad-id",
            &["BB-2", "--from", "later", "--to", "other"],
            None,
        ),
    ];
    for (name, rest, extra) in cases {
        compare_writes_as(
            "plan-item",
            &format!("plan-item-{name}"),
            |f| {
                site(f);
                if let Some((rel, text)) = extra {
                    f.file(rel, text);
                }
            },
            |p| {
                let mut a = vec!["--project".to_owned(), p.display().to_string()];
                a.extend(rest.iter().map(|s| (*s).to_owned()));
                a
            },
            &normal,
        );
    }
}

#[test]
fn shows_keeps_handwritten_evidence_when_a_kind_is_added_or_taken_out() {
    plugin();
    let f = Fixture::new("plan-item-shows");
    f.file("state-version", "5\n");
    f.file(
        "plans/later/punch-list.md",
        "# Punch List — Later\n\n## Items\n\n- [ ] **1. Lamp.** <!-- id: aa11 -->\n  - Evidence: see  the  lamp\n",
    );
    let project = f.project.display().to_string();
    let list =
        || read_record(f.project.join(".nightshift/plans/later/punch-list.md")).expect("the list");
    let change = |shows: &str| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
        command
            .args([
                "plan-item",
                "--project",
                &project,
                "aa11",
                "--plan",
                "later",
                "--shows",
                shows,
            ])
            .env("NIGHTSHIFT_PLUGIN_ROOT", plugin_root());
        run(command, &f, None)
    };
    let before = list();
    let (_, err, code) = change(r#"{"kinds":[],"words":"see  the  lamp"}"#);
    assert_eq!(code, 0, "{err}");
    assert_eq!(list(), before);
    let (_, err, code) = change(
        r#"{"kinds":["product/ui/screenshots","product/ui/visual-change"],"words":"see  the  lamp"}"#,
    );
    assert_eq!(code, 0, "{err}");
    assert!(
        list()
            .contains("see  the  lamp kind: product/ui/screenshots kind: product/ui/visual-change"),
        "{}",
        list()
    );
    let (_, err, code) =
        change(r#"{"kinds":["product/ui/visual-change"],"words":"see  the  lamp"}"#);
    assert_eq!(code, 0, "{err}");
    assert!(
        list().contains("see  the  lamp kind: product/ui/visual-change"),
        "{}",
        list()
    );
    f.file(
        "plans/later/punch-list.md",
        "# Punch List — Later\n\n## Items\n\n- [ ] **1. Lamp.** <!-- id: aa11 -->\n  - Evidence: see  the  lamp kind: product/ui/screenshots\n",
    );
    let beside = list();
    let (_, err, code) = change(r#"{"kinds":["product/ui/screenshots"],"words":"see  the  lamp"}"#);
    assert_eq!(code, 0, "{err}");
    assert_eq!(list(), beside);
}
