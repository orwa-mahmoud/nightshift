//! The way between records, walked by the links alone: from a decision to its receipt and back,
//! while the work waits, runs and is filed.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Place {
    root: PathBuf,
}

fn said(out: &Output) -> (i32, String) {
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.code().unwrap_or(-1), text)
}

fn decision(title: &str, status: &str, day: &str) -> String {
    format!("---\nkind: decision\nstatus: {status}\nby:\ncreated: 2026-09-{day} 10:00\nanswered:\n---\n# {title}\n\nWords.\n\nDefault: yes.\n")
}

impl Place {
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("nightshift-trail-{name}-{}", std::process::id()));
        if root.exists() {
            std::fs::remove_dir_all(&root).unwrap();
        }
        let place = Self { root };
        place.file("state-version", "4\n");
        place
    }

    fn state(&self) -> PathBuf {
        self.root.join("project/.nightshift")
    }

    fn file(&self, rel: &str, text: &str) {
        let file = self.state().join(rel);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }

    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.state().join(rel)).unwrap()
    }

    fn done_in(&self, run: &str, args: &[&str]) -> String {
        let plugin = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift");
        let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
        command
            .args(args)
            .arg("--project")
            .arg(self.root.join("project"))
            .env("NIGHTSHIFT_PLUGIN_ROOT", plugin)
            .env("HOME", self.root.join("home"))
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env_remove("NIGHTSHIFT_SHIFT");
        if !run.is_empty() {
            command.env("NIGHTSHIFT_SHIFT", run);
        }
        let (code, out) = said(&command.output().unwrap());
        assert_eq!(code, 0, "{args:?}: {out}");
        out
    }

    fn done(&self, args: &[&str]) -> String {
        self.done_in("", args)
    }

    fn git(&self, args: &[&str]) {
        let out = Command::new("git")
            .arg("-C")
            .arg(self.root.join("project"))
            .args(["-c", "user.name=T", "-c", "user.email=t@example.invalid"])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {}", said(&out).1);
    }

    /// Every record of the project that people read.
    fn pages(&self) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let mut stack = vec![self.state()];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                if path.is_dir() {
                    if name != "run" && name != "worktrees" && name != ".git" {
                        stack.push(path);
                    }
                } else if path.extension().is_some_and(|e| e == "md") {
                    out.push(path);
                }
            }
        }
        out.sort();
        out
    }

    /// Every link of every page opens.
    fn every_link_opens(&self) {
        for page in self.pages() {
            for (_, file) in links(&page) {
                assert!(
                    file.exists(),
                    "{} links to {}",
                    page.display(),
                    file.display()
                );
            }
        }
    }

    /// The file the link called `label` opens from `page`.
    fn follow(page: &Path, label: &str) -> PathBuf {
        let found = links(page);
        found
            .iter()
            .find(|(said, _)| said.starts_with(label))
            .map_or_else(
                || panic!("no {label} link in {}: {found:?}", page.display()),
                |(_, file)| file.canonicalize().unwrap(),
            )
    }

    fn only(&self, dir: &str, starts: &str) -> PathBuf {
        std::fs::read_dir(self.state().join(dir))
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| p.file_name().unwrap().to_string_lossy().starts_with(starts))
            .unwrap_or_else(|| panic!("no {starts} in {dir}"))
            .canonicalize()
            .unwrap()
    }
}

/// The links of a page: what each says, and the file it names.
fn links(page: &Path) -> Vec<(String, PathBuf)> {
    let text = std::fs::read_to_string(page).unwrap();
    let mut out = Vec::new();
    let mut fenced = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        }
        if fenced {
            continue;
        }
        let mut rest = line;
        while let Some(at) = rest.find("](") {
            let label = rest[..at].rsplit('[').next().unwrap_or_default().to_owned();
            rest = &rest[at + 2..];
            let Some(end) = rest.find(')') else { break };
            let target = rest[..end].split('#').next().unwrap_or_default();
            if !target.is_empty() && !target.contains("://") && !target.starts_with('`') {
                out.push((
                    label,
                    page.parent().unwrap().join(target.replace("%20", " ")),
                ));
            }
            rest = &rest[end..];
        }
    }
    out
}

