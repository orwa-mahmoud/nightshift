//! The person's own copies of the files the plugin ships: the history rules shown, saved and reset,
//! a copy the built-in rules have moved on from, and one that does not say what it was made from.
//! Whatever is said about a copy, the copy stays as the person wrote it.

use std::fs;

use nightshift_infra::history_rules::{self, BUILT_IN, SETTING};
use nightshift_infra::site::Site;
use serde_json::{json, Value};

use crate::support::{native, plugin_root, Fixture};

const MINE: &str = "# Our rules\n\n## Keep\n\n- every price we agreed.\n";
/// Where a copy that save makes is kept.
const MADE: &str = ".nightshift/settings/history-rules.md";

/// A project whose setting names the history rules at `named`; empty names none.
fn project(named: &str) -> Fixture {
    let f = Fixture::new("history-rules");
    f.file("state-version", "4\n");
    let rules = json!({
        "forbiddenCommands": "",
        "stallMax": 0,
        "archive": { "historyTemplatePath": named },
    });
    f.file("rules.json", &rules.to_string());
    f
}

/// Writes `text` in the project's own folder, outside `.nightshift/`.
fn own_file(f: &Fixture, rel: &str, text: &str) {
    let file = f.project.join(rel);
    fs::create_dir_all(file.parent().expect("a file has a folder")).expect("the folder is made");
    fs::write(file, text).expect("the file is written");
}

fn text_of(f: &Fixture, rel: &str) -> String {
    fs::read_to_string(f.project.join(rel)).expect("the file reads")
}

fn built_in() -> String {
    fs::read_to_string(plugin_root().join(BUILT_IN)).expect("the built-in rules read")
}

/// What `ns history-rules` or `ns templates` answers in the project: its output, or its refusal.
fn ns(f: &Fixture, verb: &str, args: &[&str]) -> Result<String, String> {
    let project = f.project.display().to_string();
    let all = [args, &["--project", &project]].concat();
    let (out, err, code) = native(f, verb, &all);
    if code == 0 {
        Ok(out)
    } else {
        Err(err)
    }
}

fn save(f: &Fixture, text: &str) -> Result<String, String> {
    own_file(f, "edited.md", text);
    let from = f.project.join("edited.md").display().to_string();
    ns(f, "history-rules", &["save", "--from", &from])
}

/// The rules in use, as JSON.
fn rules(f: &Fixture) -> Value {
    let out = ns(f, "history-rules", &["--json"]).expect("the rules read");
    let json = out.lines().next_back().expect("a line of JSON");
    serde_json::from_str(json).expect("the rules are JSON")
}

/// The template findings of `ns doctor`.
fn findings(f: &Fixture) -> Vec<Value> {
    let project = f.project.display().to_string();
    let (out, err, _) = native(f, "doctor", &["--json", "--project", &project]);
    let all: Value = serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}{err}"));
    let reports = all.as_array().expect("the reports");
    let found = reports
        .iter()
        .filter_map(|report| report["findings"].as_array());
    let found = found.flatten().filter(|one| one["area"] == "templates");
    found.cloned().collect()
}

#[test]
fn rules_a_person_saves_are_used_until_they_are_reset() {
    let f = project("");
    let shown = ns(&f, "history-rules", &[]).expect("the rules read");
    assert!(shown.ends_with(&built_in()), "{shown}");
    assert_eq!(rules(&f)["source"], "built-in");

    save(&f, MINE).expect("the rules are saved");
    let now = rules(&f);
    assert_eq!(now["source"], "copy");
    assert_eq!(now["text"], MINE);
    assert_eq!(now["copy"]["standing"], "current");
    assert_eq!(now["copy"]["goesWithReset"], true);
    assert_eq!(now["copy"]["named"], MADE);

    // A second save changes the same copy and keeps what it says it was made from.
    let marker = text_of(&f, MADE).lines().next().map(str::to_owned);
    let more = format!("{MINE}- every supplier.\n");
    save(&f, &more).expect("the rules are saved again");
    assert_eq!(rules(&f)["text"], more);
    assert_eq!(text_of(&f, MADE).lines().next().map(str::to_owned), marker);

    ns(&f, "history-rules", &["reset"]).expect("the built-in rules are back");
    assert_eq!(rules(&f)["source"], "built-in");
    assert_eq!(rules(&f)["copy"], Value::Null);
    assert!(!f.project.join(MADE).exists());
}

