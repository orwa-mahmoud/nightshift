//! Putting a decision off through the real command: its question waits as one draft, its default
//! stays, and the two link to each other.

use std::path::{Path, PathBuf};
use std::process::Command;

use nightshift_domain::nav::without;

mod lists;

struct Place {
    root: PathBuf,
}

const ASKED: &str = "---\nkind: decision\nrun: night\nstatus: open\npriority: high\ntags: docs, privacy\ncreated: 2026-12-13 10:00 (UTC+04:00)\n---\n# Keep the old names?\n\nThe folders are read by [one script](../../receipts/01-names-aa11.md).\n\n- Keep them.\n- Rename them and the script.\n\n**Default:** keep them.\n**Rollback:** rename later.\n";

impl Place {
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("nightshift-put-off-{name}-{}", std::process::id()));
        if root.exists() {
            std::fs::remove_dir_all(&root).unwrap();
        }
        let place = Self { root };
        place.file("state-version", "5\n");
        place.file(
            "shifts/night/punch-list.md",
            "# Punch List — night\n\n## Items\n",
        );
        place.file("shifts/night/receipts/01-names-aa11.md", "# 1. Names\n");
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
        without(&lists::read_record(self.at(rel)).unwrap())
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
        command
    }

    fn done(&self, args: &[&str]) -> String {
        let out = self.command(args).output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(
            out.status.success(),
            "{args:?}: {said}{}",
            String::from_utf8_lossy(&out.stderr)
        );
        said
    }

    fn drafts(&self) -> Vec<String> {
        std::fs::read_dir(self.at("staging/drafts")).map_or_else(
            |_| Vec::new(),
            |entries| {
                entries
                    .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                    .collect()
            },
        )
    }
}

#[test]
fn a_decision_put_off_waits_as_one_draft_and_keeps_its_default() {
    let place = Place::new("one");
    let file = "shifts/night/inbox/decisions/keep-the-old-names-ab12.md";
    place.file(file, ASKED);
    let mut windows: Vec<_> = (0..2)
        .map(|_| {
            place
                .command(&["decide", "ab12", "later", "--by", "Mina"])
                .spawn()
                .unwrap()
        })
        .collect();
    for window in &mut windows {
        assert!(window.wait().unwrap().success());
    }
    let drafts = place.drafts();
    assert_eq!(drafts.len(), 1, "{drafts:?}");

    let draft = place.read(&format!("staging/drafts/{}", drafts[0]));
    assert!(
        draft.contains("priority: high\ntags: docs, privacy\nfrom: [Keep the old names?](../../shifts/night/inbox/decisions/keep-the-old-names-ab12.md)\n"),
        "{draft}"
    );
    assert!(
        draft.ends_with("# Keep the old names?\n\nThe folders are read by [one script](../../shifts/night/receipts/01-names-aa11.md).\n\n- Keep them.\n- Rename them and the script.\n\n**Default:** keep them.\n**Rollback:** rename later.\n"),
        "{draft}"
    );
    let answered = place.read(file);
    assert!(
        answered.contains("status: later\nby:") || answered.contains("status: later\npriority")
    );
    assert_eq!(answered.matches("## Answer").count(), 1, "{answered}");
    assert!(
        answered.contains(&format!("The default stays in force: keep them.\n\nPut off into the draft [Keep the old names?](../../../../staging/drafts/{}).", drafts[0])),
        "{answered}"
    );
    assert!(place
        .read("staging/drafting-table.md")
        .contains("| [Keep the old names?]("));
    assert!(!place.done(&["decide", "ab12", "wait"]).contains("waiting"));

    // Another answer after it stands beside it, and the draft is still the only one.
    place.done(&["decide", "ab12", "approve", "--by", "Mina"]);
    assert_eq!(place.drafts().len(), 1);
}

#[test]
fn a_follow_up_item_carries_the_question_and_its_default() {
    let place = Place::new("follow");
    place.file(
        "shifts/night/inbox/decisions/keep-the-old-names-ab12.md",
        ASKED,
    );
    place.done(&[
        "decide",
        "ab12",
        "follow-up",
        "--plan",
        "Tidy names",
        "--by",
        "Mina",
    ]);
    let plan = place.read("plans/tidy-names/punch-list.md");
    let item = plan.split("- [ ] **Keep the old names?**").nth(1).unwrap();
    for line in [
        "[one script](../../shifts/night/receipts/01-names-aa11.md)",
        "  - Rename them and the script.",
        "**Default:** keep them.",
        "  - Decision: [ab12](../../shifts/night/inbox/decisions/keep-the-old-names-ab12.md)",
    ] {
        assert!(item.contains(line), "{line} is not in\n{item}");
    }
}

#[test]
fn a_live_question_put_off_after_its_default_shipped_still_tells_the_shift() {
    let place = Place::new("live");
    place.file(
        "shifts/night/inbox/decisions/keep-the-old-names-ab12.md",
        &ASKED.replace(
            "status: open\n",
            "status: open\nask-until: 1700000600\non-timeout: default\nask-state: applied\n",
        ),
    );
    place.done(&[
        "decide",
        "ab12",
        "later",
        "--by",
        "Mina",
        "--submission",
        "press-1",
    ]);
    let told = place.read("shifts/night/inbox/messages.md");
    assert!(told.contains("your default stands"), "{told}");
    assert_eq!(place.drafts().len(), 1);
}
