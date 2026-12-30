//! What a profile changes is what it holds: the settings in force, a new plan and the guard follow
//! the parts its person picked, and everything else stays as the project has it.

use std::collections::BTreeMap;

use crate::support::{native, native_hook, Fixture, HookCall};

/// The project's own rules: a tag is kept from the agent, checks run on every item.
const RULES: &str = r#"{"forbiddenCommands":"git tag","shift":{"verificationProfile":"strict"},"elevation":{"containers":{"policy":"deny"}}}"#;

fn project(name: &str) -> Fixture {
    let f = Fixture::new(name);
    f.file("state-version", "5\n");
    f.file("rules.json", RULES);
    f
}

/// Run `ns verb --project <its folder> rest`, which must do it, and return what it printed.
fn ran(f: &Fixture, verb: &str, rest: &[&str]) -> String {
    let folder = f.project.display().to_string();
    let args = [&["--project", folder.as_str()], rest].concat();
    let (out, err, code) = native(f, verb, &args);
    assert_eq!(code, 0, "ns {verb} {rest:?}: {out}{err}");
    out
}

/// The shift armed, with Claude Code's conversation `s1` at work on it.
fn at_work(f: &Fixture, shift: &str) {
    f.file(&format!("shifts/{shift}/runtime/.shift-armed"), "");
    f.file(
        &format!("shifts/{shift}/runtime/.shift-session"),
        "s1\n\n\n\nclaude\n",
    );
}

/// The shift's conversation has clocked out: nobody works on it any more.
fn off_work(f: &Fixture, shift: &str) {
    for marker in [".shift-armed", ".shift-session"] {
        std::fs::remove_file(
            f.project
                .join(format!(".nightshift/shifts/{shift}/runtime/{marker}")),
        )
        .expect("the marker goes");
    }
}

/// Every setting in force, by its name.
fn settings(f: &Fixture) -> BTreeMap<String, String> {
    ran(f, "shift-policy", &["resolve", "--table"])
        .lines()
        .filter_map(|l| {
            let (name, value) = l.split_once('=')?;
            let value = value.rsplit_once(" (").map_or(value, |(value, _)| value);
            Some((name.to_owned(), value.to_owned()))
        })
        .collect()
}

/// The settings `after` has otherwise than `before`, with the value each has now.
fn changed(
    before: &BTreeMap<String, String>,
    after: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    after
        .iter()
        .filter(|(name, value)| before.get(*name) != Some(value))
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect()
}

fn choose(f: &Fixture, profile: &str) {
    ran(
        f,
        "set-rule",
        &["plan.profile", profile, "--scope", "project"],
    );
}

fn new_plan(f: &Fixture, name: &str, rest: &[&str]) -> String {
    ran(f, "plan-new", &[&["--name", name], rest].concat());
    let list = f.project.join(format!(
        ".nightshift/plans/{}/punch-list.md",
        name.to_lowercase()
    ));
    crate::support::read_record(list).expect("the plan's list")
}

#[test]
fn a_profile_with_a_receipt_and_checks_changes_those_two_and_nothing_else() {
    let f = project("profile-two-parts");
    let (before, plain) = (settings(&f), new_plan(&f, "Before", &[]));
    f.file(
        "catalogs/profiles/careful.md",
        "# Careful\n\nReceipt: item\nChecks: languages/rust\n",
    );
    choose(&f, "careful");
    assert_eq!(
        changed(&before, &settings(&f)),
        BTreeMap::new(),
        "no setting of the project moved"
    );
    let with_checks = new_plan(&f, "After", &[]);
    let differ: Vec<(&str, &str)> = plain
        .lines()
        .zip(with_checks.lines())
        .filter(|(a, b)| a != b)
        .collect();
    assert!(
        differ
            .iter()
            .any(|(was, is)| was.contains("None configured") && is.contains("cargo")),
        "the plan takes the checks: {differ:?}"
    );
    assert_eq!(differ.len(), 2, "its title and its checks: {differ:?}");
    assert_eq!(plain.lines().count(), with_checks.lines().count());
}

#[test]
fn each_shipped_profile_does_what_its_name_says() {
    let kept = |all: &BTreeMap<String, String>, rule: &str| {
        all.get(rule)
            .cloned()
            .unwrap_or_else(|| panic!("{rule} in {all:?}"))
    };
    for (key, sets) in [
        ("recommended", &[][..]),
        ("no-checks", &["shift.verificationProfile"][..]),
        ("checks-at-the-end", &["shift.verificationProfile"][..]),
        ("checks-on-every-item", &[][..]),
        ("no-push", &["forbiddenCommands"][..]),
        ("own-branch-only", &["forbiddenCommands"][..]),
        (
            "no-secrets-in-commits",
            &["neverCommitPatterns", "protectedDirs"][..],
        ),
    ] {
        let f = project(&format!("profile-{key}"));
        let before = settings(&f);
        choose(&f, key);
        let after = settings(&f);
        let moved: Vec<String> = changed(&before, &after).into_keys().collect();
        assert_eq!(moved, sets, "{key} changes what it names and nothing else");
        let checks = kept(&after, "shift.verificationProfile");
        let wants = match key {
            "no-checks" => "fast",
            "checks-at-the-end" => "balanced",
            _ => "strict",
        };
        assert_eq!(checks, wants, "{key}");
        assert!(
            kept(&after, "forbiddenCommands").contains("git tag"),
            "{key}"
        );
    }
}

/// What the guard answers a session at work to `command`; empty when it lets it run.
fn guard(f: &Fixture, command: &str) -> String {
    let payload = serde_json::json!({
        "session_id": "s1", "tool_name": "Bash", "tool_input": {"command": command}, "cwd": f.project,
    })
    .to_string();
    native_hook(
        f,
        &HookCall {
            host: "claude",
            hook: "hardhat",
            payload: &payload,
            env: &|p| vec![("CLAUDE_PROJECT_DIR".into(), p.display().to_string())],
        },
    )
    .0
}

#[test]
fn what_a_profile_keeps_from_the_agent_joins_what_the_project_keeps() {
    let f = project("profile-guards");
    f.file(
        "shifts/night/rules.json",
        r#"{"plan":{"profile":"own-branch-only"}}"#,
    );
    f.file(
        "shifts/night/punch-list.md",
        "# Punch List — night\n\n## Items\n\n- [ ] **1. Open one.** <!-- id: aa11 -->\n",
    );
    f.file("shifts/night/runtime/.shift-armed", "");
    f.file("shifts/night/runtime/.shift-session", "s1\n\n\n\nclaude\n");
    for (command, refused) in [
        ("git tag v1", true),
        ("git push origin work", true),
        ("git merge main", true),
        ("git switch main", true),
        ("git switch work", false),
        ("git status", false),
    ] {
        let said = guard(&f, command);
        assert_eq!(!said.is_empty(), refused, "{command}: {said}");
    }
}

#[test]
fn a_profile_whose_pattern_the_guard_cannot_read_is_not_saved() {
    let f = project("profile-bad-pattern");
    let text = f.project.join("bad.md");
    crate::support::write_record(&text, "# Bad\n\nCommands it may not run: `git (push`\n")
        .expect("written");
    let folder = f.project.display().to_string();
    let file = text.display().to_string();
    let (out, err, code) = native(
        &f,
        "catalog",
        &[
            "save",
            "--project",
            &folder,
            "--catalog",
            "profiles",
            "--key",
            "bad",
            "--from",
            &file,
        ],
    );
    assert_ne!(code, 0, "{out}{err}");
    assert!(
        err.contains("Commands it may not run is not a valid"),
        "it names the line: {err}"
    );
    assert!(
        !f.project
            .join(".nightshift/catalogs/profiles/bad.md")
            .exists(),
        "{out}{err}"
    );
}

