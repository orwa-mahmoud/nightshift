//! A plan and a shift are found by the title a person gave them, in any script, and never taken for
//! another of a similar name.

use crate::reading::git;
use crate::support::{git_identity, native, Fixture};

const PLAN: &str = "# Punch List — Night Work\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n";

/// A project in Git that keeps its records private.
fn project(name: &str) -> Fixture {
    git_identity();
    let f = Fixture::new(name);
    f.file("state-version", "5\n");
    crate::support::write_record(f.project.join(".gitignore"), ".nightshift/\n.home/\n")
        .expect("an ignore");
    for args in [
        &["init", "-q", "-b", "main"][..],
        &["add", ".gitignore"],
        &["commit", "-q", "-m", "start"],
    ] {
        git(&f.project, args);
    }
    f
}

/// What Start says of the plan or the shift `name`, and its exit code.
fn start(f: &Fixture, by: &str, name: &str) -> (String, i32) {
    let (out, err, code) = native(f, "start-shift", &[by, name, "--host", "claude"]);
    (out + &err, code)
}

#[test]
fn a_shift_goes_on_under_a_title_of_any_script() {
    let f = project("titles-script");
    let title = "Исправить вход";
    let list = PLAN.replace("Night Work", title);
    f.file("plans/waiting/punch-list.md", &list);
    // One an earlier release named by its date, for it could name no folder after the title.
    f.file(
        "shifts/2026-11-18/punch-list.md",
        &list.replace(title, "登录"),
    );
    let (said, code) = start(&f, "--plan", title);
    assert_eq!(code, 0, "{said}");
    for shift in ["исправить-вход", "2026-11-18"] {
        let (said, code) = start(&f, "--shift", shift);
        assert_eq!(code, 0, "{shift}: {said}");
    }
}

#[test]
fn a_plan_is_started_by_its_own_name_and_never_in_place_of_another() {
    let f = project("titles-named");
    let list = |title: &str| PLAN.replace("Night Work", title);
    for (folder, title) in [("c", "C#"), ("c-2", "C++"), ("old", "Old")] {
        f.file(&format!("plans/{folder}/punch-list.md"), &list(title));
    }
    let starts = |by: &str, name: &str, shift: &str| {
        let (said, code) = start(&f, by, name);
        assert_eq!(code, 0, "{name}: {said}");
        assert!(
            said.contains(&format!("ok shift {shift}\n")),
            "{name}: {said}"
        );
    };
    // The second Start of a plan goes on with its shift, by its folder and by its title.
    for name in ["c", "c", "C#"] {
        starts("--plan", name, "c");
    }
    assert!(f.project.join(".nightshift/plans/c-2").is_dir());
    for name in ["c-2", "c-2", "C++"] {
        starts("--plan", name, "c-shift-2");
    }
    starts("--plan", "c", "c");
    // What named a plan by the folder it had, as a schedule does, still starts it.
    let (out, err, code) = native(&f, "plan", &["rename", "old", "--to", "Café"]);
    assert_eq!(code, 0, "{out}{err}");
    starts("--plan", "old", "café");
    starts("--shift", "cafe\u{301}", "café");
}
