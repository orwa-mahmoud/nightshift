//! `ns plan`: a waiting plan renamed with all that is its own, duplicated under ids of its own, and
//! deleted with its open items kept as drafts.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

struct Place(PathBuf);

impl Drop for Place {
    fn drop(&mut self) {
        if let Err(e) = std::fs::remove_dir_all(&self.0) {
            eprintln!("{} stayed: {e}", self.0.display());
        }
    }
}

const PLAN: &str = "# Punch List — Later\n\nBe careful.\n\n## Items\n\n- [ ] **1. Lamp.** <!-- id: aa11 -->\n  - See [the sketch](../../inbox/sketch.md).\n- [ ] **2. Door.** <!-- id: bb22 -->\n";
const IDENTITY: &str = "id=0011223344556677\ncreated=2026-11-02T08:30:00Z\n";
const SCHEDULE: &str = "schedules/morning-wxyz.md";

impl Place {
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("nightshift-plan-{name}-{}", std::process::id()));
        let place = Self(root);
        place.file("state-version", "4\n");
        place.file("plans/later/punch-list.md", PLAN);
        place.file("plans/later/.plan-id", IDENTITY);
        place.file(
            "plans/other/punch-list.md",
            "# Punch List — Other\n\n## Items\n",
        );
        place.file("inbox/sketch.md", "# Sketch\n");
        place.file(
            SCHEDULE,
            "---\nid: wxyz\nname: Morning\nkind: plan\nplan: Later\n---\n",
        );
        place
    }

    fn at(&self, rel: &str) -> PathBuf {
        self.0.join("project/.nightshift").join(rel)
    }

    fn file(&self, rel: &str, text: &str) {
        std::fs::create_dir_all(self.at(rel).parent().unwrap()).unwrap();
        std::fs::write(self.at(rel), text).unwrap();
    }

    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.at(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
    }

    fn ns(&self, args: &[&str]) -> (i32, String) {
        self.verb("plan", args)
    }

    fn verb(&self, verb: &str, args: &[&str]) -> (i32, String) {
        self.verb_in(&self.0.join("project"), verb, args)
    }

    /// `verb` with `--project` naming `folder`.
    fn verb_in(&self, folder: &Path, verb: &str, args: &[&str]) -> (i32, String) {
        let plugin = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift");
        let out = Command::new(env!("CARGO_BIN_EXE_ns"))
            .arg(verb)
            .args(args)
            .arg("--project")
            .arg(folder)
            .env("NIGHTSHIFT_PLUGIN_ROOT", plugin)
            .env_remove("NIGHTSHIFT_SHIFT")
            .output()
            .unwrap();
        let said = [out.stdout, out.stderr].map(|b| String::from_utf8_lossy(&b).into_owned());
        (out.status.code().unwrap_or(-1), said.concat())
    }
}

#[test]
fn a_renamed_plan_keeps_its_identity_and_the_schedule_that_starts_it() {
    let place = Place::new("rename");
    assert_eq!(place.ns(&["rename", "later", "--to", "Other"]).0, 2);
    let (code, said) = place.ns(&["rename", "later", "--to", "Bright house"]);
    assert_eq!(code, 0, "{said}");
    assert!(!place.at("plans/later").exists());
    assert_eq!(
        place.read("plans/bright-house/.plan-id"),
        format!("{IDENTITY}folder=later\n")
    );
    assert_eq!(
        place.read("plans/bright-house/punch-list.md"),
        PLAN.replace("Later", "Bright house")
    );
    assert!(place.read(SCHEDULE).contains("plan: Bright house\n"));
}

/// When `file` was last written, set to `time`.
fn date(file: &Path, time: SystemTime) {
    let file = std::fs::File::options().write(true).open(file).unwrap();
    file.set_modified(time).unwrap();
}

