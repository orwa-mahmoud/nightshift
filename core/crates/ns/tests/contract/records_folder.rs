//! A project whose link names the folder its records are in, under another name in the project or
//! outside it: every command works in that folder, calls it by its own name, protects it as it does
//! the default one, and makes no default folder in the project. Git's answers for the records come
//! from the repository that holds them.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use serde_json::Value;

use nightshift_application::checkout::work_target::shift_worktree_current;
use nightshift_application::project::site::Site;
use nightshift_application::project::workspace::{keeper_of, owner_of, LINK_FILE};
use nightshift_application::receipt::receipts;
use nightshift_application::record::sharing::{Repo, IGNORE_FILE};
use nightshift_application::system::fs::resolved;

use crate::support::{execute, files_under, plugin_root, spelled, Fixture};
use crate::workspace::git;

const RULES: &str =
    include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json");
const LIST: &str = "# Punch List — Night work\n\n## Shift contract\n\nWork it.\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n";
const DECISION: &str = "---\nkind: decision\nstatus: open\ncreated: 2026-12-10 09:00 (UTC+04:00)\n---\n# Which database?\n\nSome context.\n";

/// Where a project keeps its records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kept {
    /// In the project's default folder, with no link.
    Default,
    /// In the project, in a folder of another name.
    Renamed,
    /// In a folder outside the project.
    Outside,
}

impl Kept {
    /// The places a link names.
    pub const BOTH: [Self; 2] = [Self::Renamed, Self::Outside];
    pub const ALL: [Self; 3] = [Self::Default, Self::Renamed, Self::Outside];
}

/// A project in Git that keeps its records in `records`.
pub struct Project {
    pub at: Fixture,
    pub records: PathBuf,
    /// What holds the records outside the project, removed with it.
    _outside: Option<Fixture>,
}

impl Project {
    pub fn new(name: &str, kept: Kept) -> Self {
        let at = Fixture::new(name);
        fs::remove_dir_all(at.project.join(".nightshift")).expect("no default folder");
        let outside = (kept == Kept::Outside).then(|| Fixture::new("records"));
        let records = outside.as_ref().map_or_else(
            || {
                at.project.join(match kept {
                    Kept::Default => ".nightshift",
                    Kept::Renamed | Kept::Outside => "notes/night",
                })
            },
            |other| other.project.join("night"),
        );
        fs::create_dir_all(&records).expect("the records folder");
        let records = resolved(&records).expect("the records folder resolves");
        let p = Self {
            at,
            records,
            _outside: outside,
        };
        p.record("state-version", "5\n");
        let mut rules: Value = serde_json::from_str(RULES).expect("the template");
        rules["receipts"]["evidence"]["architecture"] = "off".into();
        p.record("rules.json", &rules.to_string());
        if kept != Kept::Default {
            p.file(LINK_FILE, &format!("{}\n", p.records.display()));
        }
        p.file(".gitignore", ".home/\n");
        git(&p.at.project, &["init", "-q", "-b", "main"]);
        git(&p.at.project, &["add", ".gitignore"]);
        git(&p.at.project, &["commit", "-q", "-m", "start"]);
        p
    }

    /// Write `text` at `rel` in the project.
    fn file(&self, rel: &str, text: &str) {
        crate::support::write_record(self.at.project.join(rel), text).expect("the file is written");
    }

    /// Write `text` at `rel` in the records folder.
    pub fn record(&self, rel: &str, text: &str) {
        let path = self.records.join(rel);
        fs::create_dir_all(path.parent().expect("a file has a folder")).expect("its folder");
        crate::support::write_record(path, text).expect("the record is written");
    }

