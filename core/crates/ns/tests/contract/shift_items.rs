//! Items of a shift that runs or is paused: add, change, move, keep as a draft, delete; a done
//! item stays; `--to` a started shift is refused; a later reading records a hand edit once.

use std::fs;
use std::process::Command;

use nightshift_application::app::plans::PlansError;
use nightshift_application::project::site::Site;
use nightshift_application::shift::list_history;

use crate::support::{agent_at_work, plugin_root, read_record, run, write_record, Fixture};

const LIST: &str = "# Punch List — night\n\n## Shift contract\n\nWork it.\n\n## Items\n\n\
- [x] **Done.** <!-- id: aa11 -->\n\
- [ ] **Open one.** <!-- id: bb22 -->\n  - Done when: it works.\n\
- [ ] **Open two.** <!-- id: cc33 -->\n  - After items 1 to 2.\n";

struct Night(Fixture);

impl Night {
    fn armed(name: &str) -> Self {
        let n = Self::base(name);
        n.0.file("shifts/night/runtime/.shift-armed", "");
        n.settle();
        n
    }

    fn paused(name: &str) -> Self {
        let n = Self::base(name);
        n.0.file("shifts/night/STOP", "stop\n");
        n.settle();
        n
    }

    fn base(name: &str) -> Self {
        let f = Fixture::new(name);
        f.file("state-version", "5\n");
        f.file("shifts/night/punch-list.md", LIST);
        f.file(
            "plans/later/punch-list.md",
            "# Punch List — Later\n\n## Items\n\n- [ ] **1. Theirs.** <!-- id: dd44 -->\n",
        );
        Self(f)
    }

    fn settle(&self) {
        let _ = list_history::note(&self.site());
    }

    fn ns(&self, args: &[&str]) -> (String, String, i32) {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
        command
            .arg("plan-item")
            .args(args)
            .env("NIGHTSHIFT_PLUGIN_ROOT", plugin_root());
        run(command, &self.0, Some("night"))
    }

    fn list(&self) -> String {
        read_record(
            self.0
                .project
                .join(".nightshift/shifts/night/punch-list.md"),
        )
        .unwrap_or_default()
    }

    fn log(&self) -> String {
        fs::read_to_string(
            self.0
                .project
                .join(".nightshift/shifts/night/runtime/shift-log.md"),
        )
        .unwrap_or_default()
    }

    fn site(&self) -> Site {
        Site::open(&self.0.project, Some("night".to_owned())).expect("the site opens")
    }

    fn items_dir(&self) -> std::path::PathBuf {
        self.0.project.join(".nightshift/shifts/night/items")
    }
}

fn project(n: &Night) -> String {
    n.0.project.display().to_string()
}

fn item_id(list: &str, title: &str) -> String {
    list.lines()
        .find(|l| l.contains(title))
        .and_then(|l| l.split("id: ").nth(1))
        .map_or_else(
            || panic!("{title} is on the list: {list}"),
            |s| s.trim_end_matches(" -->").to_owned(),
        )
}

fn add_an_item(n: &Night, p: &str) {
    let (out, err, code) = n.ns(&[
        "--project",
        p,
        "--plan",
        "night",
        "--add",
        "--title",
        "Added later.",
        "--place",
        "2",
    ]);
    assert_eq!(code, 0, "{err}");
    let id = out
        .split_whitespace()
        .nth(1)
        .expect("added names the id")
        .to_owned();
    let list = n.list();
    assert_eq!(
        nightshift_domain::punch::item_ids(&list),
        ["aa11", id.as_str(), "bb22", "cc33"],
        "{list}"
    );
    assert!(list.contains("After items 1 and 3."), "{list}");
    let named = fs::read_dir(n.items_dir())
        .expect("the items folder is there")
        .filter_map(Result::ok)
        .any(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.starts_with("02-") && name.contains(&id)
        });
    assert!(named, "the new item's file carries its place and id");
}

fn change_an_item(n: &Night, p: &str) {
    let (_, err, code) = n.ns(&[
        "--project",
        p,
        "bb22",
        "--plan",
        "night",
        "--title",
        "Open one, changed.",
    ]);
    assert_eq!(code, 0, "{err}");
    assert!(n.list().contains("Open one, changed."), "{}", n.list());
}

