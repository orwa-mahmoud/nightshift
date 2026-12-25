//! What a profile changes is what it holds: the settings in force, a new plan and the guard follow
//! the parts its person picked, and everything else stays as the project has it.

use std::collections::BTreeMap;

use crate::support::{native, native_hook, Fixture, HookCall};

/// The project's own rules: a tag is kept from the agent, checks run on every item.
const RULES: &str = r#"{"forbiddenCommands":"git tag","shift":{"verificationProfile":"strict"},"elevation":{"containers":{"policy":"deny"}}}"#;

fn project(name: &str) -> Fixture {
    let f = Fixture::new(name);
    f.file("state-version", "4\n");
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
    std::fs::read_to_string(list).expect("the plan's list")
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
    let plan = new_plan(&f, "After", &[]);
    let differ: Vec<(&str, &str)> = plain
        .lines()
        .zip(plan.lines())
        .filter(|(a, b)| a != b)
        .collect();
    assert!(
        differ
            .iter()
            .any(|(was, is)| was.contains("None configured") && is.contains("cargo")),
        "the plan takes the checks: {differ:?}"
    );
    assert_eq!(differ.len(), 2, "its title and its checks: {differ:?}");
    assert_eq!(plain.lines().count(), plan.lines().count());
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
    std::fs::write(&text, "# Bad\n\nCommands it may not run: `git (push`\n").expect("written");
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
        let list = std::fs::read_to_string(
            f.project
                .join(format!(".nightshift/plans/{name}/punch-list.md")),
        )
        .expect("the plan's list");
        assert!(list.contains(wants), "{name}: {list}");
        assert_eq!(list.contains("cargo"), name == "bare", "{name}: {list}");
    }
}
