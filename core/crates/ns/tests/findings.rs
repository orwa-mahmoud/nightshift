//! Open findings through the real command: found among many closed ones, closed in their log, and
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
    let before = place.read("shifts/night/inbox/snag-log.md");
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
    let after = place.read("shifts/night/inbox/snag-log.md");
    let added = after.lines().last().unwrap();
    assert!(
        added.starts_with(
            "- A door sticks · only at night · 2026-12-11 · ignored: It is an old door. · 20"
        ),
        "{added}"
    );
    assert_eq!(before.lines().count(), after.lines().count());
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
    let log = place.read("shifts/night/inbox/snag-log.md");
    assert!(
        log.contains(
            "· answered: moved to the plan night, [item bb22](../items/02-fix-the-lamp-bb22.md) · 20"
        ),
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
            "from: [Snag log of night, finding {id}](../../shifts/night/inbox/snag-log.md)"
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
    let log = place.read("shifts/night/inbox/snag-log.md");
    assert!(
        log.contains(&format!("· answered: kept for later as the draft [The lamp of item 2 flickers](../../../staging/drafts/{name}) · 20")),
        "{log}"
    );
    assert_eq!(place.open().len(), 2);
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
    // The draft was written and the shift's computer went off before its bullet was.
    std::fs::write(&log, &whole).unwrap();
    assert_eq!(place.ns(&["snag", "draft", &id]).0, 0);
    assert_eq!(drafts(), 1);
    assert_eq!(place.open().len(), 2);
}