/// A decision whose draft waits in the plan "Morning work": the decision's file name.
fn planned(place: &Place) -> &'static str {
    let name = "keep-the-old-names-abcd.md";
    place.file(
        &format!("inbox/decisions/{name}"),
        &decision("Keep the old names?", "open", "02"),
    );
    let out = place.done(&[
        "draft",
        "new",
        "--title",
        "Rename the folders",
        "--from",
        &format!("[Keep the old names?](../../inbox/decisions/{name})"),
    ]);
    let id = out.split(' ').nth(2).unwrap().to_owned();
    place.done(&["draft", "plan", &id, "--plan", "Morning work"]);
    name
}

#[test]
fn the_way_from_a_decision_to_its_receipt_and_back_holds_until_after_filing() {
    let place = Place::new("way");
    std::fs::create_dir_all(place.root.join("project")).unwrap();
    place.git(&["init", "-q"]);
    place.git(&["commit", "-q", "--allow-empty", "-m", "start"]);
    let name = planned(&place);
    let at = |rel: &str| place.state().join(rel).canonicalize().unwrap();
    let asked = at(&format!("inbox/decisions/{name}"));

    let draft = Place::follow(&asked, "Draft");
    assert_eq!(draft, place.only("staging/drafts", "rename-the-folders-"));
    assert_eq!(Place::follow(&draft, "Decision"), asked);
    let plan = at("plans/morning-work/punch-list.md");
    assert_eq!(Place::follow(&asked, "In Morning work"), plan);
    assert_eq!(Place::follow(&plan, &file_id(&draft)), draft);
    place.every_link_opens();

    // The plan becomes a run: the same links open its punch list.
    place.done(&["start-shift", "--plan", "Morning work", "--host", "claude"]);
    let list = at("shifts/morning-work/punch-list.md");
    for page in [&asked, &draft] {
        assert_eq!(Place::follow(page, "In Morning work"), list);
    }
    assert_eq!(Place::follow(&list, &file_id(&draft)), draft);
    place.every_link_opens();

    // The item is ticked and has its receipt.
    let text = std::fs::read_to_string(&list).unwrap();
    let item = text
        .lines()
        .find_map(|l| l.strip_prefix("- [ ] ")?.split("id: ").nth(1)?.get(..4))
        .unwrap()
        .to_owned();
    std::fs::write(&list, text.replace("- [ ] ", "- [x] ")).unwrap();
    place.file(
        &format!("shifts/morning-work/receipts/01-rename-the-folders-{item}.md"),
        "# 1. Rename the folders\n\n## What was delivered\n\n- The folders.\n",
    );
    place.done(&["pages"]);
    let receipt = Place::follow(&asked, "Receipt");
    assert_eq!(receipt, place.only("shifts/morning-work/receipts", "01-"));
    for (label, file) in [("Item", &list), ("Draft", &draft), ("Decision", &asked)] {
        assert_eq!(Place::follow(&receipt, label), *file);
    }
    place.every_link_opens();

    // The run is filed, and nothing is left where it was.
    place.file(
        "shifts/morning-work/runtime/.ended",
        "shiftName=Morning work\n",
    );
    place.done(&["archive-receipts", "--shift", "morning-work"]);
    assert!(!receipt.exists(), "{}", receipt.display());
    let filed = Place::follow(&asked, "Receipt");
    assert!(
        filed.components().any(|c| c.as_os_str() == "archive"),
        "{filed:?}"
    );
    assert_eq!(Place::follow(&filed, "Decision"), asked);
    assert_eq!(Place::follow(&filed, "Draft"), draft);
    let filed_list = Place::follow(&draft, "In Morning work");
    assert_eq!(Place::follow(&filed, "Item"), filed_list);
    assert!(std::fs::read_to_string(filed_list).unwrap().contains(&item));
    place.every_link_opens();
}

