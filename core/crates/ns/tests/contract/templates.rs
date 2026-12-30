//! The person's own copies of the files the plugin ships: the history rules shown, saved and reset,
//! the extra ones on top of them, a copy the built-in rules have moved on from, and one that does
//! not say what it was made from. Whatever is said about a copy, the copy stays as the person wrote
//! it.

use std::fs;

use nightshift_application::project::site::Site;
use nightshift_application::rules::history_rules::{self, BUILT_IN, SETTING};
use serde_json::{json, Value};

use crate::support::{native, plugin_root, Fixture};

const MINE: &str = "# Our rules\n\n## Keep\n\n- every price we agreed.\n";
/// Where a copy that save makes is kept.
const MADE: &str = ".nightshift/settings/history-rules.md";
const EXTRA: &str = "- Keep every supplier we left.\n";
/// Where the extra rules are kept.
const EXTRA_FILE: &str = ".nightshift/settings/extra-history-rules.md";

/// A project whose setting names the history rules at `named`; empty names none.
fn project(named: &str) -> Fixture {
    let f = Fixture::new("history-rules");
    f.file("state-version", "5\n");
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

/// Hands `text` to `action`, one of the two that take rules from a file.
fn give(f: &Fixture, action: &str, text: &str) -> Result<String, String> {
    own_file(f, "edited.md", text);
    let from = f.project.join("edited.md").display().to_string();
    ns(f, "history-rules", &[action, "--from", &from])
}

fn save(f: &Fixture, text: &str) -> Result<String, String> {
    give(f, "save", text)
}

/// The line that names the rules a clean-up follows, which its report copies.
fn used(f: &Fixture) -> String {
    let shown = ns(f, "history-rules", &[]).expect("the rules read");
    let line = shown.lines().find(|l| l.starts_with("Rules used: "));
    line.unwrap_or_else(|| panic!("no line names the rules: {shown}"))
        .to_owned()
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
fn an_extra_rule_is_followed_on_top_of_the_built_in_rules_without_a_copy_of_them() {
    let f = project("");
    assert!(used(&f).ends_with("; no extra rules"));
    give(&f, "save-extra", EXTRA).expect("the extra rules are saved");

    let shown = ns(&f, "history-rules", &[]).expect("the rules read");
    let at = |text: &str| {
        shown
            .find(text)
            .unwrap_or_else(|| panic!("{text} is not in {shown}"))
    };
    assert!(at(&built_in()) < at(EXTRA), "the extra rules come last");
    let line = used(&f);
    assert!(line.contains("built-in (Nightshift "), "{line}");
    assert!(line.contains(EXTRA_FILE), "{line}");
    // The built-in rules answer from the plugin, so a new version's are followed by themselves.
    assert_eq!(rules(&f)["source"], "built-in");
    assert_eq!(rules(&f)["text"], built_in());
    assert!(!f.project.join(MADE).exists());
}

#[test]
fn the_extra_rules_and_the_copy_come_and_go_without_each_other() {
    let f = project("");
    give(&f, "save-extra", EXTRA).expect("the extra rules are saved");
    save(&f, MINE).expect("the rules are saved");
    assert_eq!(rules(&f)["extra"]["text"], EXTRA);
    let line = used(&f);
    assert!(line.contains(MADE) && line.contains(EXTRA_FILE), "{line}");

    ns(&f, "history-rules", &["reset"]).expect("the built-in rules are back");
    assert_eq!(rules(&f)["source"], "built-in");
    assert_eq!(rules(&f)["extra"]["text"], EXTRA);

    save(&f, MINE).expect("the rules are saved again");
    ns(&f, "history-rules", &["remove-extra"]).expect("the extra rules are gone");
    assert_eq!(rules(&f)["extra"], Value::Null);
    assert_eq!(rules(&f)["source"], "copy");
    assert_eq!(rules(&f)["text"], MINE);
}

/// A clean-up that went on without a rule it cannot read would drop what the rule keeps.
#[test]
fn extra_rules_that_cannot_be_read_stop_the_answer_and_can_be_taken_away() {
    let f = project("");
    give(&f, "save-extra", EXTRA).expect("the extra rules are saved");
    let utf_16 = b"\xff\xfe-\0";
    fs::write(f.project.join(EXTRA_FILE), utf_16).expect("the file is written");
    let refused = ns(&f, "history-rules", &[]).expect_err("the extra rules are not read");
    assert!(refused.contains(EXTRA_FILE), "{refused}");

    ns(&f, "history-rules", &["remove-extra"]).expect("the extra rules are gone");
    assert_eq!(rules(&f)["extra"], Value::Null);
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
    let line = used(&f);
    assert!(
        line.contains("built-in") && line.contains("cannot be read"),
        "{line}"
    );
    assert_eq!(findings(&f)[0]["words"]["key"], "templateMissing");

    save(&f, "# Ours\n\n- all of it.\n").expect("the rules are saved");
    assert_eq!(text_of(&outside, "history.md"), MINE);
    assert_eq!(rules(&f)["copy"]["named"], MADE);
}

/// A setting that can name no template reads as one that names none, unless it is refused.
#[test]
fn a_setting_that_holds_no_template_is_refused_with_the_ones_that_do() {
    let f = project("docs/history.md");
    own_file(&f, "docs/history.md", MINE);
    let refused = ns(&f, "templates", &["--setting", "archive.historyTemplate"])
        .expect_err("no setting has that name");
    assert!(refused.contains(SETTING), "{refused}");
    assert!(refused.contains("catalogs.gates.template"), "{refused}");
    let shown = ns(&f, "templates", &["--setting", SETTING]).expect("it names a template");
    assert!(shown.contains("docs/history.md"), "{shown}");
    let unset = ns(&f, "templates", &["--setting", "catalogs.gates.template"]);
    assert!(unset.is_ok(), "{unset:?}");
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