fn move_an_item(n: &Night, p: &str) {
    let (_, err, code) = n.ns(&["--project", p, "cc33", "--from", "night", "--to", "later"]);
    assert_eq!(code, 0, "{err}");
    assert!(!n.list().contains("cc33"), "{}", n.list());
    let later = read_record(n.0.project.join(".nightshift/plans/later/punch-list.md")).unwrap();
    assert!(later.contains("cc33"), "{later}");
}

fn keep_an_item_as_a_draft(n: &Night, p: &str) {
    let (_, err, code) = n.ns(&["--project", p, "bb22", "--from", "night", "--draft"]);
    assert_eq!(code, 0, "{err}");
    assert!(!n.list().contains("bb22"), "{}", n.list());
    let drafts = n.0.project.join(".nightshift/staging/drafts");
    let kept = fs::read_dir(&drafts)
        .expect("the drafts folder is there")
        .filter_map(Result::ok)
        .any(|e| {
            fs::read_to_string(e.path())
                .unwrap_or_default()
                .contains("Open one, changed")
        });
    assert!(kept, "the item is a draft");
}

fn move_an_item_to_a_new_plan(n: &Night, p: &str) {
    let (_, err, code) = n.ns(&[
        "--project",
        p,
        "--plan",
        "night",
        "--add",
        "--title",
        "To a new plan.",
    ]);
    assert_eq!(code, 0, "{err}");
    let fresh = item_id(&n.list(), "To a new plan.");
    let (_, err, code) = n.ns(&[
        "--project",
        p,
        &fresh,
        "--from",
        "night",
        "--to",
        "Next week",
    ]);
    assert_eq!(code, 0, "{err}");
    assert!(!n.list().contains(&fresh), "{}", n.list());
    let plans = n.0.project.join(".nightshift/plans");
    let landed = fs::read_dir(&plans)
        .expect("the plans folder is there")
        .filter_map(Result::ok)
        .any(|e| {
            read_record(e.path().join("punch-list.md"))
                .unwrap_or_default()
                .contains(&fresh)
        });
    assert!(landed, "the item is on the new plan");
}

fn delete_an_item(n: &Night, p: &str) {
    let (_, err, code) = n.ns(&[
        "--project",
        p,
        "--plan",
        "night",
        "--add",
        "--title",
        "To drop.",
    ]);
    assert_eq!(code, 0, "{err}");
    let drop = item_id(&n.list(), "To drop.");
    let body = serde_json::json!({ "op": "remove", "item": drop });
    nightshift_application::app::shift_edits::edit(&n.0.project, "night", &body, "hand")
        .expect("the item is removed");
    assert!(!n.list().contains("To drop."), "{}", n.list());
}

fn note_the_changes_once(n: &Night) {
    let log = n.log();
    assert!(log.contains("punch list changed:"), "{log}");
    assert!(log.contains(" by "), "{log}");
    let noted = log.matches("punch list changed:").count();
    assert!(!list_history::note(&n.site()).expect("the list is noted"));
    assert_eq!(n.log().matches("punch list changed:").count(), noted);
}

fn changes(n: &Night) {
    let p = project(n);
    add_an_item(n, &p);
    change_an_item(n, &p);
    move_an_item(n, &p);
    keep_an_item_as_a_draft(n, &p);
    move_an_item_to_a_new_plan(n, &p);
    delete_an_item(n, &p);
    note_the_changes_once(n);
}

#[test]
fn a_running_shift_takes_add_change_move_draft_and_delete() {
    changes(&Night::armed("shift-items-armed"));
}

#[test]
fn a_running_shift_is_named_by_its_folder_too() {
    let n = Night::base("items-by-folder");
    n.0.file(
        "shifts/2026-12-30-tidy-up/punch-list.md",
        "# Punch List — Tidy up the notes\n\n## Items\n\n- [ ] **1. One.** <!-- id: ee55 -->\n",
    );
    n.0.file("shifts/2026-12-30-tidy-up/runtime/.shift-armed", "");
    let p = project(&n);
    let named = ["--project", &p, "--plan", "2026-12-30-tidy-up"];
    let (out, err, code) = n.ns(&[&named[..], &["--add", "--title", "Two."]].concat());
    assert_eq!(code, 0, "{out}{err}");
    let list =
        n.0.project
            .join(".nightshift/shifts/2026-12-30-tidy-up/punch-list.md");
    let list = read_record(list).expect("the list is read");
    assert!(list.contains("Two."), "{list}");
}