fn file_id(file: &Path) -> String {
    let stem = file.file_stem().unwrap().to_string_lossy().into_owned();
    stem.rsplit('-').next().unwrap().to_owned()
}

#[test]
fn neighbours_are_the_open_ones_in_the_order_of_the_page() {
    let place = Place::new("beside");
    for (name, title, day) in [
        ("first-aaa1", "First?", "01"),
        ("second-aaa2", "Second?", "02"),
        ("third-aaa3", "Third?", "03"),
    ] {
        place.file(
            &format!("inbox/decisions/{name}.md"),
            &decision(title, "open", day),
        );
    }
    place.done(&["pages"]);
    let at = |name: &str| {
        place
            .state()
            .join("inbox/decisions")
            .join(name)
            .canonicalize()
            .unwrap()
    };
    let (first, second, third) = (
        at("first-aaa1.md"),
        at("second-aaa2.md"),
        at("third-aaa3.md"),
    );
    assert_eq!(Place::follow(&third, "next decision"), second);
    assert_eq!(Place::follow(&second, "← previous decision"), third);
    assert_eq!(Place::follow(&second, "next decision"), first);

    // Once answered, no open one leads to it, and it still opens its index.
    place.done(&["decide", "aaa2", "approve", "--by", "Mina"]);
    assert_eq!(Place::follow(&third, "next decision"), first);
    assert_eq!(links(&second).len(), 1, "{:?}", links(&second));
    assert_eq!(
        Place::follow(&second, "Index"),
        place.state().join("decisions.md").canonicalize().unwrap()
    );
    // The line is no part of what the decision says.
    let said = place.done(&["decide", "aaa2", "wait"]);
    assert!(!said.contains("nightshift:nav"), "{said}");
    place.every_link_opens();

    // A second pass finds nothing to write.
    let before: Vec<String> = place
        .pages()
        .iter()
        .map(|p| std::fs::read_to_string(p).unwrap())
        .collect();
    place.done(&["pages"]);
    let after: Vec<String> = place
        .pages()
        .iter()
        .map(|p| std::fs::read_to_string(p).unwrap())
        .collect();
    assert_eq!(before, after);
}

#[test]
fn a_new_record_in_a_shared_project_changes_no_other_record() {
    let place = Place::new("shared");
    std::fs::create_dir_all(place.root.join("project")).unwrap();
    place.git(&["init", "-q"]);
    let rules = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../plugins/nightshift/skills/nightshift/references/templates/gitignore.txt");
    let rules = std::fs::read_to_string(rules).unwrap();
    place.file(".gitignore", &rules.replace("#!/staging", "!/staging"));
    for (name, title, day) in [
        ("first-aaa1", "First?", "01"),
        ("second-aaa2", "Second?", "02"),
    ] {
        place.file(
            &format!("shifts/night/inbox/decisions/{name}.md"),
            &decision(title, "open", day),
        );
    }
    place.done(&["draft", "new", "--title", "One"]);
    place.done(&["pages"]);
    place.git(&["add", "-A"]);
    place.git(&["commit", "-q", "-m", "records"]);

    place.file(
        "shifts/night/inbox/decisions/third-aaa3.md",
        &decision("Third?", "open", "03"),
    );
    place.done(&["draft", "new", "--title", "Two"]);
    place.done(&["pages"]);
    let out = Command::new("git")
        .arg("-C")
        .arg(place.root.join("project"))
        .args(["status", "--porcelain", "-uall"])
        .output()
        .unwrap();
    let changed: HashSet<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|l| l.contains("inbox/decisions/") || l.contains("staging/drafts/"))
        .map(|l| l[..2].trim().to_owned())
        .collect();
    assert_eq!(
        changed,
        HashSet::from(["??".to_owned()]),
        "{}",
        said(&out).1
    );
    assert!(place
        .read("shifts/night/inbox/decisions/third-aaa3.md")
        .contains("[Index](../../../../decisions.md)\n"));
}
