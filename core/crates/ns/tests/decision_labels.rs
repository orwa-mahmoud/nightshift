//! A decision's priority and tags, from the bullet that parks it to the pages that list it, through
//! the real command.

use std::path::{Path, PathBuf};
use std::process::Command;

use nightshift_domain::nav::without;

mod lists;

struct Place {
    root: PathBuf,
}

impl Place {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "nightshift-decision-labels-{name}-{}",
            std::process::id()
        ));
        if root.exists() {
            std::fs::remove_dir_all(&root).unwrap();
        }
        let place = Self { root };
        place.file("state-version", "5\n");
        place.file("shifts/night/punch-list.md", "# Punch List\n\n## Items\n");
        place
    }

    fn file(&self, rel: &str, text: &str) {
        let file = self.root.join("project/.nightshift").join(rel);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        lists::write_record(file, text).unwrap();
    }

    fn read(&self, rel: &str) -> String {
        lists::read_record(self.root.join("project/.nightshift").join(rel)).unwrap()
    }

    fn ns(&self, args: &[&str]) -> (i32, String) {
        let plugin = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift");
        let out = Command::new(env!("CARGO_BIN_EXE_ns"))
            .args(args)
            .arg("--project")
            .arg(self.root.join("project"))
            .env("NIGHTSHIFT_PLUGIN_ROOT", plugin)
            .env_remove("CLAUDE_PROJECT_DIR")
            .env("NIGHTSHIFT_SHIFT", "night")
            .env("HOME", &self.root)
            .env("USERPROFILE", &self.root)
            .env("XDG_CONFIG_HOME", self.root.join("config"))
            .env("APPDATA", self.root.join("config"))
            .output()
            .unwrap();
        (
            out.status.code().unwrap_or(-1),
            String::from_utf8(out.stdout).unwrap() + &String::from_utf8(out.stderr).unwrap(),
        )
    }

    /// The decisions parked, each as its file's name and text.
    fn decisions(&self) -> Vec<(String, String)> {
        let dir = self
            .root
            .join("project/.nightshift/shifts/night/inbox/decisions");
        let mut all: Vec<(String, String)> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .map(|p| {
                (
                    p.file_stem().unwrap().to_string_lossy().into_owned(),
                    without(&std::fs::read_to_string(&p).unwrap()),
                )
            })
            .collect();
        all.sort();
        all
    }

    /// The titles and the priorities a page lists, in its order.
    fn listed(&self, page: &str) -> Vec<(String, String)> {
        self.read(page)
            .lines()
            .filter(|l| l.starts_with("| ["))
            .map(|l| {
                let cells: Vec<&str> = l.split(" | ").collect();
                let title = cells[0]
                    .trim_start_matches("| [")
                    .split("](")
                    .next()
                    .unwrap();
                (title.to_owned(), cells[1].to_owned())
            })
            .collect()
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
fn parked_decisions_are_listed_by_priority_and_a_label_can_be_changed_later() {
    let place = Place::new("listed");
    place.file(
        "shifts/night/inbox/parking-lot.md",
        "# Parking lot\n\n---\n\n\
         - Keep the old name · Rename it now or later? · later\n\
         - Drop the cache · priority: low · Is it worth its memory? · keep it\n\
         - Hash the tokens · Are they readable in the log? · priority: Critical · tags: Security, privacy\n",
    );
    assert_eq!(place.ns(&["pages"]).0, 0);
    let order = [
        ("Hash the tokens".to_owned(), "Critical".to_owned()),
        ("Drop the cache".to_owned(), "Low".to_owned()),
        ("Keep the old name".to_owned(), String::new()),
    ];
    assert_eq!(place.listed("decisions.md"), order);
    assert_eq!(place.listed("shifts/night/inbox/parking-lot.md"), order);

    let all = place.decisions();
    let hash = all.iter().find(|d| d.0.starts_with("hash")).unwrap();
    // The catalog's key is kept for a name it holds, and a tag it does not hold as it was written.
    assert!(
        hash.1
            .contains("\npriority: critical\ntags: security, privacy\n"),
        "{}",
        hash.1
    );
    assert!(
        hash.1
            .contains("# Hash the tokens\n\nAre they readable in the log?\n"),
        "{}",
        hash.1
    );

    let keep = all.iter().find(|d| d.0.starts_with("keep")).unwrap();
    let id = keep.0.rsplit('-').next().unwrap().to_owned();
    assert_eq!(
        place.ns(&["decide", &id, "label", "--priority", "high"]).0,
        0
    );
    let titles: Vec<String> = place
        .listed("decisions.md")
        .into_iter()
        .map(|d| d.0)
        .collect();
    assert_eq!(
        titles,
        ["Hash the tokens", "Keep the old name", "Drop the cache"]
    );

    let (code, said) = place.ns(&["decide", &id, "label", "--priority", "soonish"]);
    assert_eq!(code, 1);
    assert!(
        said.contains("priorities: critical, high, medium, low"),
        "{said}"
    );
    assert_eq!(
        place
            .ns(&["decide", &id, "label", "--priority", "", "--tags", "docs"])
            .0,
        0
    );
    let now = place.decisions();
    let keep = now.iter().find(|d| d.0.starts_with("keep")).unwrap();
    assert!(
        keep.1.contains("priority:\ntags: docs\n") && keep.1.contains("status: open\n"),
        "{}",
        keep.1
    );
}

#[test]
fn a_page_without_priorities_has_no_column_for_them_and_an_old_heading_is_shown_short() {
    let place = Place::new("plain");
    let record = "---\nkind: decision\nrun: night\nitem: Item 25 — Setup.\nstatus: open\ncreated: 2026-12-13 10:00 (UTC+04:00)\n---\n# Item 25\n\ndoes deleting a chat delete its files? · yes\n";
    place.file("shifts/night/inbox/decisions/item-25-g26t.md", record);
    assert_eq!(place.ns(&["pages"]).0, 0);
    let page = place.read("decisions.md");
    assert!(page.contains("| Decision | Shift | Status |"), "{page}");
    assert!(
        page.contains("| [Does deleting a chat delete its files?]("),
        "{page}"
    );
    assert_eq!(
        without(&place.read("shifts/night/inbox/decisions/item-25-g26t.md")),
        record
    );
}
