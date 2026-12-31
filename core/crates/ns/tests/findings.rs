//! Findings through the real command: added, found among many closed ones, closed in their files, and
//! kept for later as one draft.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

mod lists;

struct Place {
    root: PathBuf,
}

impl Place {
    /// A run whose log holds 107 closed findings and two open ones, and a project log with one.
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("nightshift-findings-{name}-{}", std::process::id()));
        if root.exists() {
            std::fs::remove_dir_all(&root).unwrap();
        }
        let place = Self { root };
        let mut log = String::from("# Snag Log\n\n> Findings.\n\n---\n\n");
        for n in 0..107 {
            let end = [
                "fixed in abc1234",
                "ignored",
                "answered: yes",
                "rejected-because it is meant",
                "accepted-tradeoff",
            ][n % 5];
            writeln!(log, "- Closed number {n} · seen · {end} · 2026-12-01").unwrap();
        }
        log.push_str("- The lamp of item 2 flickers · see [the log](../receipts/02-lamp-bb22.md) · 2026-12-10\n- A door sticks · only at night · 2026-12-11\n");
        place.file("state-version", "5\n");
        place.file("shifts/night/inbox/snag-log.md", &log);
        place.file("shifts/night/punch-list.md", "# Punch List — night\n\n## Items\n\n- [x] **1. Paint.** <!-- id: aa11 -->\n- [ ] **2. Fix the lamp.** <!-- id: bb22 -->\n");
        place.file(
            "shifts/night/receipts/02-lamp-bb22.md",
            "# 2. Fix the lamp\n",
        );
        place.file(
            "inbox/snag-log.md",
            "# Snag Log\n\n---\n\n- Carried from before · still there\n",
        );
        place
    }

    fn at(&self, rel: &str) -> PathBuf {
        self.root.join("project/.nightshift").join(rel)
    }

    fn file(&self, rel: &str, text: &str) {
        std::fs::create_dir_all(self.at(rel).parent().unwrap()).unwrap();
        lists::write_record(self.at(rel), text).unwrap();
    }

    fn read(&self, rel: &str) -> String {
        lists::read_record(self.at(rel)).unwrap()
    }

    /// The one snag of the inbox `inbox` whose file starts with `name`.
    fn snag(&self, inbox: &str, name: &str) -> String {
        let files: Vec<PathBuf> = std::fs::read_dir(self.at(inbox).join("snags"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.file_name().unwrap().to_string_lossy().starts_with(name))
            .collect();
        assert_eq!(files.len(), 1, "{files:?}");
        std::fs::read_to_string(&files[0]).unwrap()
    }

    fn command(&self, args: &[&str]) -> Command {
        let plugin = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift");
        let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
        command
            .args(args)
            .arg("--project")
            .arg(self.root.join("project"))
            .env("NIGHTSHIFT_PLUGIN_ROOT", plugin)
            .env_remove("NIGHTSHIFT_SHIFT");
        // The conversation the suite itself runs in is none of these projects'.
        for id in ["CLAUDE_CODE_SESSION_ID", "CODEX_THREAD_ID"] {
            command.env_remove(id);
        }
        command
    }

    fn ns(&self, args: &[&str]) -> (i32, String) {
        let out = self.command(args).output().unwrap();
        (
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stdout).into_owned(),
        )
    }

    /// Each open finding's columns: id, run, item, day, title.
    fn open(&self) -> Vec<Vec<String>> {
        let (code, out) = self.ns(&["snag", "list"]);
        assert_eq!(code, 0, "{out}");
        out.lines()
            .map(|l| l.split('\t').map(str::to_owned).collect())
            .collect()
    }
}

