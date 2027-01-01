//! Drafts through the real command: typed in the table, written by `ns draft`, put into a plan and
//! taken out of the list.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use nightshift_domain::nav::without;

mod lists;

struct Place {
    root: PathBuf,
}

const TABLE: &str = "# Drafting Table

> A staging file, not the enforced list. The clock-out gate reads only `punch-list.md` — nothing
> here is gated.

Ask Mina before starting any of these.

```text
- [ ] **1. <title>.**
```

---

Staged in September. Record the versions with every result.

- [ ] **1. Test native Windows.**
  - One real shift, then
    kill the session. See [the handover](../archive/old/handover.md).
  - Priority: High
  - Verify: a recorded result.

- [x] **2. Already done.**

---

- **A place for ideas.** Give the table a section
  of its own.
";

impl Place {
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("nightshift-drafts-{name}-{}", std::process::id()));
        if root.exists() {
            std::fs::remove_dir_all(&root).unwrap();
        }
        let place = Self { root };
        place.file("state-version", "5\n");
        place.file("archive/old/handover.md", "# Handover\n");
        place
    }

    fn state(&self) -> PathBuf {
        self.root.join("project/.nightshift")
    }

    fn file(&self, rel: &str, text: &str) {
        let file = self.state().join(rel);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        lists::write_record(file, text).unwrap();
    }

    fn read(&self, rel: &str) -> String {
        lists::read_record(self.state().join(rel)).unwrap()
    }

    fn command(&self, args: &[&str]) -> Command {
        let plugin = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift");
        let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
        command
            .args(args)
            .arg("--project")
            .arg(self.root.join("project"))
            .env("NIGHTSHIFT_PLUGIN_ROOT", plugin)
            .env_remove("CLAUDE_PROJECT_DIR")
            .env_remove("NIGHTSHIFT_SHIFT")
            .env("HOME", &self.root)
            .env("USERPROFILE", &self.root)
            .env("XDG_CONFIG_HOME", self.root.join("config"))
            .env("APPDATA", self.root.join("config"));
        command
    }

    fn ns(&self, args: &[&str]) -> (i32, String) {
        said(&self.command(args).output().unwrap())
    }

    fn done(&self, args: &[&str]) -> String {
        let (code, out) = self.ns(args);
        assert_eq!(code, 0, "{args:?}: {out}");
        out
    }

    /// A new draft's id.
    fn draft(&self, args: &[&str]) -> String {
        let mut all = vec!["draft", "new"];
        all.extend_from_slice(args);
        self.done(&all).split(' ').nth(2).unwrap().to_owned()
    }

    /// The open drafts as `ns draft list` prints them: id, kind, priority and title.
    fn list(&self) -> Vec<[String; 4]> {
        self.done(&["draft", "list"])
            .lines()
            .map(|l| {
                let c: Vec<&str> = l.split('\t').collect();
                [c[0], c[1], c[2], c[4]].map(str::to_owned)
            })
            .collect()
    }

    fn titles(&self) -> Vec<String> {
        self.list().into_iter().map(|[.., title]| title).collect()
    }

    fn files(&self) -> Vec<(PathBuf, String)> {
        let mut all: Vec<_> = std::fs::read_dir(self.state().join("staging/drafts"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .map(|p| (p.clone(), without(&std::fs::read_to_string(p).unwrap())))
            .collect();
        all.sort();
        all
    }
}

fn said(out: &Output) -> (i32, String) {
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr),
    )
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
fn a_hand_written_table_becomes_files_and_loses_no_line() {
    let place = Place::new("import");
    place.file("staging/drafting-table.md", TABLE);
    // The first look at the list is enough: nobody has to know a command that moves the table.
    let list = place.list();
    assert_eq!(
        list.iter()
            .map(|[_, kind, priority, title]| (kind.as_str(), priority.as_str(), title.as_str()))
            .collect::<Vec<_>>(),
        [
            ("draft", "high", "Test native Windows"),
            ("idea", "", "A place for ideas")
        ]
    );
    let files = place.files();
    let windows = &files
        .iter()
        .find(|(p, _)| p.to_string_lossy().contains("windows"))
        .unwrap()
        .1;
    assert!(windows.ends_with("# Test native Windows\n\n- One real shift, then\n  kill the session. See [the handover](../../archive/old/handover.md).\n- Verify: a recorded result.\n"), "{windows}");

    let page = place.read("staging/drafting-table.md");
    for kept in [
        "Ask Mina before starting any of these.",
        "Staged in September. Record the versions with every result.",
        "- [x] **2. Already done.**",
    ] {
        assert!(page.contains(kept), "{kept} left the table:\n{page}");
    }
    assert!(
        !page.contains("A staging file, not the enforced list"),
        "{page}"
    );

    place.done(&["pages"]);
    assert_eq!(place.files(), files, "a second pass writes nothing");
    assert_eq!(place.read("staging/drafting-table.md"), page);

    // A line typed later joins the rest.
    place.file(
        "staging/drafting-table.md",
        &format!("{page}\n- [ ] Add a dark icon\n"),
    );
    place.done(&["draft", "list"]);
    place.done(&["pages"]);
    assert!(place.titles().contains(&"Add a dark icon".to_owned()));
}

