//! `ns plan`: a waiting plan renamed with all that is its own, duplicated under ids of its own, and
//! deleted with its open items kept as drafts.

use std::path::{Path, PathBuf};
use std::process::Command;

struct Place(PathBuf);

impl Drop for Place {
    fn drop(&mut self) {
        if let Err(e) = std::fs::remove_dir_all(&self.0) {
            eprintln!("{} stayed: {e}", self.0.display());
        }
    }
}

const PLAN: &str = "# Punch List — Later\n\nBe careful.\n\n## Items\n\n- [ ] **1. Lamp.** <!-- id: aa11 -->\n  - See [the sketch](../../inbox/sketch.md).\n- [ ] **2. Door.** <!-- id: bb22 -->\n";
const SCHEDULE: &str = "schedules/morning-wxyz.md";

impl Place {
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("nightshift-plan-{name}-{}", std::process::id()));
        let place = Self(root);
        place.file("state-version", "4\n");
        place.file("plans/later/punch-list.md", PLAN);
        place.file("plans/later/.plan-id", "id=0011223344556677\n");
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
        let plugin = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift");
        let out = Command::new(env!("CARGO_BIN_EXE_ns"))
            .arg("plan")
            .args(args)
            .arg("--project")
            .arg(self.0.join("project"))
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
        "id=0011223344556677\n"
    );
    assert_eq!(
        place.read("plans/bright-house/punch-list.md"),
        PLAN.replace("Later", "Bright house")
    );
    assert!(place.read(SCHEDULE).contains("plan: Bright house\n"));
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
    assert!(!place
        .read("plans/later-too/.plan-id")
        .contains("id=0011223344556677\n"));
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