#[test]
fn a_waiting_plan_takes_the_checks_of_the_profile_it_is_given_and_keeps_its_own() {
    let f = project("profile-waiting");
    f.file(
        "catalogs/profiles/careful.md",
        "# Careful\n\nChecks: languages/rust\n",
    );
    new_plan(&f, "Bare", &[]);
    let own = new_plan(&f, "Own", &[]).replace("_None configured._", "- `make check`");
    f.file("plans/own/punch-list.md", &own);
    for (name, wants) in [("bare", "cargo"), ("own", "- `make check`")] {
        ran(
            &f,
            "plan-settings",
            &["--plan", name, "--profile", "careful"],
        );
        let list = crate::support::read_record(
            f.project
                .join(format!(".nightshift/plans/{name}/punch-list.md")),
        )
        .expect("the plan's list");
        assert!(list.contains(wants), "{name}: {list}");
        assert_eq!(list.contains("cargo"), name == "bare", "{name}: {list}");
    }
}

/// Start `plan` here and return the line that says what its shift may do.
fn started(f: &Fixture, plan: &str) -> String {
    let said = ran(
        f,
        "start-shift",
        &["--plan", plan, "--host", "claude", "--no-offer"],
    );
    let lines: Vec<&str> = said
        .lines()
        .filter(|l| l.starts_with("ok may-do "))
        .collect();
    assert_eq!(lines.len(), 1, "once: {said}");
    lines[0].to_owned()
}

#[test]
fn a_start_says_what_the_shift_may_do_and_who_says_so_and_the_shift_runs_that_way() {
    let denied = "not allowed: containers (the project)";
    for (chosen, project_profile, wants, runs) in [
        (None, None, denied, false),
        (Some("recommended"), None, denied, false),
        (Some("night"), None, "containers (the profile Night)", true),
        (
            Some("no-push"),
            Some("night"),
            "containers (the profile Night)",
            true,
        ),
    ] {
        let name = format!(
            "may-do-{}-{}",
            chosen.unwrap_or("none"),
            project_profile.is_some()
        );
        let f = project(&name);
        f.file(
            "catalogs/profiles/night.md",
            "# Night — unattended nights\n\nContainers: allow\n",
        );
        if let Some(key) = project_profile {
            choose(&f, key);
        }
        f.file("runtime/work-mode", "artifact\n");
        let list = new_plan(
            &f,
            "Import",
            &chosen.map_or_else(Vec::new, |key| vec!["--profile", key]),
        );
        let list = list.replace("## Items\n", "## Items\n\n- [ ] **1. Import the file.**\n");
        f.file("plans/import/punch-list.md", &list);
        let line = started(&f, "Import");
        assert!(line.contains(wants), "{name}: {line}");
        assert_eq!(
            line.contains("not allowed: nothing"),
            runs,
            "{name}: {line}"
        );

        let shift = std::fs::read_dir(f.project.join(".nightshift/shifts"))
            .expect("the shifts")
            .filter_map(Result::ok)
            .find(|e| crate::support::has_record(e.path().join("punch-list.md")))
            .expect("the shift")
            .file_name();
        let shift = shift.to_string_lossy();
        f.file(&format!("shifts/{shift}/runtime/.shift-armed"), "");
        f.file(
            &format!("shifts/{shift}/runtime/.shift-session"),
            "s1\n\n\n\nclaude\n",
        );
        let said = guard(&f, "docker run --rm alpine true");
        assert_eq!(said.is_empty(), runs, "{name}: {said}");
    }
}

#[test]
fn a_shift_only_profile_leaves_the_plan_as_it_is_and_an_older_one_still_applies() {
    let f = project("profile-shift-only");
    f.file(
        "catalogs/profiles/night.md",
        "# Night\n\nReceipt: item\nSudo: deny\n",
    );
    let list = new_plan(&f, "Bare", &["--profile", "night"]);
    assert!(
        !list.contains("- Main:"),
        "a shift-only profile writes no skills: {list}"
    );
    assert!(
        !f.project
            .join(".nightshift/plans/bare/discussion.md")
            .exists(),
        "it writes no plan-room answers"
    );
    f.file(
        "catalogs/profiles/careful.md",
        "# Careful\n\nReceipt: item\nChecks: languages/rust\n",
    );
    let with_checks = new_plan(&f, "Older", &["--profile", "careful"]);
    assert!(
        with_checks.contains("cargo"),
        "a profile written before still gives its checks: {with_checks}"
    );
}

#[test]
fn a_profile_with_skills_and_plan_room_answers_puts_them_on_the_plan() {
    let f = project("profile-plan-parts");
    f.file(
        "catalogs/profiles/tools.md",
        "# Tools\n\nSkills: with personal/charts\nBrainstorming: none\nEvidence: lines, check report\nReview: without evidence, codex\n",
    );
    let list = new_plan(&f, "Tools", &["--profile", "tools"]);
    assert!(
        list.contains("- Main: with personal/charts\n"),
        "the profile's skills: {list}"
    );
    assert!(list.contains("Review: codex"), "who reviews: {list}");
    let discussion =
        std::fs::read_to_string(f.project.join(".nightshift/plans/tools/discussion.md"))
            .expect("the discussion");
    assert!(
        discussion.contains("Decided: planning depth — none"),
        "{discussion}"
    );
    assert!(
        discussion.contains("Decided: evidence — lines, check report"),
        "{discussion}"
    );
    assert!(
        discussion.contains("Decided: review — without evidence, codex"),
        "{discussion}"
    );
    let folder = f.project.display().to_string();
    let (room, err, _) = native(&f, "plan-enter", &["--project", &folder]);
    assert!(
        room.contains("open plan: tools · "),
        "a later session picks the discussion up again: {room}{err}"
    );
    let rules = std::fs::read_to_string(f.project.join(".nightshift/plans/tools/rules.json"))
        .expect("the plan's rules");
    assert!(rules.contains("\"check\": \"report\""), "{rules}");
    let asked = new_plan(
        &f,
        "More",
        &[
            "--profile",
            "tools",
            "--skills",
            "with personal/charts with house/tidy",
        ],
    );
    assert!(
        asked.contains("- Main: with personal/charts with house/tidy\n"),
        "asked skills come after the profile's, each once: {asked}"
    );
}

#[test]
fn a_profile_whose_skills_are_not_a_list_is_not_saved() {
    let f = project("profile-bad-skills");
    let text = f.project.join("bad.md");
    crate::support::write_record(&text, "# Bad\n\nSkills: claude model opus\n").expect("written");
    let folder = f.project.display().to_string();
    let file = text.display().to_string();
    let (out, err, code) = native(
        &f,
        "catalog",
        &[
            "save",
            "--project",
            &folder,
            "--catalog",
            "profiles",
            "--key",
            "bad",
            "--from",
            &file,
        ],
    );
    assert_ne!(code, 0, "{out}{err}");
    assert!(
        !f.project
            .join(".nightshift/catalogs/profiles/bad.md")
            .exists(),
        "{out}{err}"
    );
}

fn copy_of(f: &Fixture, rel: &str) -> String {
    std::fs::read_to_string(f.project.join(".nightshift").join(rel)).unwrap_or_default()
}