#[test]
fn a_paused_shift_takes_the_same_changes() {
    changes(&Night::paused("shift-items-paused"));
}

#[test]
fn a_done_item_is_not_moved_and_a_started_shift_is_not_a_target() {
    let n = Night::armed("shift-items-refuse");
    let p = project(&n);
    let (_, err, code) = n.ns(&["--project", &p, "aa11", "--from", "night", "--to", "later"]);
    assert_eq!(code, 2, "{err}");
    assert!(n.list().contains("aa11"), "{}", n.list());

    let (_, err, code) = n.ns(&["--project", &p, "dd44", "--from", "later", "--to", "night"]);
    assert_eq!(code, 2, "{err}");
}

#[test]
fn a_hand_edit_is_recorded_once_and_an_item_added_by_hand_is_later() {
    let n = Night::paused("shift-items-hand");
    let path = n.0.project.join(".nightshift/shifts/night/punch-list.md");
    let mut text = n.list();
    text.push_str("\n- [ ] **By hand.** <!-- id: hh44 -->\n");
    write_record(&path, text).expect("the list is written");
    assert!(list_history::note(&n.site()).expect("the list is noted"));
    let log = n.log();
    assert!(log.contains("hh44") || log.contains("By hand."), "{log}");
    assert!(log.contains(" by hand"), "{log}");
    let first = log.matches("punch list changed:").count();
    assert!(!list_history::note(&n.site()).expect("the list is noted"));
    assert_eq!(n.log().matches("punch list changed:").count(), first);
    let started = "2026-12-29T19:12:00Z";
    let facts = list_history::facts(&n.site(), &["hh44".into(), "bb22".into()], Some(started));
    let added = facts
        .iter()
        .find(|(id, _)| id == "hh44")
        .expect("the new item");
    assert!(added.1.added_later);
    let added_at = added.1.modified.as_deref().expect("when it was added");
    assert!(
        added_at.contains('T') && added_at.ends_with('Z'),
        "{added_at}"
    );
    assert!(!added_at.contains("UTC"), "{added_at}");
    let kept = facts
        .iter()
        .find(|(id, _)| id == "bb22")
        .expect("the old item");
    assert!(!kept.1.added_later);
    assert_eq!(kept.1.created.as_deref(), Some(started));
}

#[test]
fn an_item_given_its_id_after_the_start_is_not_later() {
    let n = Night::paused("shift-items-late-id");
    let path = n.0.project.join(".nightshift/shifts/night/punch-list.md");
    let site = n.site();
    let start = site.path("list-start").expect("the start has a place");
    let seen = site.path("list-seen").expect("the view has a place");
    for view in [&start, &seen] {
        let _ = fs::remove_file(view);
    }
    let text = n.list();
    let unnamed = text.replace(" <!-- id: bb22 -->", "");
    assert_ne!(unnamed, text);
    write_record(&path, unnamed).expect("the list is written");
    list_history::note(&site).expect("the start is recorded");
    write_record(&path, text).expect("the item is given its id");
    list_history::note(&site).expect("the list is noted");
    let facts = list_history::facts(&site, &["bb22".into()], Some("2026-12-29T19:12:00Z"));
    assert!(!facts[0].1.added_later, "{facts:?}");
}

#[test]
fn a_held_item_is_refused_without_take_off() {
    let n = Night::armed("shift-items-held");
    let mut sleeper = agent_at_work(&n.0);
    let body = serde_json::json!({ "op": "remove", "item": "bb22" });
    let err = nightshift_application::app::shift_edits::edit(&n.0.project, "night", &body, "Ada")
        .expect_err("the held item stays");
    assert!(matches!(err, PlansError::Refused(Some(_))), "{err:?}");
    assert!(n.list().contains("bb22"), "{}", n.list());
    assert!(sleeper
        .try_wait()
        .expect("the sleeper is checked")
        .is_none());
    sleeper.kill().expect("the sleeper is stopped");
    sleeper.wait().expect("the sleeper is reaped");
}