#[test]
fn a_plan_with_no_date_of_its_own_keeps_the_earliest_its_files_show_when_it_is_renamed() {
    let place = Place::new("undated");
    place.file("plans/later/.plan-id", "id=0011223344556677\n");
    place.file("plans/later/discussion.md", "# Discussion\n");
    let day = Duration::from_hours(24);
    date(&place.at("plans/later/punch-list.md"), UNIX_EPOCH + 2 * day);
    date(&place.at("plans/later/discussion.md"), UNIX_EPOCH + day);
    let (code, said) = place.ns(&["rename", "later", "--to", "Bright house"]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(
        place.read("plans/bright-house/.plan-id"),
        "id=0011223344556677\ncreated=1970-01-02T00:00:00Z\nfolder=later\n"
    );
}

#[test]
fn a_copy_has_the_same_items_under_ids_of_its_own() {
    let place = Place::new("copy");
    let (code, said) = place.ns(&["duplicate", "Later", "--to", "Later too"]);
    assert_eq!(code, 0, "{said}");
    let copy = place.read("plans/later-too/punch-list.md");
    assert!(
        copy.contains("**1. Lamp.**") && copy.contains("**2. Door.**"),
        "{copy}"
    );
    assert!(!copy.contains("aa11") && !copy.contains("bb22"), "{copy}");
    let identity = place.read("plans/later-too/.plan-id");
    assert!(!identity.contains("id=0011223344556677\n"));
    assert!(
        identity.contains("\ncreated=") && !identity.contains("created=2026-11-02T08:30:00Z"),
        "the copy was made now: {identity}"
    );
    assert_eq!(place.read("plans/later/punch-list.md"), PLAN);
}

#[test]
fn a_deleted_plan_leaves_its_open_items_as_drafts() {
    let place = Place::new("delete");
    let (code, said) = place.ns(&["delete", "later", "--drafts"]);
    assert_eq!(code, 2, "a schedule starts it: {said}");
    assert!(place.at("plans/later/punch-list.md").is_file());
    std::fs::remove_file(place.at(SCHEDULE)).unwrap();
    let (code, said) = place.ns(&["delete", "later", "--drafts"]);
    assert_eq!(code, 0, "{said}");
    assert!(!place.at("plans/later").exists());
    let drafts: Vec<String> = std::fs::read_dir(place.at("staging/drafts"))
        .unwrap()
        .map(|e| std::fs::read_to_string(e.unwrap().path()).unwrap())
        .collect();
    assert_eq!(drafts.len(), 2, "{drafts:?}");
    assert!(
        drafts
            .iter()
            .any(|d| d.contains("# Lamp") && d.contains("](../../inbox/sketch.md)")),
        "{drafts:?}"
    );
}

#[test]
fn an_item_made_from_a_draft_goes_back_to_it_when_its_plan_is_deleted() {
    let place = Place::new("delete-draft");
    let (code, said) = place.verb("draft", &["new", "--title", "Paint", "--body", "- Blue."]);
    assert_eq!(code, 0, "{said}");
    let id = said.split_whitespace().nth(2).expect("its id").to_owned();
    let (code, said) = place.verb("draft", &["plan", &id, "--plan", "Other"]);
    assert_eq!(code, 0, "{said}");
    let list = place.read("plans/other/punch-list.md");
    place.file(
        "plans/other/punch-list.md",
        &list.replace("- Blue.", "- Blue, two coats."),
    );
    let (code, said) = place.ns(&["delete", "other", "--drafts"]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains(&format!("draft {id} Paint")), "{said}");
    let drafts: Vec<PathBuf> = std::fs::read_dir(place.at("staging/drafts"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(drafts.len(), 1, "{drafts:?}");
    let draft = std::fs::read_to_string(&drafts[0]).unwrap();
    assert!(draft.contains("status: open"), "{draft}");
    assert!(draft.contains("- Blue, two coats."), "{draft}");
    assert!(!draft.contains("plans/other"), "{draft}");
    assert!(!draft.contains("- Draft:"), "{draft}");
}

#[test]
fn a_plan_is_made_renamed_copied_and_given_an_item_under_a_title_of_any_script() {
    let place = Place::new("scripts");
    for (title, renamed, copy, folders) in [
        (
            "إصلاح الدخول",
            "إصلاح الخروج",
            "نسخة الإصلاح",
            ["إصلاح-الخروج", "نسخة-الإصلاح"],
        ),
        (
            "Исправить вход",
            "Исправить выход",
            "Копия",
            ["исправить-выход", "копия"],
        ),
        (
            "लॉगिन ठीक करें",
            "लॉगआउट ठीक करें",
            "प्रतिलिपि",
            ["लॉगआउट-ठीक-करें", "प्रतिलिपि"],
        ),
        (
            "ログインを直す",
            "ログアウトを直す",
            "写し",
            ["ログアウトを直す", "写し"],
        ),
        ("修复登录", "修复退出", "副本", ["修复退出", "副本"]),
    ] {
        for (verb, args) in [
            ("plan-new", vec!["--name", title]),
            (
                "plan-item",
                vec!["aa11", "--from", "later", "--to", title, "--copy"],
            ),
            ("plan", vec!["rename", title, "--to", renamed]),
            ("plan", vec!["duplicate", renamed, "--to", copy]),
        ] {
            let (code, said) = place.verb(verb, &args);
            assert_eq!(code, 0, "{verb} {args:?}: {said}");
        }
        for (folder, name) in folders.iter().zip([renamed, copy]) {
            let list = place.read(&format!("plans/{folder}/punch-list.md"));
            assert!(
                list.starts_with(&format!("# Punch List — {name}\n")),
                "{list}"
            );
            assert!(list.contains("**1. Lamp.**"), "{list}");
        }
    }
}

#[test]
fn two_titles_never_share_a_folder() {
    let place = Place::new("apart");
    for (title, folder) in [
        ("C work", "c-work"),
        ("C# work", "c-work-2"),
        ("План 2", "план-2"),
        ("Задача 2", "задача-2"),
        // The same title, its accent typed the other way.
        ("Café", "café"),
        ("Cafe\u{301}", "café"),
        ("发布！", "发布"),
        ("发布", "发布-2"),
    ] {
        let (code, said) = place.verb("plan-new", &["--name", title]);
        assert_eq!(code, 0, "{said}");
        assert!(
            said.ends_with(&format!("plans/{folder}/punch-list.md\n")),
            "{said}"
        );
    }
    assert_eq!(place.ns(&["rename", "c-work", "--to", "C# work"]).0, 2);
    let (code, said) = place.ns(&["rename", "C# work", "--to", "C: work"]);
    assert_eq!(code, 0, "{said}");
    assert!(place
        .read("plans/c-work-2/punch-list.md")
        .contains("C: work"));
    assert!(place.read("plans/c-work/punch-list.md").contains("C work"));
    let (code, said) = place.ns(&["rename", "later", "--to", "🚀"]);
    assert_ne!(code, 0);
    assert!(said.starts_with("refuse plan 🚀 "), "{said}");
    assert_eq!(place.read("plans/later/punch-list.md"), PLAN);
}

#[test]
fn a_plan_an_earlier_release_named_is_found_and_its_links_follow_its_new_folder() {
    let place = Place::new("earlier");
    let list = |title: &str| PLAN.replace("Later", title);
    place.file("plans/caf-menu/punch-list.md", &list("Café menu"));
    place.file("plans/2/punch-list.md", &list("План 2"));
    place.file(
        "inbox/sketch.md",
        "[menu](../plans/caf-menu/punch-list.md) [plan](../plans/2)\n",
    );
    for title in ["Cafe\u{301} menu", "План 2"] {
        let (code, said) = place.verb("plan-new", &["--name", title]);
        assert_eq!(code, 0);
        assert!(said.starts_with("kept "), "{said}");
    }
    for verb in ["plan-enter", "plan-exit"] {
        let (code, said) = place.verb(verb, &[]);
        assert_eq!(code, 0, "{said}");
    }
    assert_eq!(
        place.read("inbox/sketch.md"),
        "[menu](../plans/café-menu/punch-list.md) [plan](../plans/план-2)\n"
    );
    assert!(place.at("plans/план-2/punch-list.md").is_file());
}

#[test]
fn a_plan_that_is_gone_never_gives_its_name_to_another() {
    let place = Place::new("gone");
    let list = |title: &str| PLAN.replace("Later", title);
    place.file("plans/c-2/punch-list.md", &list("C++"));
    place.file("plans/fix-api/punch-list.md", &list("Исправить API"));
    for name in ["c", "C#", "api"] {
        let (code, said) = place.ns(&["delete", name]);
        assert_eq!(code, 2, "{name}: {said}");
    }
    assert_eq!(place.read("plans/c-2/punch-list.md"), list("C++"));
    // By a folder it left, a plan is still found, and is not deleted.
    let (code, said) = place.ns(&["rename", "fix-api", "--to", "Починить API"]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(place.ns(&["delete", "fix-api"]).0, 2);
    let (code, said) = place.ns(&["duplicate", "fix-api", "--to", "Copy"]);
    assert_eq!(code, 0, "{said}");
    assert!(place.at("plans/copy/punch-list.md").is_file());
}

#[test]
fn leaving_the_plan_room_gives_no_plan_a_folder_another_has_just_left() {
    let place = Place::new("left");
    let list = |title: &str| PLAN.replace("Later", title);
    place.file("plans/c/punch-list.md", &list("Rust"));
    place.file("plans/c-2/punch-list.md", &list("C++"));
    place.file("plans/a/punch-list.md", &list("B"));
    place.file("plans/b/punch-list.md", &list("A"));
    place.file("plans/план/punch-list.md", &list("Другой план"));
    place.file(
        "inbox/sketch.md",
        "[c](../plans/c) [c++](../plans/c-2) [a](../plans/a) [b](../plans/b) [p](../plans/%D0%BF%D0%BB%D0%B0%D0%BD/punch-list.md)\n",
    );
    for verb in ["plan-enter", "plan-exit"] {
        let (code, said) = place.verb(verb, &[]);
        assert_eq!(code, 0, "{said}");
    }
    assert_eq!(
        place.read("inbox/sketch.md"),
        "[c](../plans/rust) [c++](../plans/c-2) [a](../plans/b-2) [b](../plans/a-2) [p](../plans/другой-план/punch-list.md)\n"
    );
}

#[test]
fn a_plan_has_its_settings_from_a_folder_linked_to_the_project() {
    let place = Place::new("linked");
    let project = place.0.join("project");
    let linked = place.0.join("code");
    std::fs::create_dir_all(&linked).unwrap();
    std::fs::write(
        linked.join(".nightshift-link"),
        format!("{}\n", project.display()),
    )
    .unwrap();
    let from_the_project = place.verb("plan-settings", &["--plan", "Later"]);
    assert_eq!(from_the_project.0, 0, "{}", from_the_project.1);
    assert_eq!(
        place.verb_in(&linked, "plan-settings", &["--plan", "Later"]),
        from_the_project
    );
}