#[test]
fn a_draft_is_ranked_changed_dropped_and_put_back() {
    let place = Place::new("changed");
    let low = place.draft(&["--title", "Trim the log", "--priority", "low"]);
    let plain = place.draft(&["--title", "Name the colours"]);
    place.draft(&[
        "--title",
        "Try a darker theme",
        "--kind",
        "idea",
        "--priority",
        "critical",
    ]);
    let high = place.draft(&[
        "--title",
        "Hash the tokens",
        "--priority",
        "High",
        "--tags",
        "security",
        "--after",
        &low,
    ]);
    let order = [
        "Hash the tokens",
        "Trim the log",
        "Name the colours",
        "Try a darker theme",
    ];
    assert_eq!(place.titles(), order);
    let page = place.read("staging/drafting-table.md");
    assert!(
        page.contains("| Draft | Priority | Tags | After | Date |"),
        "{page}"
    );
    assert!(
        page.contains("| High | Security | [Trim the log](drafts/trim-the-log-"),
        "{page}"
    );

    let (code, out) = place.ns(&["draft", "set", &low, "--after", &high]);
    assert_eq!(code, 1);
    assert!(out.contains(&format!("{low} → {high} → {low}")), "{out}");
    assert_eq!(
        place
            .ns(&["draft", "set", &plain, "--priority", "soonish"])
            .0,
        1
    );

    place.done(&["draft", "drop", &low, "--reason", "nobody reads it"]);
    assert!(!place.titles().contains(&"Trim the log".to_owned()));
    assert!(place
        .done(&["draft", "show", &low])
        .contains(" — nobody reads it\n"));
    place.done(&["draft", "reopen", &low]);
    assert_eq!(place.titles(), order);
    place.done(&[
        "draft",
        "set",
        &low,
        "--priority",
        "",
        "--title",
        "Trim the long log",
    ]);
    let changed = place.list().into_iter().find(|d| d[0] == low).unwrap();
    assert_eq!(
        (changed[2].as_str(), changed[3].as_str()),
        ("", "Trim the long log")
    );
}

#[test]
fn drafts_join_a_plan_that_is_started_for_them_whole_and_linked_both_ways() {
    let place = Place::new("planned");
    place.file("staging/drafting-table.md", TABLE);
    place.done(&["pages"]);
    let windows = place.list()[0][0].clone();
    let other = place.draft(&["--title", "Measure runs"]);
    place.done(&[
        "draft",
        "plan",
        &format!("{windows},{other}"),
        "--plan",
        "Next week",
    ]);
    let plan = place.read("plans/next-week/punch-list.md");
    let items = plan.split("## Items").nth(1).unwrap();
    assert!(
        items.contains("- [ ] **Test native Windows.** <!-- id: "),
        "{items}"
    );
    assert!(items.contains("  - One real shift, then\n    kill the session. See [the handover](../../archive/old/handover.md).\n  - Verify: a recorded result.\n  - Priority: High\n"), "{items}");
    assert!(items.find("Test native Windows").unwrap() < items.find("Measure runs").unwrap());
    let back = items
        .split("](../../staging/drafts/")
        .nth(1)
        .unwrap()
        .split(')')
        .next()
        .unwrap();
    let draft = place.read(&format!("staging/drafts/{back}"));
    assert!(
        draft.contains("status: planned\n")
            && draft
                .contains("plan: [Next week](../../plans/next-week/items/01-test-native-windows-"),
        "{draft}"
    );
    assert_eq!(place.titles(), ["A place for ideas"]);

    let (code, out) = place.ns(&["draft", "plan", &windows, "--plan", "Another"]);
    assert_eq!(code, 1);
    assert!(out.contains("is in [Next week]"), "{out}");
    assert!(!place.state().join("plans/another/contract.md").exists());
}

#[test]
fn a_draft_goes_back_on_the_list_only_when_its_plan_no_longer_holds_its_item() {
    let place = Place::new("held");
    let id = place.draft(&["--title", "Measure runs"]);
    place.done(&["draft", "plan", &id, "--plan", "Next week"]);
    let (code, out) = place.ns(&["draft", "reopen", &id]);
    assert_eq!(code, 1);
    assert!(
        out.contains("take the item out of Next week first"),
        "{out}"
    );
    assert_eq!(place.titles(), [] as [String; 0]);

    // Moved to another plan, it is that one the draft names and the owner is sent to.
    let list = place.read("plans/next-week/punch-list.md");
    let item = &nightshift_domain::punch::item_ids(&list)[0];
    place.done(&["plan-item", item, "--from", "Next week", "--to", "Later"]);
    let record = place.done(&["draft", "show", &id]);
    assert!(record.contains("[Later]("), "{record}");
    let (_, out) = place.ns(&["draft", "reopen", &id]);
    assert!(out.contains("take the item out of Later first"), "{out}");

    let list = place.read("plans/later/punch-list.md");
    let (above, _) = list.split_once("- [ ] **Measure runs.**").unwrap();
    place.file("plans/later/punch-list.md", above);
    place.done(&["draft", "reopen", &id]);
    assert_eq!(place.titles(), ["Measure runs"]);
}