#[test]
fn take_off_with_a_stale_revision_leaves_the_list_and_the_agent() {
    let n = Night::armed("shift-items-stale");
    std::env::set_var("NIGHTSHIFT_PLUGIN_ROOT", plugin_root());
    let mut sleeper = agent_at_work(&n.0);
    let body = serde_json::json!({
        "op": "remove",
        "item": "bb22",
        "takeOff": true,
        "revision": "stale",
    });
    let err = nightshift_application::app::shift_edits::edit(&n.0.project, "night", &body, "Ada")
        .expect_err("the stale revision is refused");
    assert!(matches!(err, PlansError::Changed(_)), "{err:?}");
    assert!(n.list().contains("bb22"), "{}", n.list());
    assert!(sleeper
        .try_wait()
        .expect("the sleeper is checked")
        .is_none());
    sleeper.kill().expect("the sleeper is stopped");
    sleeper.wait().expect("the sleeper is reaped");
}

#[test]
fn a_cli_move_of_a_held_item_is_refused() {
    let n = Night::armed("shift-items-cli-held");
    let mut sleeper = agent_at_work(&n.0);
    let p = project(&n);
    let (_, err, code) = n.ns(&["--project", &p, "bb22", "--from", "night", "--to", "later"]);
    assert_eq!(code, 2, "{err}");
    assert!(n.list().contains("bb22"), "{}", n.list());
    let later = read_record(n.0.project.join(".nightshift/plans/later/punch-list.md")).unwrap();
    assert!(!later.contains("bb22"), "{later}");
    sleeper.kill().expect("the sleeper is stopped");
    sleeper.wait().expect("the sleeper is reaped");
}

#[test]
fn an_app_change_is_noted_once_with_the_person() {
    let n = Night::paused("shift-items-who");
    let body = serde_json::json!({ "op": "add", "title": "From the page." });
    nightshift_application::app::shift_edits::edit(&n.0.project, "night", &body, "Ada Lovelace")
        .expect("the item is added");
    let log = n.log();
    assert!(log.contains("From the page."), "{log}");
    assert!(log.contains(" by Ada Lovelace"), "{log}");
    let noted = log.matches("punch list changed:").count();
    assert!(!list_history::note(&n.site()).expect("the list is noted"));
    assert_eq!(n.log().matches("punch list changed:").count(), noted);
    assert!(!n.log().contains(" by hand"), "{}", n.log());
}

#[test]
fn take_off_tells_the_coordinator_and_does_not_stop_the_shift() {
    let n = Night::armed("shift-items-coordinator");
    std::env::set_var("NIGHTSHIFT_PLUGIN_ROOT", plugin_root());
    let body = serde_json::json!({ "op": "remove", "item": "bb22", "takeOff": true });
    nightshift_application::app::shift_edits::edit(&n.0.project, "night", &body, "Ada")
        .expect("the item is removed");
    assert!(!n.list().contains("bb22"), "{}", n.list());
    let told =
        n.0.project
            .join(".nightshift/shifts/night/runtime/usage/item-taken");
    let text = fs::read_to_string(&told).unwrap_or_default();
    assert!(text.contains("bb22"), "{text}");
    assert!(n
        .0
        .project
        .join(".nightshift/shifts/night/runtime/.shift-armed")
        .is_file());
}

#[test]
fn who_works_every_item_changes_while_a_shift_is_paused_and_nothing_does_once_it_is_over() {
    let n = Night::paused("shift-items-team");
    let edit = |body: &serde_json::Value| {
        nightshift_application::app::shift_edits::edit(&n.0.project, "night", body, "Ada")
    };
    edit(&serde_json::json!({ "op": "at-once", "atOnce": 3 })).expect("the number is written");
    let site = n.site();
    let team = || nightshift_application::app::plan_edits::team_json(&site, &n.list());
    assert_eq!(team()["builders"]["atOnce"], 3, "{}", team());
    let one = serde_json::json!({
        "op": "agent", "item": "bb22", "at": "builder", "to": { "host": "claude" },
    });
    let err = edit(&one).expect_err("one item's agent stays as the plan gave it");
    assert!(matches!(err, PlansError::Refused(Some(_))), "{err:?}");

    let over = n.list().replace("- [ ]", "- [x]");
    write_record(
        n.0.project.join(".nightshift/shifts/night/punch-list.md"),
        over,
    )
    .expect("the list is written");
    fs::remove_file(n.0.project.join(".nightshift/shifts/night/STOP"))
        .expect("the order is lifted");
    for body in [
        serde_json::json!({ "op": "at-once", "atOnce": 5 }),
        serde_json::json!({ "op": "opening", "text": "New rules." }),
        serde_json::json!({ "op": "gates", "text": "- `true`" }),
    ] {
        let err = edit(&body).expect_err("a shift that is over takes no change");
        assert!(matches!(err, PlansError::Refused(_)), "{err:?}");
    }
    assert!(!n.list().contains("New rules."), "{}", n.list());
    assert_eq!(team()["builders"]["atOnce"], 3, "{}", team());
}