#[test]
fn only_the_open_findings_show_and_closing_one_writes_its_disposition() {
    let place = Place::new("close");
    let open = place.open();
    let shown: Vec<[&str; 4]> = open
        .iter()
        .map(|c| [c[1].as_str(), c[2].as_str(), c[3].as_str(), c[4].as_str()])
        .collect();
    assert_eq!(
        shown,
        [
            [
                "night",
                "2. Fix the lamp.",
                "2026-12-10",
                "The lamp of item 2 flickers"
            ],
            ["night", "", "2026-12-11", "A door sticks"],
            ["", "", "", "Carried from before"],
        ]
    );
    let id = &open[1][0];
    assert_eq!(
        place.ns(&["snag", "close", id]).0,
        2,
        "a disposition is required"
    );
    let (code, out) = place.ns(&[
        "snag",
        "close",
        id,
        "--as",
        "ignored",
        "--note",
        "It is an old door.",
    ]);
    assert_eq!((code, out), (0, format!("ok close {id}\n")));
    let door = place.snag("shifts/night/inbox", "a-door-sticks-");
    for said in [
        "status: ignored\n",
        "created: 2026-12-11\n",
        "# A door sticks\n\nonly at night\n",
        "It is an old door.",
    ] {
        assert!(door.contains(said), "{said}: {door}");
    }
    // Every other bullet has its file too, and the log leads to each.
    let all = std::fs::read_dir(place.at("shifts/night/inbox/snags")).unwrap();
    assert_eq!(all.count(), 109);
    let log = place.read("shifts/night/inbox/snag-log.md");
    assert_eq!(log.matches("](snags/").count(), 109, "{log}");
    assert!(log.contains("> Findings."), "{log}");
    assert_eq!(place.open().len(), 2);
    assert_eq!(place.ns(&["snag", "close", id, "--as", "fixed"]).0, 1);
}

#[test]
fn a_finding_closed_into_a_plan_links_the_item_that_holds_it() {
    let place = Place::new("into-a-plan");
    let id = place.open()[1][0].clone();
    let note = "moved to the plan night, item bb22";
    let (code, out) = place.ns(&["snag", "close", &id, "--as", "answered", "--note", note]);
    assert_eq!(code, 0, "{out}");
    let door = place.snag("shifts/night/inbox", "a-door-sticks-");
    assert!(
        door.contains("moved to the plan night, [item bb22](../../items/02-fix-the-lamp-bb22.md)"),
        "{door}"
    );
    let log = place.read("shifts/night/inbox/snag-log.md");
    assert!(
        log.contains("[item bb22](../items/02-fix-the-lamp-bb22.md)"),
        "{log}"
    );
}

