//! `ns plan-new` answers and writes as `runtime/plan-new.sh` does: a plan from the template, the
//! same plan kept, a plan cut from a run's open items, an armed run, an unknown run, a layout with
//! no plan files, and the usage errors.

use std::path::Path;

use crate::support::{compare, compare_writes, native, profile_of_missing_entries, Fixture};

const LIST: &str = "# Punch List — Night work\n\n## Shift contract\n\nBe careful.\n\n## Items\n\n- [x] **1. Done.** <!-- id: aa11 -->\n  - a note\n\n- [ ] **2. Open one.** <!-- id: bb22 -->\n  - [link](x.md)\n- [-] **3. Stopped.** <!-- id: cc33 -->\n- [ ] **4. Open two.** <!-- id: dd44 -->\n\n## Notes\n\nAfter the items.\n";

fn plugin() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift");
    std::env::set_var(
        "NIGHTSHIFT_PLUGIN_ROOT",
        nightshift_application::system::fs::resolved(root).expect("the plugin resolves"),
    );
}

fn runs(f: &Fixture) {
    f.file("state-version", "5\n");
    f.file("shifts/night/punch-list.md", LIST);
    f.file(
        "shifts/busy/punch-list.md",
        "# Punch List — Busy\n\n## Items\n\n- [ ] **1. A.** <!-- id: ee55 -->\n",
    );
    f.file("shifts/busy/runtime/.shift-armed", "");
}

#[test]
fn plans_are_started_as_the_shell_starts_them() {
    plugin();
    let project = |p: &Path| p.display().to_string();
    compare_writes("plan-new", "plan-name", runs, |p| {
        vec![
            "--project".into(),
            project(p),
            "--name".into(),
            "Later work: part 2".into(),
        ]
    });
    compare_writes("plan-new", "plan-run", runs, |p| {
        vec![
            "--project".into(),
            project(p),
            "--from-shift".into(),
            "night".into(),
        ]
    });
    compare_writes(
        "plan-new",
        "plan-kept",
        |f| {
            runs(f);
            f.file(
                "plans/night-work/punch-list.md",
                "# Punch List — Night work\n\nmine\n",
            );
        },
        |p| {
            vec![
                "--project".into(),
                project(p),
                "--from-shift".into(),
                "night".into(),
            ]
        },
    );
    for run in ["busy", "nosuch"] {
        compare_writes("plan-new", &format!("plan-{run}"), runs, |p| {
            vec![
                "--project".into(),
                project(p),
                "--from-shift".into(),
                run.into(),
            ]
        });
    }
    compare_writes(
        "plan-new",
        "plan-old-layout",
        |f| f.file("punch-list.md", LIST),
        |p| vec!["--project".into(), project(p), "--name".into(), "X".into()],
    );
    compare_writes(
        "plan-new",
        "plan-v2",
        |f| {
            f.file("state-version", "2\n");
            f.file("punch-list.md", LIST);
        },
        |p| {
            vec![
                "--project".into(),
                project(p),
                "--from-shift".into(),
                "night".into(),
            ]
        },
    );
}

#[test]
fn bad_calls_are_refused_as_the_shell_refuses_them() {
    plugin();
    let f = Fixture::new("plan-refused");
    runs(&f);
    let p = f.project.display().to_string();
    for args in [
        vec![],
        vec!["--project"],
        vec!["--project", &p],
        vec!["--project", &p, "--name", "a", "--from-shift", "night"],
        vec!["--project", &p, "--from-shift", " "],
        vec!["--project", &p, "--name", "!!!"],
        vec!["--bogus"],
        vec!["--help"],
    ] {
        compare("plan-new", &f, None, &args);
    }
}

#[test]
fn a_plan_starts_from_the_recommended_entries_when_the_profile_names_ones_no_catalog_holds() {
    let f = Fixture::new("plan-profile-gone");
    f.file("state-version", "5\n");
    profile_of_missing_entries(&f);
    // Before the shipped ones by name, so the first of the list is not the recommended one.
    for (catalog, text) in [
        ("plan-items", "# An early item\n\n- [ ] **1. A.**\n"),
        ("plan-contracts", "# An early contract\n\nNo care.\n"),
    ] {
        f.file(&format!("catalogs/{catalog}/an-early-one.md"), text);
    }
    let project = f.project.display().to_string();
    let (_, said, code) = native(&f, "plan-new", &["--project", &project, "--name", "Later"]);
    assert_eq!(code, 0, "{said}");
    for (key, catalog) in [
        ("gone-contract", "plan-contracts"),
        ("gone-item", "plan-items"),
    ] {
        let line = format!("the profile names {key}, which the {catalog} catalog does not offer, so recommended is used");
        assert_eq!(said.matches(&line).count(), 1, "{said}");
    }
    let rules = std::fs::read_to_string(f.project.join(".nightshift/plans/later/rules.json"))
        .expect("the plan keeps what it took");
    assert!(
        rules.contains("\"itemTemplate\": \"recommended\""),
        "{rules}"
    );
}

/// The skills chosen for a shift are on the plan from its first file, so nobody has to add them
/// before Start.
#[test]
fn a_new_plan_gives_its_coordinator_the_skills_it_is_asked_for() {
    let f = Fixture::new("plan-skills");
    f.file("state-version", "5\n");
    let project = f.project.display().to_string();
    let asked = "with \"house/tidy names\" with house/charts";
    let new = |name, skills| {
        native(
            &f,
            "plan-new",
            &["--project", &project, "--name", name, "--skills", skills],
        )
    };
    let (_, said, code) = new("Lamp", asked);
    assert_eq!(code, 0, "{said}");
    let plan = std::fs::read_to_string(f.project.join(".nightshift/plans/lamp/contract.md"))
        .expect("the plan is written");
    assert_eq!(
        plan.matches(&format!("- Main: {asked}\n")).count(),
        1,
        "{plan}"
    );
    let (_, _, code) = new("Other", "claude model opus");
    assert_eq!(code, 1);
    assert!(!f.project.join(".nightshift/plans/other").exists());
}

/// A profile's skills land with no `--skills`, and `--skills` adds on top of them.
#[test]
fn a_new_plan_takes_the_skills_of_its_profile_and_then_the_ones_it_is_asked_for() {
    plugin();
    let f = Fixture::new("plan-profile-skills");
    f.file("state-version", "5\n");
    f.file(
        "catalogs/profiles/tools.md",
        "# Tools\n\nSkills: with personal/charts\n",
    );
    let project = f.project.display().to_string();
    let (_, said, code) = native(
        &f,
        "plan-new",
        &[
            "--project",
            &project,
            "--name",
            "Chart",
            "--profile",
            "tools",
        ],
    );
    assert_eq!(code, 0, "{said}");
    let plan = std::fs::read_to_string(f.project.join(".nightshift/plans/chart/contract.md"))
        .expect("the plan is written");
    assert_eq!(
        plan.matches("- Main: with personal/charts\n").count(),
        1,
        "{plan}"
    );
    let (_, said, code) = native(
        &f,
        "plan-new",
        &[
            "--project",
            &project,
            "--name",
            "Both",
            "--profile",
            "tools",
            "--skills",
            "with house/tidy",
        ],
    );
    assert_eq!(code, 0, "{said}");
    let plan = std::fs::read_to_string(f.project.join(".nightshift/plans/both/contract.md"))
        .expect("the plan is written");
    assert_eq!(
        plan.matches("- Main: with personal/charts with house/tidy\n")
            .count(),
        1,
        "{plan}"
    );
}