/// The changes of `id` as the page reads them, the newest first, with how many its card counts.
fn changes_of(n: &Night, id: &str) -> Vec<serde_json::Value> {
    use nightshift_application::app::{item_changes, shifts};
    let (shift, _) = shifts::one(&n.0.project, "night").expect("the shift");
    let is_noted = list_history::facts(&n.site(), &[id.to_owned()], None)[0]
        .1
        .changed_later;
    let told =
        item_changes::whole(&n.0.project, &shift, id, is_noted).expect("the changes are read");
    let list = shifts::punch_text(&n.0.project, &shift).expect("the list");
    let counted = item_changes::ItemTexts::of(&shift, &list)
        .expect("the texts")
        .changes(id, is_noted);
    let changes = told["changes"].as_array().expect("a list").clone();
    assert_eq!(changes.len(), counted.len());
    changes
}

/// The list of `n` with `from` written as `to` straight in its file.
fn by_hand(n: &Night, from: &str, to: &str) {
    let text = n.list();
    assert!(text.contains(from), "{text}");
    let path = n.0.project.join(".nightshift/shifts/night/punch-list.md");
    write_record(&path, text.replace(from, to)).expect("the list is written");
}

#[test]
fn each_change_of_an_item_is_kept_with_its_author_and_its_own_words() {
    let n = Night::paused("shift-items-versions");
    let edit = |body: &serde_json::Value| {
        nightshift_application::app::shift_edits::edit(&n.0.project, "night", body, "Ada")
            .expect("the edit is made");
    };
    assert_eq!(changes_of(&n, "bb22"), Vec::<serde_json::Value>::new());
    edit(&serde_json::json!({ "op": "change", "item": "bb22", "title": "Open one, changed." }));
    by_hand(&n, "it works.", "it works twice.");
    n.settle();

    let changes = changes_of(&n, "bb22");
    assert_eq!(changes.len(), 2, "{changes:?}");
    assert_eq!(changes[0]["by"], "hand");
    assert!(changes[0]["at"].as_str().unwrap().ends_with('Z'));
    let parts = changes[0]["parts"].as_array().unwrap();
    assert_eq!((parts.len(), &parts[0]["part"]), (1, &"what".into()));
    assert!(parts[0]["before"].as_str().unwrap().contains("it works."));
    assert!(parts[0]["after"]
        .as_str()
        .unwrap()
        .contains("it works twice."));
    assert_eq!(changes[1]["by"], "Ada");
    assert_eq!(
        changes[1]["parts"],
        serde_json::json!([{ "part": "title", "name": null, "before": "Open one.", "after": "Open one, changed." }])
    );
    assert_eq!(changes_of(&n, "cc33"), Vec::<serde_json::Value>::new());

    edit(&serde_json::json!({ "op": "move", "item": "cc33", "place": 2 }));
    let moved = changes_of(&n, "cc33");
    assert_eq!(
        moved[0]["places"],
        serde_json::json!({ "from": 3, "to": 2 })
    );
}

#[test]
fn a_shift_from_before_versions_were_kept_shows_the_start_against_the_present() {
    let n = Night::paused("shift-items-unkept");
    let record = n.site().path("contract-history").expect("its place");
    fs::remove_file(&record).expect("the record");
    by_hand(&n, "it works.", "it works twice.");
    n.settle();
    assert!(!record.exists());
    let changes = changes_of(&n, "bb22");
    assert_eq!(changes.len(), 1, "{changes:?}");
    assert!(changes[0]["by"].is_null() && changes[0]["at"].is_null());
    assert!(changes[0]["parts"][0]["before"]
        .as_str()
        .unwrap()
        .contains("it works."));
    assert!(changes[0]["parts"][0]["after"]
        .as_str()
        .unwrap()
        .contains("it works twice."));
    // Written back to what it was: the log still says that it was changed.
    by_hand(&n, "it works twice.", "it works.");
    n.settle();
    let changes = changes_of(&n, "bb22");
    assert_eq!(
        (changes.len(), &changes[0]["isSameText"]),
        (1, &true.into())
    );
}