#[test]
fn a_finding_kept_twice_is_one_draft_linked_both_ways() {
    let place = Place::new("draft");
    let id = place.open()[0][0].clone();
    let mut windows: Vec<_> = (0..2)
        .map(|_| place.command(&["snag", "draft", &id]).spawn().unwrap())
        .collect();
    for window in &mut windows {
        assert!(window.wait().unwrap().success());
    }
    let drafts: Vec<PathBuf> = std::fs::read_dir(place.at("staging/drafts"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(drafts.len(), 1, "{drafts:?}");
    let draft = std::fs::read_to_string(&drafts[0]).unwrap();
    assert!(
        draft.contains(&format!(
            "from: [Snags of night, finding {id}](../../shifts/night/inbox/snags/the-lamp-of-item-2-flickers-"
        )),
        "{draft}"
    );
    assert!(
        draft.contains("see [the log](../../shifts/night/receipts/02-lamp-bb22.md)"),
        "{draft}"
    );
    let name = drafts[0]
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let lamp = place.snag("shifts/night/inbox", "the-lamp-of-item-2-flickers-");
    assert!(
        lamp.contains(&format!("kept for later as the draft [The lamp of item 2 flickers](../../../../staging/drafts/{name})")),
        "{lamp}"
    );
    assert_eq!(place.open().len(), 2);
}

#[test]
fn an_id_read_before_the_bullets_got_files_still_names_its_finding() {
    let place = Place::new("ids-from-before");
    let open = place.open();
    let id_of = |title: &str| {
        let row = open.iter().find(|row| row[4].contains(title));
        row.unwrap()[0].clone()
    };
    let (door, lamp) = (id_of("door sticks"), id_of("flickers"));
    let (code, out) = place.ns(&["snag", "close", &door, "--as", "ignored"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        !place.open().iter().any(|row| row[0] == lamp),
        "it has a file"
    );

    let (code, first) = place.ns(&["snag", "draft", &lamp]);
    assert_eq!(code, 0, "{first}");
    let (code, again) = place.ns(&["snag", "draft", &lamp]);
    assert_eq!(
        (code, &again),
        (0, &first),
        "asked twice, there is one draft"
    );
    let (code, out) = place.ns(&["snag", "close", &door, "--as", "ignored"]);
    assert_eq!(code, 1, "a closed one is open no more: {out}");
}

#[test]
fn a_log_with_a_damaged_byte_hides_no_finding() {
    let place = Place::new("damaged");
    let log = place.at("inbox/snag-log.md");
    let mut bytes = std::fs::read(&log).unwrap();
    bytes.extend(b"- Written half \xe2\x80 through \xc2\xb7 seen\n");
    std::fs::write(&log, bytes).unwrap();
    let titles: Vec<String> = place.open().into_iter().map(|c| c[4].clone()).collect();
    assert_eq!(titles.len(), 4, "{titles:?}");
    assert!(titles[3].starts_with("Written half"), "{titles:?}");
}

#[test]
fn a_finding_whose_log_cannot_be_written_leaves_no_draft_behind() {
    let place = Place::new("damaged-draft");
    let log = place.at("inbox/snag-log.md");
    let whole = std::fs::read(&log).unwrap();
    let mut damaged = whole.clone();
    damaged.extend(b"- Written half \xe2\x80 through\n");
    std::fs::write(&log, &damaged).unwrap();
    let id = place.open()[2][0].clone();
    let drafts = || std::fs::read_dir(place.at("staging/drafts")).map_or(0, Iterator::count);
    assert_ne!(place.ns(&["snag", "draft", &id]).0, 0);
    assert_eq!(drafts(), 0);
    assert_eq!(std::fs::read(&log).unwrap(), damaged);
    std::fs::write(&log, &whole).unwrap();
    assert_eq!(place.ns(&["snag", "draft", &id]).0, 0);
    assert_eq!(drafts(), 1);
    // The draft was written and the shift's computer went off before its bullet was settled.
    std::fs::remove_dir_all(place.at("inbox/snags")).unwrap();
    std::fs::write(&log, &whole).unwrap();
    assert_eq!(place.ns(&["snag", "draft", &id]).0, 0);
    assert_eq!(drafts(), 1);
    assert_eq!(place.open().len(), 2);
}

#[test]
fn two_agents_that_add_at_once_both_have_their_snag() {
    let place = Place::new("at-once");
    let mut adding: Vec<_> = (0..6)
        .map(|n| {
            let found = format!("Pipe {n} leaks");
            let mut command = place.command(&["snag", "add", &found, "--item", "bb22"]);
            command.env("NIGHTSHIFT_SHIFT", "night").spawn().unwrap()
        })
        .collect();
    for one in &mut adding {
        assert!(one.wait().unwrap().success());
    }
    let open = place.open();
    let log = place.read("shifts/night/inbox/snag-log.md");
    for n in 0..6 {
        let title = format!("Pipe {n} leaks");
        let row = open.iter().find(|row| row[4] == title).expect("it is open");
        assert_eq!((&*row[1], &*row[2]), ("night", "2. Fix the lamp."));
        assert_eq!(log.matches(&format!("| [{title}](snags/")).count(), 1);
    }
    // Reported again, it is the snag there is.
    let mut again = place.command(&["snag", "add", "Pipe 0 leaks", "--item", "2"]);
    assert!(again
        .env("NIGHTSHIFT_SHIFT", "night")
        .status()
        .unwrap()
        .success());
    assert_eq!(place.open().len(), open.len());
}

#[test]
fn a_snag_is_added_settled_and_a_wrong_item_adds_nothing() {
    let place = Place::new("add");
    let add = |args: &[&str]| {
        let args = [&["snag", "add"], args].concat();
        let mut command = place.command(&args);
        let out = command.env("NIGHTSHIFT_SHIFT", "night").output().unwrap();
        (
            out.status.code().unwrap(),
            String::from_utf8(out.stdout).unwrap(),
        )
    };
    let (code, said) = add(&["A tap drips", "--as", "fixed", "--note", "abc1234"]);
    assert_eq!(code, 0, "{said}");
    let path = said.trim().rsplit(' ').next().unwrap();
    assert!(place.root.join("project").join(path).is_file(), "{said}");
    let tap = place.snag("shifts/night/inbox", "a-tap-drips-");
    assert!(
        tap.contains("status: fixed\n") && tap.contains("fixed in abc1234"),
        "{tap}"
    );
    let before = place.open().len();
    assert_eq!(add(&["Another", "--item", "9"]).0, 1);
    assert_eq!(add(&["Another", "--note", "why"]).0, 2);
    assert_eq!(add(&[]).0, 2);
    assert_eq!(place.open().len(), before);

    // An item whose title has no number is found by its name.
    let list = place.read("shifts/night/punch-list.md");
    let list = list.replace("2. Fix the lamp.", "Fix the lamp.");
    place.file("shifts/night/punch-list.md", &list);
    assert_eq!(add(&["Wax on the floor", "--item", "bb22"]).0, 0);
    let open = place.open();
    let wax = open.iter().find(|row| row[4] == "Wax on the floor");
    assert_eq!(wax.expect("it is open")[2], "Fix the lamp.");
}

#[test]
fn a_bug_found_in_an_ordinary_conversation_is_the_projects() {
    let place = Place::new("ordinary");
    place.file("shifts/night/runtime/.shift-armed", "");
    place.file("shifts/night/runtime/.shift-session", "s-night\n");
    let add = |found: &str, conversation: &str| {
        let args = ["snag", "add", found, "--conversation", conversation];
        assert_eq!(place.ns(&args).0, 0);
    };
    add("The bell is late", "s-other");
    add("The rope is short", "s-night");
    let open = place.open();
    let shift_of = |title: &str| {
        let row = open.iter().find(|row| row[4] == title);
        row.expect("it is open")[1].clone()
    };
    assert_eq!(shift_of("The bell is late"), "");
    assert_eq!(shift_of("The rope is short"), "night");
}

/// A line typed into the log names its item by the item's id, or by nothing at all: it keeps the item
/// all the same, also once that item is closed.
#[test]
fn a_typed_finding_keeps_the_item_it_was_found_on() {
    let place = Place::new("item");
    let today = String::from_utf8(
        Command::new("date")
            .arg("+%Y-%m-%d")
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    let today = today.trim();
    let log = place.read("shifts/night/inbox/snag-log.md");
    place.file(
        "shifts/night/inbox/snag-log.md",
        &format!("{log}- Item aa11 · The paint runs · on the left wall · {today}\n- The switch is loose · {today}\n"),
    );
    place.file(
        "shifts/night/receipts/02-lamp-bb22.md",
        "# 2. Fix the lamp\n\n## What was delivered\n\nThe lamp is steady.\n",
    );
    let (code, out) = place.ns(&["tick", "bb22", "--shift", "night"]);
    assert_eq!(code, 0, "{out}");
    let paint = place.snag("shifts/night/inbox", "the-paint-runs");
    assert!(paint.contains("\nitem: Item 1 — Paint.\n"), "{paint}");
    let switch = place.snag("shifts/night/inbox", "the-switch-is-loose");
    assert!(
        switch.contains("\nitem: Item 2 — Fix the lamp.\n"),
        "{switch}"
    );
}