#[test]
fn a_draft_with_a_damaged_byte_is_listed_and_never_written_over() {
    let place = Place::new("damaged");
    let id = place.draft(&["--title", "Measure runs", "--text", "Count them."]);
    let (file, _) = place.files().remove(0);
    let mut bytes = std::fs::read(&file).unwrap();
    bytes.extend_from_slice(b"caf\xe9\n");
    std::fs::write(&file, &bytes).unwrap();
    assert_eq!(place.titles(), ["Measure runs"]);
    let (code, out) = place.ns(&["draft", "drop", &id]);
    assert_eq!(code, 1, "{out}");
    let (code, out) = place.ns(&["draft", "plan", &id, "--plan", "Later"]);
    assert_eq!(code, 1, "{out}");
    assert!(!place.state().join("plans/later").exists(), "{out}");
    assert_eq!(std::fs::read(&file).unwrap(), bytes, "{out}");
}

#[test]
fn a_tag_its_catalog_lost_stays_while_another_is_added() {
    let place = Place::new("lost-tag");
    place.file(
        "staging/drafts/hash-the-tokens-hadj.md",
        "---\nkind: draft\nstatus: open\ntags: night-owl\ncreated: 2026-12-01 09:00:00 (UTC+04:00)\n---\n# Hash the tokens\n",
    );
    place.done(&["draft", "set", "hadj", "--tags", "night-owl, Security"]);
    assert!(place
        .read("staging/drafts/hash-the-tokens-hadj.md")
        .contains("tags: night-owl, security\n"));
    let (code, out) = place.ns(&["draft", "set", "hadj", "--tags", "night-owl, day-owl"]);
    assert_eq!(code, 1);
    assert!(out.contains("there is no tag named day-owl"), "{out}");
}

#[test]
fn drafts_go_straight_into_the_run_in_hand_when_asked() {
    let place = Place::new("in-hand");
    let id = place.draft(&["--title", "Fix the resolver"]);
    let (code, out) = place.ns(&["draft", "plan", &id, "--punch-list"]);
    assert_eq!(code, 1, "{out}");
    place.file(
        "shifts/night/punch-list.md",
        "# Punch List — night\n\n## Items\n",
    );
    place.done(&["draft", "plan", &id, "--punch-list"]);
    let list = place.read("shifts/night/punch-list.md");
    assert!(
        list.contains("- [ ] **Fix the resolver.** <!-- id: "),
        "{list}"
    );
    assert!(
        list.contains("](../../staging/drafts/fix-the-resolver-"),
        "{list}"
    );
    assert!(place
        .done(&["draft", "show", &id])
        .contains("plan: [shift night](../../shifts/night/items/01-fix-the-resolver-"));
}

#[test]
fn a_table_that_cannot_be_read_is_never_written_over() {
    let place = Place::new("unreadable");
    place.file("staging/drafting-table.md", "");
    let table = place.state().join("staging/drafting-table.md");
    let bytes = b"# Drafting table\n\n---\n\n- [ ] **Caf\xe9 menu**\n";
    std::fs::write(&table, bytes).unwrap();
    let (code, out) = place.ns(&["draft", "new", "--title", "Another"]);
    assert_ne!(code, 0, "{out}");
    assert!(out.contains("drafting-table.md"), "{out}");
    assert_eq!(std::fs::read(&table).unwrap(), bytes);
}

#[test]
fn sessions_that_add_drafts_at_once_all_keep_theirs() {
    let place = Place::new("at-once");
    let running: Vec<_> = (0..8)
        .map(|n| {
            place
                .command(&["draft", "new", "--title", &format!("Draft number {n}")])
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    for child in running {
        let (code, out) = said(&child.wait_with_output().unwrap());
        assert_eq!(code, 0, "{out}");
    }
    assert_eq!(place.titles().len(), 8);
    let page = place.read("staging/drafting-table.md");
    assert_eq!(
        page.lines().filter(|l| l.starts_with("| [")).count(),
        8,
        "{page}"
    );
}

#[test]
fn a_workspace_on_the_oldest_layout_keeps_its_table_and_is_told_how_to_move() {
    let place = Place::new("oldest");
    std::fs::remove_file(place.state().join("state-version")).unwrap();
    place.file("drafting-table.md", TABLE);
    place.file("punch-list.md", "# Punch List\n\n## Items\n");
    let (code, out) = place.ns(&["draft", "new", "--title", "Anything"]);
    assert_eq!(code, 1);
    assert!(out.contains("migrate-state"), "{out}");
    place.done(&["pages"]);
    assert_eq!(place.read("drafting-table.md"), TABLE);
}