fn only_folder(dir: &std::path::Path) -> String {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|e| {
            e.expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names.retain(|name| dir.join(name).is_dir());
    assert_eq!(names.len(), 1, "{names:?}");
    names.remove(0)
}

fn with_item(f: &Fixture, plan: &str) {
    let path = format!("plans/{plan}/punch-list.md");
    let list = crate::support::read_record(f.project.join(".nightshift").join(&path))
        .expect("the plan's list");
    if !list.contains("- [ ] **") {
        f.file(
            &path,
            &list.replace("## Items\n", "## Items\n\n- [ ] **1. Do the work.**\n"),
        );
    }
}

const KEPT_PROFILE: &str = "# Kept\n\nReceipt: item\nChecks: languages/rust\nChecks run: after each item\nContainers: deny\nSudo: deny\nSkills: with personal/charts\nBrainstorming: none\nEvidence: lines, check report\nReview: after evidence\nCommands it may not run: `git push`\n";

const KEPT_NOW: &str = "# Kept now\n\nReceipt: careful\nChecks: languages/go\nChecks run: never\nContainers: allow\nSudo: allow\nSkills: with house/tidy\nBrainstorming: research\nEvidence: none\nReview: none\nCommands it may not run: `git tag`\n";

/// A project with the Kept profile in the catalog.
fn kept_catalog(name: &str) -> Fixture {
    let f = project(name);
    f.file("runtime/work-mode", "artifact\n");
    let _ = crate::persons_app::Person::of(&f);
    f.file("catalogs/profiles/kept.md", KEPT_PROFILE);
    f
}

/// A plan made from the Kept profile.
fn kept_plan(name: &str) -> Fixture {
    let f = kept_catalog(name);
    new_plan(&f, "Kept", &["--profile", "kept"]);
    f
}

/// The catalog entry rewritten, then removed, as the copy tests leave it.
fn catalog_changed_then_gone(f: &Fixture) {
    f.file("catalogs/profiles/kept.md", KEPT_NOW);
    std::fs::remove_file(f.project.join(".nightshift/catalogs/profiles/kept.md"))
        .expect("the catalog entry goes");
}

#[test]
fn a_plan_that_named_no_profile_keeps_no_copy() {
    let f = kept_catalog("profile-copy-bare");
    new_plan(&f, "Bare", &[]);
    assert!(
        !f.project.join(".nightshift/plans/bare/profile.md").exists(),
        "a plan that named no profile keeps no copy"
    );
}

#[test]
fn a_plan_keeps_the_copied_profile_when_the_catalog_entry_changes() {
    use nightshift_application::app::plans::{held_profile, permissions};
    use nightshift_application::rules::settings_view::{Choosing, Place};

    let f = kept_plan("profile-copy-changed");
    let copied = copy_of(&f, "plans/kept/profile.md");
    assert!(copied.contains("Containers: deny"), "{copied}");
    assert!(copied.contains("Receipt: item"), "{copied}");

    f.file("catalogs/profiles/kept.md", KEPT_NOW);
    ran(
        &f,
        "set-rule",
        &["forbiddenCommands", "git commit", "--scope", "project"],
    );
    let settings = ran(&f, "plan-settings", &["--plan", "kept"]);
    assert!(settings.contains("Profile: kept"), "{settings}");
    let may = permissions(
        &f.project,
        &Place::Plan("kept".to_owned()),
        Choosing::default(),
    )
    .expect("the plan's permissions");
    assert!(
        may.each
            .iter()
            .any(|p| p.category == "containers" && !p.allowed),
        "the copy still denies containers"
    );
    let held = held_profile(&f.project, "kept").expect("the plan's profile");
    assert_eq!(held["copied"], true);
    assert_eq!(held["key"], "kept");
    assert!(
        held["facts"]
            .as_array()
            .expect("facts")
            .iter()
            .any(|fact| fact["name"] == "containers" && fact["value"] == "deny"),
        "{held}"
    );
}

#[test]
fn a_plan_keeps_the_copied_profile_when_the_catalog_entry_goes() {
    use nightshift_application::app::plans::held_profile;

    let f = kept_plan("profile-copy-gone");
    catalog_changed_then_gone(&f);
    let still = held_profile(&f.project, "kept").expect("the copy after the delete");
    assert_eq!(still["title"], "Kept");
}

#[test]
fn duplicating_a_plan_copies_the_profile_and_a_changed_fact_is_read() {
    use nightshift_application::app::plans::{change_held_profile, permissions};
    use nightshift_application::rules::settings_view::{Choosing, Place};
    use serde_json::json;

    let f = kept_plan("profile-copy-twin");
    catalog_changed_then_gone(&f);
    ran(&f, "plan", &["duplicate", "kept", "--to", "Twin"]);
    assert!(
        copy_of(&f, "plans/twin/profile.md").contains("Containers: deny"),
        "duplicate copies profile.md"
    );
    change_held_profile(
        &f.project,
        "twin",
        &json!({ "facts": [{ "name": "containers", "value": "allow" }] }),
    )
    .expect("the copy changes");
    assert!(
        copy_of(&f, "plans/twin/profile.md").contains("Containers: allow"),
        "changing a fact writes the copy"
    );
    let after = permissions(
        &f.project,
        &Place::Plan("twin".to_owned()),
        Choosing::default(),
    )
    .expect("permissions after the fact");
    assert!(
        after
            .each
            .iter()
            .any(|p| p.category == "containers" && p.allowed),
        "permissions read the changed copy"
    );
}

#[test]
fn a_started_shift_and_its_archive_hold_the_copied_profile() {
    let f = kept_plan("profile-copy-shift");
    catalog_changed_then_gone(&f);
    with_item(&f, "kept");
    let line = started(&f, "kept");
    assert!(line.contains("containers (the profile Kept)"), "{line}");
    let shift = only_folder(&f.project.join(".nightshift/shifts"));
    assert!(
        copy_of(&f, &format!("shifts/{shift}/profile.md")).contains("Containers: deny"),
        "the shift holds the copy"
    );
    ran(&f, "stop-shift", &["--shift", &shift]);
    ran(
        &f,
        "archive-receipts",
        &["--shift", &shift, "--carry-forward"],
    );
    let filed = only_folder(&f.project.join(".nightshift/archive"));
    assert!(
        copy_of(&f, &format!("archive/{filed}/profile.md")).contains("Containers: deny"),
        "the archive holds the copy"
    );
}

#[test]
fn a_new_plan_copies_the_profile_as_the_catalog_now_holds_it() {
    let f = kept_catalog("profile-copy-next");
    f.file(
        "catalogs/profiles/kept.md",
        "# Fresh\n\nContainers: allow\nSudo: allow\n",
    );
    new_plan(&f, "Next", &["--profile", "kept"]);
    let next = copy_of(&f, "plans/next/profile.md");
    assert!(next.contains("Containers: allow"), "{next}");
    assert!(!next.contains("Containers: deny"), "{next}");
}

#[test]
fn a_plan_made_before_keeps_only_the_profile_name() {
    use nightshift_application::app::plans::held_profile;

    let f = kept_catalog("profile-copy-older");
    // The catalog is read in this process, which finds the plugin by this name.
    std::env::set_var("NIGHTSHIFT_PLUGIN_ROOT", crate::support::plugin_root());
    f.file(
        "catalogs/profiles/kept.md",
        "# Fresh\n\nContainers: allow\nSudo: allow\n",
    );
    new_plan(&f, "Older", &[]);
    f.file("plans/older/rules.json", r#"{"plan":{"profile":"kept"}}"#);
    assert!(
        !f.project
            .join(".nightshift/plans/older/profile.md")
            .exists(),
        "a plan made before keeps only the name"
    );
    let older = held_profile(&f.project, "older").expect("the older plan");
    assert_eq!(older["copied"], false);
    with_item(&f, "older");
    started(&f, "older");
}

#[test]
fn choosing_the_profile_again_recopies_it() {
    let f = kept_catalog("profile-copy-again");
    f.file(
        "catalogs/profiles/kept.md",
        "# Fresh\n\nContainers: allow\nSudo: allow\n",
    );
    new_plan(&f, "Again", &["--profile", "kept"]);
    f.file("catalogs/profiles/kept.md", "# Fresh\n\nContainers: deny\n");
    ran(
        &f,
        "plan-settings",
        &["--plan", "again", "--profile", "kept"],
    );
    assert!(
        copy_of(&f, "plans/again/profile.md").contains("Containers: deny"),
        "choosing the profile again recopies it"
    );
}

#[test]
fn a_plan_from_a_shift_carries_the_copied_profile() {
    let f = project("profile-from-shift");
    f.file("runtime/work-mode", "artifact\n");
    f.file("catalogs/profiles/kept.md", "# Kept\n\nContainers: deny\n");
    new_plan(&f, "Source", &["--profile", "kept"]);
    with_item(&f, "source");
    started(&f, "source");
    let shift = only_folder(&f.project.join(".nightshift/shifts"));
    ran(&f, "stop-shift", &["--shift", &shift]);
    ran(&f, "plan-new", &["--from-shift", &shift]);
    let carried: Vec<String> = std::fs::read_dir(f.project.join(".nightshift/plans"))
        .expect("plans")
        .filter_map(|e| {
            let copy = e.ok()?.path().join("profile.md");
            copy.is_file()
                .then(|| std::fs::read_to_string(copy).ok())
                .flatten()
        })
        .collect();
    assert!(
        carried.iter().any(|text| text.contains("Containers: deny")),
        "{carried:?}"
    );
}

/// A plan with no profile, the Shut profile in the catalog, and an item on the plan.
fn start_asks_profile(name: &str) -> Fixture {
    std::env::set_var("NIGHTSHIFT_PLUGIN_ROOT", crate::support::plugin_root());
    let f = Fixture::new(name);
    f.file("state-version", "5\n");
    f.file(
        "rules.json",
        r#"{"forbiddenCommands":"git tag","shift":{"verificationProfile":"strict"},"elevation":{"containers":{"policy":"allow"}}}"#,
    );
    f.file(
        "catalogs/profiles/shut.md",
        "# Shut\n\nChecks run: once, at the end\nContainers: deny\nCommands it may not run: `git push`\n",
    );
    f.file("runtime/work-mode", "artifact\n");
    new_plan(&f, "Bare", &[]);
    with_item(&f, "bare");
    f
}

fn bare_with_own_checks(name: &str) -> Fixture {
    let f = start_asks_profile(name);
    f.file(
        "plans/bare/rules.json",
        r#"{"shift":{"verificationProfile":"fast"}}"#,
    );
    f
}

#[test]
fn starting_without_a_profile_asks_and_a_named_profile_does_not() {
    use nightshift_application::app::plans::start_options;

    let f = start_asks_profile("start-asks-profile");
    let asked = start_options(&f.project, "bare").expect("the start choices");
    assert!(asked.asks_profile, "a plan with no profile asks");
    assert_eq!(asked.profile, None);
    assert!(
        asked.profiles.iter().any(|p| p.key == "shut"),
        "{:?}",
        asked.profiles
    );

    new_plan(&f, "Held", &["--profile", "shut"]);
    let held = start_options(&f.project, "held").expect("the start choices");
    assert!(!held.asks_profile, "a plan with a profile is not asked");
    assert_eq!(held.profile.as_ref().map(|p| p.key.as_str()), Some("shut"));

    new_plan(&f, "Older", &[]);
    f.file("plans/older/rules.json", r#"{"plan":{"profile":"shut"}}"#);
    let older = start_options(&f.project, "older").expect("the older plan");
    assert!(!older.asks_profile, "a name alone counts as a profile");
    assert_eq!(older.profile.as_ref().map(|p| p.key.as_str()), Some("shut"));
}

#[test]
fn a_preview_of_a_chosen_profile_shows_the_settings_and_permissions_it_would_give() {
    use nightshift_application::app::plans::{permissions, settings_as};
    use nightshift_application::rules::settings_view::{Choosing, Place, Source};

    let f = bare_with_own_checks("start-preview-profile");
    let preview = settings_as(
        &f.project,
        &Place::Plan("bare".to_owned()),
        None,
        Choosing {
            profile: Some("shut"),
            settings: None,
        },
    )
    .expect("the preview");
    let row = |name: &str| {
        preview
            .rows
            .iter()
            .find(|r| r.leaf.name == name)
            .unwrap_or_else(|| panic!("{name}"))
    };
    let containers = row("elevation.containers.policy");
    assert_eq!(
        containers.value.as_ref().and_then(|v| v.as_str()),
        Some("deny")
    );
    assert_eq!(containers.source, Source::Profile);
    let checks = row("shift.verificationProfile");
    assert_eq!(checks.value.as_ref().and_then(|v| v.as_str()), Some("fast"));
    assert_eq!(checks.source, Source::Own);
    let kept = row("forbiddenCommands");
    let kept_value = kept.value.as_ref().and_then(|v| v.as_str()).unwrap_or("");
    assert!(kept_value.contains("git tag"), "{kept_value}");
    assert!(kept_value.contains("git push"), "{kept_value}");

    let may = permissions(
        &f.project,
        &Place::Plan("bare".to_owned()),
        Choosing {
            profile: Some("shut"),
            settings: None,
        },
    )
    .expect("what the shift may do");
    assert!(
        may.each
            .iter()
            .any(|p| p.category == "containers" && !p.allowed),
        "containers denied before the start"
    );
}

#[test]
fn a_start_that_names_no_profile_writes_nothing_and_an_unknown_key_is_refused() {
    use nightshift_application::app::shift_actions::{keep_profile_for_start, ProfileAsk};

    crate::support::name_plugin();
    let f = bare_with_own_checks("start-no-profile-writes");
    keep_profile_for_start(&f.project, "bare", &ProfileAsk::None)
        .expect("no profile writes nothing");
    assert!(
        !f.project.join(".nightshift/plans/bare/profile.md").exists(),
        "no profile writes nothing"
    );
    assert!(
        copy_of(&f, "plans/bare/rules.json").contains("fast"),
        "what the owner set on the plan stays"
    );

    let refused = keep_profile_for_start(
        &f.project,
        "bare",
        &ProfileAsk::Key("no-such-profile".to_owned()),
    );
    assert!(refused.is_err(), "an unknown key is refused");
    assert!(
        crate::support::has_record(f.project.join(".nightshift/plans/bare/punch-list.md")),
        "the plan stays"
    );
}

#[test]
fn a_choice_is_copied_before_the_shift() {
    use nightshift_application::app::shift_actions::{keep_profile_for_start, ProfileAsk};

    crate::support::name_plugin();
    let f = bare_with_own_checks("start-choice-copied");
    keep_profile_for_start(&f.project, "bare", &ProfileAsk::Key("shut".to_owned()))
        .expect("the profile is copied");
    assert!(
        copy_of(&f, "plans/bare/profile.md").contains("Containers: deny"),
        "the copy is kept"
    );
    let rules = copy_of(&f, "plans/bare/rules.json");
    assert!(rules.contains("\"profile\": \"shut\""), "{rules}");
    assert!(
        rules.contains("\"verificationProfile\": \"fast\""),
        "what was set by hand stays: {rules}"
    );

    let line = started(&f, "bare");
    assert!(line.contains("containers (the profile Shut)"), "{line}");
    let shift = only_folder(&f.project.join(".nightshift/shifts"));
    assert!(
        copy_of(&f, &format!("shifts/{shift}/profile.md")).contains("Containers: deny"),
        "the shift holds the copy"
    );
}

#[test]
fn a_start_that_names_no_profile_uses_the_project() {
    let f = start_asks_profile("start-plain-project");
    new_plan(&f, "Plain", &[]);
    with_item(&f, "plain");
    let plain = started(&f, "Plain");
    assert!(
        !plain.contains("the profile Shut"),
        "a start that names no profile uses the project's: {plain}"
    );
    assert!(
        plain.contains("containers (the project)"),
        "the project's own permission answers: {plain}"
    );
}

/// Start with no profile takes a copy off the plan; what the owner set on the plan stays.
#[test]
fn starting_with_no_profile_takes_the_copy_off_and_keeps_the_plan_s_own_rules() {
    use nightshift_application::app::shift_actions::{keep_profile_for_start, ProfileAsk};

    crate::support::name_plugin();
    let f = Fixture::new("start-no-profile-copy");
    f.file("state-version", "5\n");
    f.file(
        "rules.json",
        r#"{"shift":{"verificationProfile":"strict"},"elevation":{"containers":{"policy":"allow"}}}"#,
    );
    f.file(
        "catalogs/profiles/shut.md",
        "# Shut\n\nChecks run: once, at the end\nContainers: deny\n",
    );
    f.file("runtime/work-mode", "artifact\n");
    new_plan(&f, "Held", &["--profile", "shut"]);
    with_item(&f, "held");
    f.file(
        "plans/held/rules.json",
        r#"{"plan":{"profile":"shut"},"shift":{"verificationProfile":"fast"}}"#,
    );
    keep_profile_for_start(&f.project, "held", &ProfileAsk::None)
        .expect("no profile takes the copy off");
    assert!(
        !f.project.join(".nightshift/plans/held/profile.md").exists(),
        "the copy is gone"
    );
    let rules = copy_of(&f, "plans/held/rules.json");
    assert!(!rules.contains("\"profile\""), "{rules}");
    assert!(
        rules.contains("\"verificationProfile\": \"fast\""),
        "{rules}"
    );
    let line = started(&f, "held");
    assert!(
        !line.contains("the profile Shut"),
        "no profile is laid over the shift: {line}"
    );
    let shift = only_folder(&f.project.join(".nightshift/shifts"));
    assert!(
        !f.project
            .join(format!(".nightshift/shifts/{shift}/profile.md"))
            .exists(),
        "the shift holds no copy"
    );
    assert!(
        copy_of(&f, &format!("shifts/{shift}/rules.json")).contains("fast"),
        "what the owner set on the plan stays"
    );
}

/// Start of a plan with no profile that takes one puts the profile's skills on the Coordinator.
#[test]
fn starting_with_a_profile_that_holds_a_skill_puts_it_on_the_coordinator() {
    use nightshift_application::app::shift_actions::{keep_profile_for_start, ProfileAsk};

    crate::support::name_plugin();
    let f = Fixture::new("start-profile-skills");
    f.file("state-version", "5\n");
    f.file(
        "catalogs/profiles/tools.md",
        "# Tools\n\nSkills: with personal/charts\n",
    );
    new_plan(&f, "Bare", &[]);
    keep_profile_for_start(&f.project, "bare", &ProfileAsk::Key("tools".to_owned()))
        .expect("the profile is copied");
    let list = crate::support::read_record(f.project.join(".nightshift/plans/bare/punch-list.md"))
        .expect("the plan's list");
    assert!(
        list.contains("- Main: with personal/charts\n"),
        "the profile's skills: {list}"
    );
}

/// A shift made without a plan, as a hunt makes one, takes the skills of the profile it is given
/// before it starts.
#[test]
fn a_shift_given_a_profile_before_it_starts_takes_its_skills() {
    let f = project("shift-profile-skills");
    f.file(
        "catalogs/profiles/tools.md",
        "# Tools\n\nSkills: with personal/charts\n",
    );
    f.file(
        "shifts/hunted/punch-list.md",
        "# Punch List — hunted\n\n## Shift\n\n- Main: with personal/tables\n\n## Items\n\n- [ ] **1. A step.** <!-- id: ab12 -->\n  - Do it.\n",
    );
    ran(
        &f,
        "set-rule",
        &[
            "plan.profile",
            "tools",
            "--scope",
            "shift",
            "--shift",
            "hunted",
        ],
    );
    let list =
        crate::support::read_record(f.project.join(".nightshift/shifts/hunted/punch-list.md"))
            .expect("the shift's list");
    assert!(
        list.contains("- Main: with personal/tables with personal/charts\n"),
        "the profile's skills beside its own: {list}"
    );
}

/// A skill the plan switched off by hand stays off when Start takes a profile that holds it.
#[test]
fn starting_with_a_profile_leaves_a_skill_switched_off_by_hand_off() {
    use nightshift_application::app::shift_actions::{keep_profile_for_start, ProfileAsk};

    crate::support::name_plugin();
    let f = Fixture::new("start-profile-skill-off");
    f.file("state-version", "5\n");
    f.file(
        "catalogs/profiles/tools.md",
        "# Tools\n\nSkills: with personal/charts\n",
    );
    new_plan(&f, "Bare", &[]);
    let list = crate::support::read_record(f.project.join(".nightshift/plans/bare/punch-list.md"))
        .expect("the plan's list");
    f.file(
        "plans/bare/punch-list.md",
        &list.replace(
            "## Items\n",
            "## Shift\n\n- Main: without personal/charts\n\n## Items\n",
        ),
    );
    keep_profile_for_start(&f.project, "bare", &ProfileAsk::Key("tools".to_owned()))
        .expect("the profile is copied");
    let list = crate::support::read_record(f.project.join(".nightshift/plans/bare/punch-list.md"))
        .expect("the plan's list");
    assert!(
        list.contains("- Main: without personal/charts\n"),
        "switched off by hand stays off: {list}"
    );
    assert!(
        !list.contains("with personal/charts"),
        "the profile does not switch it back on: {list}"
    );
}

fn setting_of(
    project: &std::path::Path,
    place: &nightshift_application::rules::settings_view::Place,
    name: &str,
) -> nightshift_application::rules::settings_view::Row {
    use nightshift_application::project::site::Site;
    use nightshift_application::rules::settings_view::{view, Choosing};
    let site = Site::open(project, None).expect("the site opens");
    view(&site, place, Choosing::default())
        .expect("the settings")
        .rows
        .into_iter()
        .find(|row| row.leaf.name == name)
        .unwrap_or_else(|| panic!("{name} is shown"))
}

/// A shift keeps the stall it started with, and says where that came from, after the project
/// changes. A waiting plan still follows the project.
#[test]
fn a_started_shift_keeps_its_stall_when_the_project_changes_it() {
    use nightshift_application::rules::settings_view::Place;

    let f = project("freeze-stall");
    f.file("runtime/work-mode", "artifact\n");
    f.file(
        "rules.json",
        r#"{"stallMax": 2, "forbiddenCommands":"git tag","shift":{"verificationProfile":"strict"},"elevation":{"containers":{"policy":"deny"}}}"#,
    );
    let list = new_plan(&f, "Night", &[]);
    f.file(
        "plans/night/punch-list.md",
        &list.replace("## Items\n", "## Items\n\n- [ ] **1. Work.**\n"),
    );
    started(&f, "Night");
    let shift = only_folder(&f.project.join(".nightshift/shifts"));
    assert!(
        f.project
            .join(format!(
                ".nightshift/shifts/{shift}/runtime/settings-in-force.json"
            ))
            .is_file(),
        "start copies the settings in force"
    );
    f.file(
        "rules.json",
        r#"{"stallMax": 9, "forbiddenCommands":"git tag","shift":{"verificationProfile":"strict"},"elevation":{"containers":{"policy":"deny"}}}"#,
    );
    let kept = setting_of(&f.project, &Place::Shift(shift.clone()), "stallMax");
    assert_eq!(kept.value, Some(serde_json::json!(2)));
    assert_eq!(kept.source.key(), "project");
    assert_eq!(kept.from, None);
    let table = ran(&f, "shift-policy", &["resolve", "--table"]);
    assert!(
        table.lines().any(|line| line.starts_with("stallMax=2 ")),
        "{table}"
    );
    assert!(
        table
            .lines()
            .any(|line| line.starts_with("stallMax=2 ") && line.contains("project")),
        "the table says the stall came from the project: {table}"
    );

    let waiting = new_plan(&f, "Later", &[]);
    let _ = waiting;
    let plan = setting_of(&f.project, &Place::Plan("later".to_owned()), "stallMax");
    assert_eq!(plan.value, Some(serde_json::json!(9)));
}

/// A new project ban reaches a started shift; allowing it again does not lift it.
#[test]
fn a_new_project_ban_reaches_a_started_shift_and_stays_when_the_project_allows_it_again() {
    use nightshift_application::app::plans::permissions;
    use nightshift_application::project::site::Site;
    use nightshift_application::rules::rule_change::{change, Scope};
    use nightshift_application::rules::settings_view::{Choosing, Place};

    let f = project("freeze-ban");
    f.file("runtime/work-mode", "artifact\n");
    f.file(
        "rules.json",
        r#"{"forbiddenCommands":"git tag","shift":{"verificationProfile":"strict"},"elevation":{"containers":{"policy":"allow"}}}"#,
    );
    let list = new_plan(&f, "Night", &[]);
    f.file(
        "plans/night/punch-list.md",
        &list.replace("## Items\n", "## Items\n\n- [ ] **1. Work.**\n"),
    );
    started(&f, "Night");
    let shift = only_folder(&f.project.join(".nightshift/shifts"));
    at_work(&f, &shift);
    assert!(
        guard(&f, "git push origin main").is_empty(),
        "push is not banned at start"
    );
    f.file(
        "rules.json",
        r#"{"forbiddenCommands":"git tag|git push","neverCommitPatterns":"SECRET","protectedDirs":"vendor","shift":{"verificationProfile":"strict"},"elevation":{"containers":{"policy":"deny"}}}"#,
    );
    assert!(
        !guard(&f, "git push origin main").is_empty(),
        "the new ban reaches the shift"
    );
    let denied = permissions(
        &f.project,
        &Place::Shift(shift.clone()),
        Choosing::default(),
    )
    .expect("permissions");
    assert!(
        denied
            .each
            .iter()
            .any(|p| p.category == "containers" && !p.allowed),
        "a project deny reaches a shift that took the project's allow"
    );
    f.file(
        "rules.json",
        r#"{"forbiddenCommands":"git tag","shift":{"verificationProfile":"strict"},"elevation":{"containers":{"policy":"allow"}}}"#,
    );
    assert!(
        !guard(&f, "git push origin main").is_empty(),
        "allowing it again does not lift it"
    );
    let site = Site::open(&f.project, None).expect("the site opens");
    let set = |value: Option<&str>| {
        change(
            &site,
            "forbiddenCommands",
            value,
            Scope::Project,
            "changed in the app",
        )
        .expect("the owner's change")
    };
    set(Some("git gc"));
    let log = crate::support::read_record(
        f.project
            .join(format!(".nightshift/shifts/{shift}/runtime/shift-log.md")),
    )
    .expect("the shift's log");
    assert!(
        !log.contains("this shift keeps the settings it started with"),
        "a new ban reaches the shift, so nothing says otherwise: {log}"
    );
    set(None);
    let log = crate::support::read_record(
        f.project
            .join(format!(".nightshift/shifts/{shift}/runtime/shift-log.md")),
    )
    .expect("the shift's log");
    assert!(
        log.contains("this shift keeps the settings it started with"),
        "a lifted ban is said to stay on the shift: {log}"
    );
    let still = permissions(&f.project, &Place::Shift(shift), Choosing::default())
        .expect("permissions after the loosen");
    assert!(
        still
            .each
            .iter()
            .any(|p| p.category == "containers" && !p.allowed),
        "the tightened deny stays"
    );
}

/// Changing the catalog profile does not change a started shift's receipt pick.
#[test]
fn a_started_shift_keeps_the_receipt_its_profile_picked() {
    let f = project("freeze-receipt");
    f.file("runtime/work-mode", "artifact\n");
    f.file("catalogs/profiles/kept.md", "# Kept\n\nReceipt: item\n");
    f.file("catalogs/receipts/item.md", "item receipt\n");
    f.file("catalogs/receipts/careful.md", "careful receipt\n");
    let list = new_plan(&f, "Kept", &["--profile", "kept"]);
    f.file(
        "plans/kept/punch-list.md",
        &list.replace("## Items\n", "## Items\n\n- [ ] **1. Work.**\n"),
    );
    started(&f, "Kept");
    f.file(
        "catalogs/profiles/kept.md",
        "# Kept now\n\nReceipt: careful\n",
    );
    let shift = only_folder(&f.project.join(".nightshift/shifts"));
    let frozen = crate::support::read_record(f.project.join(format!(
        ".nightshift/shifts/{shift}/runtime/settings-in-force.json"
    )))
    .expect("the freeze");
    assert!(frozen.contains("\"key\": \"item\""), "{frozen}");
    assert!(
        !frozen.contains("careful"),
        "the catalog change does not rewrite the freeze: {frozen}"
    );
}

const NIGHT: &str = "# Night\n\nContainers: deny\nSudo: deny\nChecks run: after each item\n";
const NIGHT_NOW: &str = "# Night now\n\nContainers: deny\nSudo: allow\nChecks run: never\n";

fn save_profile(f: &Fixture, text: &str) -> String {
    let draft = f.project.join("night-now.md");
    std::fs::write(&draft, text).expect("the draft");
    ran(
        f,
        "catalog",
        &[
            "save",
            "--catalog",
            "profiles",
            "--key",
            "night",
            "--from",
            draft.to_str().expect("the draft path"),
        ],
    )
}

/// A start writes that a shift works in a folder of its own. Nobody chose that, so the review does not
/// name it as set by hand.
#[test]
fn a_review_does_not_call_what_the_start_wrote_set_by_hand() {
    let (f, shift, _site) = plans_on_night("profile-review-start");
    let rules = f
        .project
        .join(format!(".nightshift/shifts/{shift}/rules.json"));
    let text = std::fs::read_to_string(&rules).expect("the shift's rules");
    let mut held: serde_json::Value = serde_json::from_str(&text).expect("rules");
    held["shift"]["isolation"] = "worktree".into();
    std::fs::write(&rules, held.to_string()).expect("the shift's rules");
    save_profile(&f, NIGHT_NOW);
    let shown = review_json(&f);
    let running = shown["targets"]
        .as_array()
        .expect("targets")
        .iter()
        .find(|t| t["id"] == shift.as_str())
        .expect("the running shift");
    assert_eq!(running["kept"], serde_json::json!([]), "{running}");
}

fn plans_on_night(name: &str) -> (Fixture, String, nightshift_application::project::site::Site) {
    use nightshift_application::app::plans::{change_held_profile, profile_changed};
    use nightshift_application::project::site::Site;
    use serde_json::json;

    std::env::set_var("NIGHTSHIFT_PLUGIN_ROOT", crate::support::plugin_root());
    let f = project(name);
    f.file("runtime/work-mode", "artifact\n");
    f.file("catalogs/profiles/night.md", NIGHT);
    new_plan(&f, "One", &["--profile", "night"]);
    new_plan(&f, "Two", &["--profile", "night"]);
    new_plan(&f, "Run", &["--profile", "night"]);
    with_item(&f, "run");
    change_held_profile(
        &f.project,
        "one",
        &json!({ "facts": [{ "name": "containers", "value": "allow" }] }),
    )
    .expect("the hand-made fact");
    started(&f, "Run");
    let shift = only_folder(&f.project.join(".nightshift/shifts"));
    let site = Site::open(&f.project, Some(shift.clone())).expect("the shift opens");
    at_work(&f, &shift);
    let _ = nightshift_application::host::pulse::notices_for(&site, "s1", "claude");
    assert!(
        !profile_changed(&f.project, "one"),
        "a fact changed by hand on the copy is not a catalog change"
    );
    (f, shift, site)
}

fn save_changed_night(
    f: &Fixture,
    shift: &str,
    site: &nightshift_application::project::site::Site,
) {
    let said = save_profile(f, NIGHT_NOW);
    assert!(
        said.contains("2 plans and 1 running shift use the old version"),
        "{said}"
    );
    assert!(
        copy_of(f, "plans/one/profile.md").contains("Sudo: deny"),
        "saving does not rewrite a waiting plan"
    );
    assert!(
        copy_of(f, &format!("shifts/{shift}/profile.md")).contains("Checks run: after each item"),
        "saving does not rewrite a running shift"
    );
    let told = nightshift_application::host::pulse::notices_for(site, "s1", "claude");
    assert!(
        !told.contains("Checks: never"),
        "the catalog change does not reach the running shift: {told}"
    );
}

fn review_json(f: &Fixture) -> serde_json::Value {
    let review = ran(f, "profile-review", &["--profile", "night", "--json"]);
    serde_json::from_str(review.trim()).expect("the review")
}

fn running_shift_in_review(shown: &serde_json::Value, shift: &str) {
    let targets = shown["targets"].as_array().expect("targets");
    let running = targets
        .iter()
        .find(|t| t["kind"] == "running" && t["id"] == shift)
        .expect("the running shift");
    assert_eq!(running["title"], "Run", "{running}");
    let shift_changes = running["changes"].as_array().expect("changes");
    assert!(
        shift_changes.iter().any(|c| c["name"] == "sudo"),
        "{running}"
    );
    assert!(
        shift_changes
            .iter()
            .all(|c| c["name"] != "elevation.sudo.policy"
                && c["name"] != "shift.verificationProfile"),
        "a shift's review lists the profile's facts, not the rules they set: {running}"
    );
    let sudo = shift_changes
        .iter()
        .find(|c| c["name"] == "sudo")
        .expect("sudo");
    assert_eq!(
        shift_changes
            .iter()
            .filter(|c| c["name"] == "sudo" || c["name"] == "elevation.sudo.policy")
            .count(),
        1,
        "one change is listed once: {running}"
    );
    assert_eq!(sudo["after"], "allow", "{sudo}");
}

fn hand_changed_plan_in_review(shown: &serde_json::Value) {
    let one = shown["targets"]
        .as_array()
        .expect("targets")
        .iter()
        .find(|t| t["id"] == "one")
        .expect("the plan that was changed by hand");
    assert!(
        one["kept"]
            .as_array()
            .expect("kept")
            .iter()
            .any(|n| n == "containers"),
        "{one}"
    );
    assert!(
        one["changes"]
            .as_array()
            .expect("changes")
            .iter()
            .all(|c| c["name"] != "containers"),
        "the hand-made fact is kept, not listed as a change: {one}"
    );
}

fn apply_shift_refused(f: &Fixture, shift: &str) -> (String, i32) {
    let folder = f.project.display().to_string();
    let apply_shift = format!("shift:{shift}");
    let (_, err, code) = native(
        f,
        "profile-review",
        &[
            "--project",
            folder.as_str(),
            "--profile",
            "night",
            "--apply",
            apply_shift.as_str(),
        ],
    );
    (err, code)
}

fn pause_the_shift(f: &Fixture, shift: &str) {
    off_work(f, shift);
    ran(f, "stop-shift", &["--shift", shift]);
}

fn apply_to_paused(f: &Fixture, shift: &str) {
    use nightshift_application::rules::profile_review::{apply, Kind, Tick};

    apply(
        "night",
        &[Tick {
            project: None,
            kind: Kind::Paused,
            id: shift.to_owned(),
        }],
        Some(&f.project),
        false,
    )
    .expect("the owner applied it");
}

fn resume_after_apply(
    f: &Fixture,
    shift: &str,
    site: &nightshift_application::project::site::Site,
) {
    std::fs::remove_file(f.project.join(format!(".nightshift/shifts/{shift}/STOP")))
        .expect("the stop-work order goes");
    at_work(f, shift);
    let told = nightshift_application::host::pulse::notices_for(site, "s1", "claude");
    assert!(
        told.contains("settings: changed") && told.contains("Checks:"),
        "the agent is told of what was applied: {told}"
    );
}

/// Saving a changed profile leaves every copy as it was, says how many still hold the old one,
/// and applying it to one plan changes that plan alone.
#[test]
fn a_changed_profile_reaches_a_plan_only_when_it_is_applied() {
    use nightshift_application::app::plans::profile_changed;

    let (f, shift, site) = plans_on_night("profile-review");
    save_changed_night(&f, &shift, &site);

    let shown = review_json(&f);
    let targets = shown["targets"].as_array().expect("targets");
    assert_eq!(targets.len(), 3, "{shown}");
    assert!(
        targets.iter().all(|t| t["ticked"] == false),
        "every target starts unticked: {shown}"
    );
    running_shift_in_review(&shown, &shift);
    hand_changed_plan_in_review(&shown);
    assert!(profile_changed(&f.project, "two"), "the other plan's note");

    ran(
        &f,
        "profile-review",
        &["--profile", "night", "--apply", "plan:one"],
    );
    let applied = copy_of(&f, "plans/one/profile.md");
    assert!(applied.contains("Sudo: allow"), "{applied}");
    assert!(applied.contains("Checks run: never"), "{applied}");
    assert!(
        applied.contains("Containers: allow"),
        "the hand-made fact stays: {applied}"
    );
    assert!(
        copy_of(&f, "plans/two/profile.md").contains("Sudo: deny"),
        "the other plan stays as it was"
    );
    assert!(
        copy_of(&f, &format!("shifts/{shift}/profile.md")).contains("Sudo: deny"),
        "the running shift stays as it was"
    );
    assert!(profile_changed(&f.project, "two"));
    assert!(!profile_changed(&f.project, "one"));
    let after_one = review_json(&f);
    assert!(
        after_one["targets"]
            .as_array()
            .expect("targets")
            .iter()
            .all(|t| t["id"] != "one"),
        "a plan whose copy already holds the catalog is not listed: {after_one}"
    );
}

#[test]
fn a_running_shift_takes_the_changed_profile_only_at_the_owners_request() {
    let (f, shift, site) = plans_on_night("profile-review-running");
    save_changed_night(&f, &shift, &site);
    ran(
        &f,
        "profile-review",
        &["--profile", "night", "--apply", "plan:one"],
    );
    let (err, code) = apply_shift_refused(&f, &shift);
    assert_ne!(
        code, 0,
        "a running shift takes the profile only at the owner's request: {err}"
    );
    assert!(
        copy_of(&f, &format!("shifts/{shift}/profile.md")).contains("Sudo: deny"),
        "the refused apply left the shift as it was"
    );
}

#[test]
fn a_paused_shift_takes_the_changed_profile_when_it_is_applied() {
    let (f, shift, site) = plans_on_night("profile-review-paused");
    save_changed_night(&f, &shift, &site);
    ran(
        &f,
        "profile-review",
        &["--profile", "night", "--apply", "plan:one"],
    );
    let (err, code) = apply_shift_refused(&f, &shift);
    assert_ne!(
        code, 0,
        "a running shift takes the profile only at the owner's request: {err}"
    );
    assert!(
        copy_of(&f, &format!("shifts/{shift}/profile.md")).contains("Sudo: deny"),
        "the refused apply left the shift as it was"
    );
    pause_the_shift(&f, &shift);
    let paused = review_json(&f);
    assert!(
        paused["targets"]
            .as_array()
            .expect("targets")
            .iter()
            .any(|t| t["kind"] == "paused" && t["id"] == shift && t["ticked"] == false),
        "{paused}"
    );

    apply_to_paused(&f, &shift);
    assert!(
        copy_of(&f, &format!("shifts/{shift}/profile.md")).contains("Checks run: never"),
        "apply writes the shift's copy"
    );
    let log = crate::support::read_record(
        f.project
            .join(format!(".nightshift/shifts/{shift}/runtime/shift-log.md")),
    )
    .expect("the shift's log");
    assert!(
        log.lines().any(
            |l| l.contains("profile night applied at the owner's request") && l.contains("→ never")
        ),
        "the shift's log says what the profile changed: {log}"
    );
    resume_after_apply(&f, &shift, &site);
    let current = review_json(&f);
    assert!(
        current["targets"]
            .as_array()
            .expect("targets")
            .iter()
            .all(|t| t["id"] != shift),
        "a shift whose copy already holds the catalog is not listed: {current}"
    );
}

#[test]
fn an_ended_shift_is_never_listed_and_is_not_changed() {
    let (f, shift, site) = plans_on_night("profile-review-ended");
    save_changed_night(&f, &shift, &site);
    ran(
        &f,
        "profile-review",
        &["--profile", "night", "--apply", "plan:one"],
    );
    let (err, code) = apply_shift_refused(&f, &shift);
    assert_ne!(
        code, 0,
        "a running shift takes the profile only at the owner's request: {err}"
    );
    pause_the_shift(&f, &shift);
    apply_to_paused(&f, &shift);
    resume_after_apply(&f, &shift, &site);

    let list_path = format!("shifts/{shift}/punch-list.md");
    let list = crate::support::read_record(f.project.join(".nightshift").join(&list_path))
        .expect("the shift's list");
    f.file(&list_path, &list.replace("- [ ]", "- [x]"));
    off_work(&f, &shift);
    let ended = review_json(&f);
    assert!(
        ended["targets"]
            .as_array()
            .expect("targets")
            .iter()
            .all(|t| t["id"] != shift),
        "a shift that has ended is never listed: {ended}"
    );
    let before = copy_of(&f, &format!("shifts/{shift}/profile.md"));
    let (err, code) = apply_shift_refused(&f, &shift);
    assert_ne!(code, 0, "an ended shift is not changed: {err}");
    assert_eq!(
        copy_of(&f, &format!("shifts/{shift}/profile.md")),
        before,
        "the ended shift's copy stays"
    );
}

/// Gates, skills and the contract the profile put on a plan are not kept; apply brings the new ones.
#[test]
fn applying_a_profile_brings_the_gates_skills_and_contract_it_now_picks() {
    let f = project("profile-review-parts");
    f.file(
        "catalogs/plan-contracts/brief.md",
        "# Brief\n\n## Stay brief\n\n- Keep the work short.\n",
    );
    f.file(
        "catalogs/plan-contracts/long.md",
        "# Long\n\n## Stay thorough\n\n- Keep the work complete.\n",
    );
    f.file(
        "catalogs/profiles/night.md",
        "# Night\n\nPlan contract: brief\nChecks: languages/rust\nSkills: with personal/charts\nSudo: deny\n",
    );
    let list = new_plan(&f, "Parts", &["--profile", "night"]);
    assert!(list.contains("cargo"), "{list}");
    assert!(list.contains("personal/charts"), "{list}");
    assert!(list.contains("Keep the work short."), "{list}");

    let said = save_profile(
        &f,
        "# Night now\n\nPlan contract: long\nChecks: languages/go\nSkills: with house/tidy\nSudo: allow\n",
    );
    assert!(said.contains("1 plan"), "{said}");
    let review = ran(&f, "profile-review", &["--profile", "night", "--json"]);
    let shown: serde_json::Value = serde_json::from_str(review.trim()).expect("the review");
    let parts = shown["targets"]
        .as_array()
        .expect("targets")
        .iter()
        .find(|t| t["id"] == "parts")
        .expect("the plan");
    let kept = parts["kept"].as_array().expect("kept");
    assert!(
        kept.iter()
            .all(|n| n != "gates" && n != "skills" && n != "planContract"),
        "what the profile put there is not kept: {parts}"
    );

    ran(
        &f,
        "profile-review",
        &["--profile", "night", "--apply", "plan:parts"],
    );
    let after =
        crate::support::read_record(f.project.join(".nightshift/plans/parts/punch-list.md"))
            .expect("the plan");
    assert!(
        after.contains("go test") || after.contains("languages/go"),
        "{after}"
    );
    assert!(!after.contains("cargo"), "{after}");
    assert!(!after.contains("languages/rust"), "{after}");
    assert!(after.contains("house/tidy"), "{after}");
    assert!(!after.contains("personal/charts"), "{after}");
    assert!(after.contains("Keep the work complete."), "{after}");
    assert!(!after.contains("Keep the work short."), "{after}");
}

/// The rules of the waiting plan `plan`.
fn rules_of(f: &Fixture, plan: &str) -> serde_json::Value {
    serde_json::from_str(&copy_of(f, &format!("plans/{plan}/rules.json"))).expect("the rules")
}

#[test]
fn an_evidence_check_the_profile_brought_follows_it_and_one_set_by_hand_stays() {
    let f = project("profile-review-evidence");
    let night = |check: &str| {
        format!(
            "# Night — a sample\n\nEvidence: lines, check {check}\n\n## When to use\n\nAlways.\n"
        )
    };
    f.file("catalogs/profiles/night.md", &night("report"));
    new_plan(&f, "One", &["--profile", "night"]);
    new_plan(&f, "Two", &["--profile", "night"]);
    ran(
        &f,
        "set-rule",
        &[
            "receipts.evidence.check",
            "off",
            "--scope",
            "plan",
            "--plan",
            "Two",
        ],
    );
    save_profile(&f, &night("block"));
    let shown = review_json(&f);
    let kept = |plan: &str| {
        shown["targets"]
            .as_array()
            .expect("targets")
            .iter()
            .find(|t| t["id"] == plan)
            .expect("the plan")["kept"]
            .to_string()
    };
    assert!(!kept("one").contains("receipts.evidence.check"), "{shown}");
    assert!(kept("two").contains("receipts.evidence.check"), "{shown}");
    let apply = ["--apply", "plan:one", "--apply", "plan:two"];
    ran(
        &f,
        "profile-review",
        &[&["--profile", "night"][..], &apply].concat(),
    );
    assert_eq!(
        rules_of(&f, "one")["receipts"]["evidence"]["check"],
        "block"
    );
    assert_eq!(rules_of(&f, "two")["receipts"]["evidence"]["check"], "off");
}

#[test]
fn a_project_rule_is_told_as_the_project_has_it_while_a_shift_keeps_its_copy() {
    use nightshift_application::rules::rule_change::{change, Scope};
    use serde_json::json;

    let (_f, _, site) = plans_on_night("profile-project-rule-told");
    let set = |value: Option<&str>| {
        change(&site, "protectedDirs", value, Scope::Project, "test").expect("the rule is set")
    };
    let banned = set(Some(".kube"));
    assert_eq!(banned.new, Some(json!(".kube")));
    let loosened = set(None);
    assert_eq!(loosened.old, Some(json!(".kube")));
    assert_eq!(loosened.new, None);
}

/// A shift keeps the settings it started with, and everything about the project itself follows the
/// project's, also while that shift is the only one there.
#[test]
fn a_projects_only_shift_keeps_its_settings_and_the_project_answers_for_itself() {
    let f = kept_catalog("project-beside-its-only-shift");
    f.file(
        "catalogs/profiles/early.md",
        "# Early\n\nPlan contract: before\nSudo: deny\n",
    );
    f.file(
        "catalogs/profiles/late.md",
        "# Late\n\nPlan contract: after\nContainers: deny\n",
    );
    for key in ["before", "after"] {
        f.file(
            &format!("catalogs/plan-contracts/{key}.md"),
            &format!("# {key}\n\n## The rule {key}\n\n- One line.\n\n## Items\n"),
        );
    }
    let set = |name: &str, value: &str| {
        ran(&f, "set-rule", &[name, value, "--scope", "project"]);
    };
    set("plan.profile", "early");
    let list = new_plan(&f, "Night", &[]);
    f.file(
        "plans/night/punch-list.md",
        &list.replace("## Items\n", "## Items\n\n- [ ] **1. Work.**\n"),
    );
    started(&f, "Night");
    let shift = only_folder(&f.project.join(".nightshift/shifts"));
    set("plan.profile", "late");
    set("catalogs.plan-contracts.paths", r#"["ours"]"#);
    f.file("../ours/house.md", "# House contract\n\nThe house rules.\n");

    let next = new_plan(&f, "Next", &[]);
    assert!(
        next.contains("The rule after") && !next.contains("The rule before"),
        "a new plan takes the contract of the profile the project chooses now: {next}"
    );
    let entries = ran(&f, "catalog-index", &["--catalog", "plan-contracts"]);
    assert!(
        entries.contains("house"),
        "the catalog reads the folder the project names now: {entries}"
    );
    let kept = ran(&f, "shift-policy", &["resolve", "--table"]);
    assert!(
        kept.lines()
            .any(|line| line.starts_with("elevation.sudo=deny ")),
        "the shift {shift} keeps the profile it started with: {kept}"
    );
}