#[test]
fn a_file_the_person_keeps_is_edited_where_it_is_and_outlives_a_reset() {
    let f = project("docs/history.md");
    own_file(&f, "docs/history.md", MINE);
    let edited = format!("{MINE}- every supplier.\n");
    save(&f, &edited).expect("the rules are saved");
    assert_eq!(text_of(&f, "docs/history.md"), edited);
    assert!(!f.project.join(MADE).exists());
    assert_eq!(rules(&f)["copy"]["goesWithReset"], false);

    ns(&f, "history-rules", &["reset"]).expect("the built-in rules are back");
    assert_eq!(rules(&f)["source"], "built-in");
    assert_eq!(text_of(&f, "docs/history.md"), edited);
}

#[test]
fn a_copy_the_built_in_rules_have_moved_on_from_is_said_with_the_difference_and_left_alone() {
    let f = project("docs/history.md");
    let copy = format!(
        "<!-- nightshift-template: {BUILT_IN} 0.62.1 {} -->\n{MINE}",
        "a".repeat(64)
    );
    own_file(&f, "docs/history.md", &copy);
    assert_eq!(rules(&f)["copy"]["standing"], "changed");
    assert_eq!(rules(&f)["copy"]["madeFrom"], "0.62.1");
    assert_eq!(rules(&f)["text"], MINE);

    let found = findings(&f);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0]["level"], "attention");
    assert_eq!(found[0]["words"]["key"], "templateChanged");
    let lines = found[0]["difference"].as_array().expect("the difference");
    let says = |side: &str, text: &str| {
        lines
            .iter()
            .any(|l| l["side"] == side && l["text"].as_str().is_some_and(|t| t.contains(text)))
    };
    assert!(says("own", "every price we agreed"), "{lines:?}");
    assert!(says("built-in", "every decision still in force"));
    let report = ns(&f, "doctor", &[]).unwrap_or_else(|e| e);
    assert!(report.contains("has changed since your copy docs/history.md"));
    assert!(report.contains("yours:    - every price we agreed."));
    assert_eq!(text_of(&f, "docs/history.md"), copy);
}

#[test]
fn an_unmarked_copy_is_told_so_until_the_person_says_they_have_compared_it() {
    let f = project("docs/history.md");
    own_file(&f, "docs/history.md", MINE);
    let found = findings(&f);
    assert_eq!(found[0]["words"]["key"], "templateUnmarked");
    assert!(found[0]["difference"].is_array(), "{found:?}");

    // The fix Doctor names is the command that notes it.
    let fix = found[0]["fix"].as_array().expect("the fix").clone();
    let words: Vec<&str> = fix.iter().filter_map(Value::as_str).collect();
    assert_eq!(words, ["templates", "--seen", "--setting", SETTING]);
    ns(&f, words[0], &words[1..]).expect("it is noted");
    assert_eq!(rules(&f)["copy"]["standing"], "current");
    assert_eq!(rules(&f)["text"], MINE);
    let kept = text_of(&f, "docs/history.md");
    assert!(kept.ends_with(&format!("-->\n{MINE}")), "{kept}");
    assert_eq!(findings(&f)[0]["level"], "works");
}

#[test]
fn a_file_outside_the_project_is_neither_used_nor_written() {
    let outside = Fixture::new("elsewhere");
    own_file(&outside, "history.md", MINE);
    let f = project(&outside.project.join("history.md").display().to_string());
    let now = rules(&f);
    assert_eq!(now["source"], "built-in");
    assert_eq!(now["copy"]["standing"], "missing");
    assert_eq!(findings(&f)[0]["words"]["key"], "templateMissing");

    save(&f, "# Ours\n\n- all of it.\n").expect("the rules are saved");
    assert_eq!(text_of(&outside, "history.md"), MINE);
    assert_eq!(rules(&f)["copy"]["named"], MADE);
}

/// While a shift is armed the setting is the owner's to change: what was written is kept, and the
/// rules in use stay as they were.
#[test]
fn an_agent_does_not_change_the_rules_of_an_armed_shift_by_itself() {
    let f = project("");
    f.file(
        "shifts/night/punch-list.md",
        "# Punch List — night\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n",
    );
    f.file("shifts/night/runtime/.shift-armed", "");
    let refused = save(&f, MINE).expect_err("nobody asked for it");
    assert!(refused.contains("not used yet"), "{refused}");
    assert!(
        refused.contains(&format!("{SETTING} {MADE} --scope project")),
        "{refused}"
    );
    assert_eq!(rules(&f)["source"], "built-in");
    assert!(text_of(&f, MADE).ends_with(MINE));

    // The app's own click is the person's, and the shift is told.
    let site = Site::open(&f.project, None).expect("the site opens");
    history_rules::save(&plugin_root(), &site, MINE, "changed in the app").expect("saved");
    assert_eq!(rules(&f)["source"], "copy");
}