    fn read(&self, rel: &str) -> String {
        let path = self.records.join(rel);
        crate::support::read_record(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    /// The records folder as a command prints its path.
    pub fn shown(&self) -> String {
        spelled(&self.records.display().to_string())
    }

    /// `ns args`, run in the project. Whatever it says, it names no folder the project lacks.
    fn run(&self, args: &[&str]) -> (String, i32) {
        let home = self.at.project.join(".home/person");
        let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
        command
            .args(args)
            .current_dir(&self.at.project)
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .env("APPDATA", home.join(".config"))
            .env("NIGHTSHIFT_PLUGIN_ROOT", plugin_root())
            .env_remove("NIGHTSHIFT_SHIFT")
            .env_remove("NIGHTSHIFT_WORKSPACE")
            .env_remove("CLAUDE_PROJECT_DIR")
            .env_remove("CODEX_PROJECT_DIR")
            .env_remove("CURSOR_PROJECT_DIR");
        let (out, err, code) = execute(command, None);
        let said = spelled(&format!("{out}{err}"));
        assert!(!names_the_default(&said), "{args:?}: {said}");
        (said, code)
    }

    /// `ns args[0] --project <the project> args[1..]`.
    fn ns(&self, args: &[&str]) -> (String, i32) {
        let at = self.at.project.display().to_string();
        let mut all = vec![args[0], "--project", &at];
        all.extend(&args[1..]);
        self.run(&all)
    }

    /// As [`ns`](Self::ns), for a command that must succeed.
    fn done(&self, args: &[&str]) -> String {
        let (said, code) = self.ns(args);
        assert_eq!(code, 0, "{args:?}: {said}");
        said
    }
}

/// Whether `said` names the default folder. The plugin's own path may lead through a folder of that
/// name.
pub fn names_the_default(said: &str) -> bool {
    let plugin = spelled(&plugin_root().display().to_string());
    said.replace(&plugin, "").contains(".nightshift/")
}

#[test]
fn a_shift_runs_from_its_plan_to_the_archive_wherever_the_records_are() {
    for kept in Kept::BOTH {
        let p = Project::new("records-shift", kept);
        p.done(&["scaffold"]);
        p.done(&["plan-new", "--name", "Night work"]);
        let plan = "plans/night-work/punch-list.md";
        assert!(p.read(plan).contains("## Items"), "{kept:?}");
        p.record(plan, LIST);

        p.done(&["start-shift", "--plan", "night-work", "--host", "claude"]);
        let site = Site::open(&p.at.project, None).expect("the site opens");
        let shift = site.selected_shift().expect("the plan became a shift");
        let worktree = shift_worktree_current(&site).expect("the shift has a worktree");
        assert!(
            worktree.starts_with(p.records.join("worktrees")),
            "{kept:?}: {}",
            worktree.display()
        );
        assert!(p.done(&["status"]).contains("open=1 ticked=0"), "{kept:?}");

        let decision = format!("shifts/{shift}/inbox/decisions/which-db-qq11.md");
        p.record(&decision, DECISION);
        p.done(&["decide", "qq11", "approve", "--by", "Ana"]);
        assert!(p.read(&decision).contains("status: approved"), "{kept:?}");

        let receipt = receipts::path(&site, "1. One.", None);
        assert!(receipt.starts_with(&p.records), "{}", receipt.display());
        let folder = receipt.parent().expect("the receipts folder");
        fs::create_dir_all(folder).expect("the receipts folder is made");
        crate::support::write_record(
            &receipt,
            "# 1. One.\n\n## What was delivered\n\nIt works.\n",
        )
        .expect("written");
        p.done(&["tick", "aa11"]);
        let list = format!("shifts/{shift}/punch-list.md");
        assert!(p.read(&list).contains("- [x] **1. One.**"), "{kept:?}");

        let said = p.done(&["stop-shift"]);
        assert!(said.contains(&format!("stopped {}", p.shown())), "{said}");
        p.done(&["archive-receipts", "--shift", &shift, "--carry-forward"]);
        let archive = [p.records.join("archive")];
        let filed = files_under(&archive, &|f| f.ends_with("contract.md"));
        assert_eq!(filed.len(), 1, "{kept:?}: {filed:?}");
        assert!(!p.records.join("shifts").join(&shift).exists(), "{kept:?}");
        p.done(&["doctor"]);
        for folder in [&p.at.project, &p.records] {
            assert!(!folder.join(".nightshift").exists(), "{kept:?}");
        }
    }
}

#[test]
fn a_shifts_worktree_leaves_the_repositorys_link_as_git_has_it() {
    let p = Project::new("records-tracked", Kept::Renamed);
    p.file(LINK_FILE, "notes/night\n");
    p.file(".gitignore", ".home/\nnotes/\n");
    git(&p.at.project, &["add", ".gitignore", LINK_FILE]);
    git(
        &p.at.project,
        &["commit", "-q", "-m", "say where the records are"],
    );
    p.done(&["scaffold"]);
    p.done(&["plan-new", "--name", "Night work"]);
    p.record("plans/night-work/punch-list.md", LIST);
    p.done(&["start-shift", "--plan", "night-work", "--host", "claude"]);

    let site = Site::open(&p.at.project, None).expect("the site opens");
    let worktree = shift_worktree_current(&site).expect("the shift has a worktree");
    let link =
        crate::support::read_record(worktree.join(LINK_FILE)).expect("the link in the worktree");
    assert_eq!(link, "notes/night\n");
    git(&worktree, &["diff", "--quiet", "--exit-code"]);
    // The path counts from the main checkout, so the worktree finds the one records folder.
    let at = worktree.display().to_string();
    let (said, code) = p.run(&["path", "--project", &at, "rules"]);
    assert_eq!(
        (said.trim(), code),
        (format!("{}/rules.json", p.shown()).as_str(), 0)
    );
}

#[test]
fn a_session_is_bound_to_the_folder_the_records_are_in() {
    for kept in Kept::BOTH {
        let p = Project::new("records-bind", kept);
        let (bound, code) = p.run(&["dispatch", "bind"]);
        assert_eq!(code, 0, "{bound}");
        assert!(
            bound.lines().any(|l| l == format!("NS\t{}", p.shown())),
            "{bound}"
        );
        assert_eq!(
            p.done(&["path", "rules"]).trim(),
            format!("{}/rules.json", p.shown())
        );
    }
}

#[test]
fn start_counts_the_owners_files_as_uncommitted_and_not_the_records() {
    let p = Project::new("records-tree", Kept::Renamed);
    let look = ["start-preflight", "--host", "claude", "--dry-run"];
    let (said, _) = p.ns(&look);
    assert!(said.contains("ok tree clean"), "{said}");
    p.file("mine.txt", "unsaved\n");
    let (said, _) = p.ns(&look);
    assert!(
        said.contains("warn tree 0 modified and 1 untracked"),
        "{said}"
    );
}

#[test]
fn share_follows_a_link_between_records_outside_the_project() {
    for kept in Kept::BOTH {
        let p = Project::new("records-links", kept);
        p.file("read-me.md", "The project's own page.\n");
        p.record("shifts/night/punch-list.md", LIST);
        // A record that names another by the project's path opens with the default folder's name.
        p.record(
            "shifts/night/receipts/01-one-aa11.md",
            "# 1. One\n\n[the list](../contract.md), [the rules](.nightshift/rules.json), [the page](read-me.md) and [one that is gone](gone.md)\n",
        );
        let said = p.done(&["share", "--json"]);
        let state: Value = serde_json::from_str(said.trim()).expect("the answer is JSON");
        let broken: Vec<(&str, &str)> = state["unfollowable"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|l| Some((l["to"].as_str()?, l["why"].as_str()?)))
            .collect();
        assert_eq!(broken, [("gone.md", "missing")], "{kept:?}: {state}");
    }
}

#[test]
fn an_install_may_not_write_in_the_records_folder_or_over_it() {
    let p = Project::new("records-install", Kept::Renamed);
    p.record("shifts/night/punch-list.md", LIST);
    for surface in ["notes/night/rules.json", "notes"] {
        let (said, code) = p.ns(&["provision", "baseline", "--surface", surface]);
        assert_eq!(code, 2, "{said}");
        assert!(
            said.contains(&format!("surface-escape:{surface}")),
            "{said}"
        );
    }
    p.file("tool.json", "{}\n");
    p.done(&["provision", "baseline", "--surface", "tool.json"]);
}

#[test]
fn a_purge_deletes_the_records_folder_it_names_and_nothing_beside_it() {
    for kept in Kept::BOTH {
        let p = Project::new("records-purge", kept);
        p.record("shifts/night/punch-list.md", LIST);
        let beside = p.records.with_file_name("beside.md");
        crate::support::write_record(&beside, "mine\n").expect("a file beside the records");

        let (said, code) = p.ns(&["purge-workspace"]);
        assert_eq!(code, 1, "{said}");
        assert!(
            said.contains(&format!("--confirm-path {}", p.shown())),
            "{said}"
        );
        assert!(p.records.is_dir(), "{kept:?}");

        let records = p.records.display().to_string();
        p.done(&["purge-workspace", "--confirm-path", &records]);
        assert!(!p.records.exists(), "{kept:?}");
        assert!(!p.at.project.join(LINK_FILE).exists(), "{kept:?}");
        assert!(beside.is_file(), "{kept:?}");
    }
}

#[test]
fn a_record_leads_back_to_the_project_that_keeps_it() {
    let p = Project::new("records-owner", Kept::Renamed);
    p.record("shifts/night/punch-list.md", LIST);
    let shift = p.records.join("shifts/night");
    assert_eq!(owner_of(&shift).as_ref(), Some(&p.at.project));
    assert_eq!(keeper_of(&p.records).as_ref(), Some(&p.at.project));
    assert_eq!(keeper_of(&shift), None);
}

#[test]
fn the_repository_that_holds_the_records_answers_for_them() {
    let list = "shifts/night/punch-list.md";

    let p = Project::new("records-repo", Kept::Renamed);
    p.record(IGNORE_FILE, "runtime/\n");
    let holds = Repo::of(&p.at.project);
    assert_eq!(holds.top, p.at.project);
    assert_eq!(holds.from_top(list), format!("notes/night/{list}"));
    assert!(holds.shared());

    // In no repository.
    let p = Project::new("records-repo", Kept::Outside);
    p.record(IGNORE_FILE, "runtime/\n");
    let holds = Repo::of(&p.at.project);
    assert!(!holds.online && !holds.shared());
    // The project's own answers for its other files, and holds none of the records.
    let around = Repo::around(&p.at.project);
    assert_eq!(around.top, p.at.project);
    assert!(around.online && !around.shared());
    assert_eq!(around.in_state("read-me.md"), None);

    // In another project's repository.
    let other = p.records.parent().expect("the folder around the records");
    git(other, &["init", "-q", "-b", "main"]);
    let holds = Repo::of(&p.at.project);
    assert_eq!(holds.top, other);
    assert_eq!(holds.from_top(list), format!("night/{list}"));
    assert!(holds.shared());

    // In a repository of their own, which counts once it has a remote.
    git(&p.records, &["init", "-q", "-b", "main"]);
    assert!(!Repo::of(&p.at.project).shared());
    git(&p.records, &["remote", "add", "origin", "../elsewhere"]);
    let holds = Repo::of(&p.at.project);
    assert_eq!(holds.top, p.records);
    assert_eq!(holds.from_top(list), list);
    assert!(holds.shared());
}
