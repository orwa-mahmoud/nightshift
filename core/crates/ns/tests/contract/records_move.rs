//! `ns records-folder` changes where a project keeps its records: a move takes everything along and
//! everything works from the new place, a new folder leaves the one before untouched, and what cannot
//! be done says why and changes nothing.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use nightshift_application::project::scaffold::RULES_TEMPLATE;
use nightshift_application::project::workspace::LINK_FILE;
use serde_json::Value;

use crate::records_choice::Bench;
use crate::support::{files_under, spelled};
use crate::workspace::git;

const DECISION: &str = "---\nkind: decision\nstatus: open\ncreated: 2026-12-10 09:00 (UTC+04:00)\n---\n# Which database?\n\nSome context.\n";

/// A punch list with one open item.
pub fn list(id: &str) -> String {
    format!("# Punch List\n\n## Shift contract\n\nWork it.\n\n## Items\n\n- [ ] **1. One.** <!-- id: {id} -->\n")
}

/// What Git prints for `args` in `dir`.
pub fn git_says(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .expect("git runs");
    let (said, wrong) = (&out.stdout, &out.stderr);
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(wrong)
    );
    spelled(&String::from_utf8_lossy(said))
}

/// The project `app` of a bench, a repository that keeps its records out of Git.
pub struct App(pub Bench);

impl App {
    pub fn new(name: &str) -> Self {
        Self::ignoring(name, ".nightshift/\n")
    }

    /// The same with `rules` as its ignore file.
    pub fn ignoring(name: &str, rules: &str) -> Self {
        let b = Bench::new(name);
        b.write("app/read-me.md", "The project.\n");
        b.write("app/.gitignore", rules);
        b.repository("app");
        b.records("app/.nightshift");
        let mut rules: Value = serde_json::from_str(RULES_TEMPLATE).expect("the template");
        rules["receipts"]["evidence"]["architecture"] = "off".into();
        b.write("app/.nightshift/rules.json", &rules.to_string());
        Self(b)
    }

    /// `ns args` in the project, which must succeed.
    pub fn done(&self, args: &[&str]) -> String {
        let (said, code) = self.0.ns("app", args);
        assert_eq!(code, 0, "{args:?}: {said}");
        said
    }

    /// Plan the work `name` with one item in the records folder `records`.
    pub fn plan(&self, records: &str, name: &str, id: &str) {
        self.done(&["plan-new", "--name", name]);
        let file = format!("app/{records}/plans/{name}/punch-list.md");
        self.0.write(&file, &list(id));
    }

    /// Start the plan `name`; the name of its shift.
    pub fn start(&self, records: &str, name: &str) -> String {
        let shifts = || -> Vec<String> {
            fs::read_dir(self.0.path(&format!("app/{records}/shifts")))
                .into_iter()
                .flatten()
                .map(|e| e.expect("a shift").file_name().to_string_lossy().into())
                .collect()
        };
        let before = shifts();
        self.done(&["start-shift", "--plan", name, "--host", "claude"]);
        let new = shifts().into_iter().find(|shift| !before.contains(shift));
        new.expect("the plan became a shift")
    }

    /// Tick the item `id` of the shift `shift` and file the shift.
    fn file(&self, records: &str, shift: &str, id: &str) {
        self.0.write(
            &format!("app/{records}/shifts/{shift}/receipts/01-one-{id}.md"),
            "# 1. One.\n\n## What was delivered\n\nIt works.\n",
        );
        self.done(&["tick", id]);
        self.done(&["stop-shift", "--shift", shift]);
        self.done(&["archive-receipts", "--shift", shift, "--carry-forward"]);
    }

    /// The worktrees in the records folder at `records`.
    pub fn worktrees(&self, records: &str) -> Vec<PathBuf> {
        let links = files_under(&[self.0.path(records).join("worktrees")], &|f| {
            f.file_name().is_some_and(|name| name == ".git")
        });
        assert!(!links.is_empty(), "{records} holds a worktree");
        links
            .iter()
            .map(|link| link.parent().expect("a checkout").to_path_buf())
            .collect()
    }

    /// Git and the worktrees in the records folder at `records` find each other.
    fn finds_its_worktrees(&self, records: &str) {
        let known = git_says(
            &self.0.path("app"),
            &["worktree", "list", "--porcelain", "-z"],
        );
        assert!(!known.contains("prunable"), "{known}");
        for worktree in self.worktrees(records) {
            git_says(&worktree, &["status", "--porcelain"]);
            let shown = spelled(&worktree.display().to_string());
            assert!(known.contains(&shown), "{shown}: {known}");
        }
    }

    /// Add `line` to the person's project list.
    pub fn list_too(&self, line: &str) {
        let list = self.0.path("person/nightshift/projects.md");
        let there = crate::support::read_record(list).unwrap_or_default();
        self.0.list(&format!("{there}{line}"));
    }

    /// Every file of the bench, Git's own left out, with what it holds.
    pub fn everything(&self) -> Vec<(PathBuf, Vec<u8>)> {
        contents(&self.0.path(""))
    }
}

fn contents(folder: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let own = |f: &Path| !f.components().any(|part| part.as_os_str() == ".git");
    files_under(&[folder.to_path_buf()], &own)
        .into_iter()
        .map(|f| {
            let held = fs::read(&f).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
            (f, held)
        })
        .collect()
}

#[test]
fn a_moved_project_works_from_the_new_place() {
    for to in ["notes/night", "../kept/app"] {
        let app = App::new("move-all");
        let old = ".nightshift";
        app.plan(old, "first", "aa11");
        let first = app.start(old, "first");
        app.file(old, &first, "aa11");
        app.plan(old, "second", "bb22");
        let second = app.start(old, "second");
        app.done(&["stop-shift", "--shift", &second]);
        app.plan(old, "later", "cc33");
        let decision = format!("shifts/{second}/inbox/decisions/which-db-qq11.md");
        app.0.write(&format!("app/{old}/{decision}"), DECISION);
        let page = "plans/later/notes.md";
        app.0.write(
            &format!("app/{old}/{page}"),
            "[the project](../../../read-me.md) and [the list](contract.md)\n",
        );
        app.finds_its_worktrees("app/.nightshift");

        // Asking changes nothing.
        let before = app.everything();
        app.done(&["records-folder", "move", to]);
        assert_eq!(app.everything(), before, "{to}");

        app.done(&["records-folder", "move", to, "--apply"]);
        let named = to
            .strip_prefix("../")
            .map_or_else(|| format!("app/{to}"), str::to_owned);
        let records = app.0.path(&named);
        assert!(!app.0.path("app/.nightshift").exists(), "{to}");
        assert!(app.0.uses("app", &named), "{to}");
        app.finds_its_worktrees(&named);
        // Git saw none of the records before, and sees none now.
        let seen = git_says(&app.0.path("app"), &["status", "--porcelain"]);
        assert_eq!(seen, "", "{to}");

        // Each link opens from the page's new place.
        let text = crate::support::read_record(records.join(page)).expect("the page");
        let folder = records.join("plans/later");
        let targets: Vec<&str> = text
            .split("](")
            .skip(1)
            .filter_map(|rest| rest.split(')').next())
            .collect();
        assert_eq!(targets.len(), 2, "{text}");
        for target in targets {
            assert!(folder.join(target).is_file(), "{to}: {text}");
        }

        // The plan, the shift, its decision and the archive are used as before.
        let whole = format!("{}/", app.0.shown("app/.nightshift"));
        for verb in ["status", "doctor"] {
            let said = app.done(&[verb]);
            assert!(!said.contains(&whole), "{to}: {verb}: {said}");
        }
        app.done(&["decide", "qq11", "approve", "--by", "Ana"]);
        app.file(to, &second, "bb22");
        let third = app.start(to, "later");
        assert!(records.join("shifts").join(&third).is_dir(), "{to}");
        let archive = [records.join("archive")];
        let filed = files_under(&archive, &|f| f.ends_with("contract.md"));
        assert_eq!(filed.len(), 2, "{to}: {filed:?}");
        assert!(!app.0.path("app/.nightshift").exists(), "{to}");
    }
}

/// The settings name what is in the records by the folder's default name, which leads there
/// wherever the folder is.
#[test]
fn what_the_settings_name_in_the_records_is_used_after_a_move() {
    let app = App::new("move-settings");
    app.0
        .write("own-rules.md", "# Mine\n\n- keep the weather\n");
    app.done(&["history-rules", "save", "--from", "../own-rules.md"]);
    app.0.write(
        "app/.nightshift/team-gates/tide.md",
        "---\nkind: gate\nname: Tide\ndescription: The tide table adds up.\ncommand: make tide\n---\n",
    );
    let folders = "[\".nightshift/team-gates\"]";
    app.done(&[
        "set-rule",
        "catalogs.gates.paths",
        folders,
        "--scope",
        "project",
    ]);
    let used = |place: &str| {
        let rules = app.done(&["history-rules"]);
        assert!(rules.contains("keep the weather"), "{place}: {rules}");
        let gates = app.done(&["catalog-index", "--catalog", "gates"]);
        assert!(gates.contains("tide"), "{place}: {gates}");
    };
    used("before");
    for to in ["notes/night", "../kept"] {
        app.done(&["records-folder", "move", to, "--apply"]);
        used(to);
    }
}

#[test]
fn records_shared_through_git_stay_shared_and_a_clone_finds_them() {
    let app = App::ignoring("move-shared", "");
    app.done(&["scaffold", "shared"]);
    app.plan(".nightshift", "first", "aa11");
    app.0.commit("app");

    app.done(&["records-folder", "move", "notes", "--apply", "--share-link"]);
    git(&app.0.path("app"), &["add", "-A"]);
    let seen = git_says(&app.0.path("app"), &["status", "--porcelain"]);
    for change in [
        ".nightshift/rules.json -> notes/rules.json",
        &format!("A  {LINK_FILE}"),
    ] {
        assert!(seen.contains(change), "{change}: {seen}");
    }
    app.0.commit("app");
    git(&app.0.path(""), &["clone", "-q", "app", "copy"]);
    assert!(app.0.uses("copy", "copy/notes"));

    // Back in the default folder, the link in Git names that one.
    app.done(&["records-folder", "move", ".nightshift", "--apply"]);
    assert!(app.0.uses("app", "app/.nightshift"));
    assert_eq!(app.0.read(&format!("app/{LINK_FILE}")), ".nightshift\n");
    let own = app.0.path("app").display().to_string();
    let list = app.0.path("person/nightshift/projects.md");
    let list = crate::support::read_record(list).unwrap_or_default();
    assert!(!list.contains(&format!("records\t{own}")), "{list}");
}

#[test]
fn a_change_that_cannot_be_made_changes_nothing() {
    let app = App::new("move-refused");
    let b = &app.0;
    app.plan(".nightshift", "first", "aa11");
    let shift = app.start(".nightshift", "first");
    b.write("app/full/mine.md", "mine\n");
    b.records("web/records");
    b.write("web/read-me.md", "Another project.\n");
    app.list_too(&b.listed("web", "web/records"));
    let checkout = app.worktrees("app/.nightshift")[0].join("records");
    let checkout = checkout.display().to_string();

    let refused = |args: &[&str], why: &str| {
        let before = app.everything();
        let (said, code) = b.ns("app", args);
        assert_eq!(code, 1, "{args:?}: {said}");
        assert!(said.contains(why), "{args:?}: {said}");
        let changed = app.everything() != before;
        assert!(!changed, "{args:?} changed something: {said}");
        assert!(b.uses("app", "app/.nightshift"), "{args:?}");
    };
    // A shift is started, so nothing about its records changes.
    b.write(
        &format!("app/.nightshift/shifts/{shift}/runtime/.shift-armed"),
        "",
    );
    for args in [
        ["records-folder", "move", "notes", "--apply"],
        ["records-folder", "fresh", "notes", "--apply"],
    ] {
        refused(&args, &format!("the shift {shift}"));
    }
    app.done(&["stop-shift", "--shift", &shift]);

    for (to, why) in [
        ("full", "is there already"),
        ("../app", "the project's own folder"),
        ("..", "the project's own folder"),
        (".nightshift/inside", "inside the storage location"),
        (".git/records", "Git's own"),
        ("../other/.nightshift", "choose another name"),
        ("../web/records", "another project"),
        (checkout.as_str(), "inside"),
        // The folder it would go into is a file, so the move itself fails.
        ("read-me.md/records", "nothing was changed"),
    ] {
        refused(&["records-folder", "move", to, "--apply"], why);
    }
    for (way, to, why) in [
        ("fresh", "full", "not empty"),
        ("fresh", ".nightshift", "holds records already"),
        ("fresh", "../web/records", "another project"),
        ("use", "full", "holds no Nightshift records"),
        ("use", "gone", "is not there"),
        ("use", "../web/records", "another project"),
    ] {
        refused(&["records-folder", way, to, "--apply"], why);
    }
}

#[test]
fn a_new_folder_leaves_the_old_one_and_its_records_can_be_used_again() {
    let app = App::new("move-fresh");
    app.plan(".nightshift", "first", "aa11");
    let old = app.0.path("app/.nightshift");
    let before = contents(&old);

    app.done(&["records-folder", "fresh", "notes", "--apply"]);
    assert!(app.0.uses("app", "app/notes"));
    let said = app.done(&["records-folder", "--json"]);
    let answer = said.find('{').map_or("", |at| &said[at..]);
    let told: Value = serde_json::from_str(answer.trim()).expect("the answer is JSON");
    assert_eq!(told["chosenBy"], "list", "{told}");
    let earlier = app.0.shown("app/.nightshift");
    assert_eq!(told["earlier"][0], earlier.as_str(), "{told}");
    assert!(!app.0.path("app/notes/plans/first").exists());
    app.plan("notes", "other", "bb22");
    app.done(&["status"]);
    assert_eq!(contents(&old), before);
    let seen = git_says(&app.0.path("app"), &["status", "--porcelain"]);
    assert_eq!(seen, "", "the new folder is as hidden as the old one");

    app.done(&["records-folder", "use", ".nightshift"]);
    assert!(app.0.uses("app", "app/.nightshift"));
    assert_eq!(contents(&old), before);
    assert!(app.0.path("app/notes/plans/other").is_dir());
    assert!(!app.0.path(&format!("app/{LINK_FILE}")).exists());
}

#[test]
fn a_move_that_was_cut_short_is_finished_by_the_same_move() {
    let app = App::new("move-cut-short");
    app.plan(".nightshift", "first", "aa11");
    let shift = app.start(".nightshift", "first");
    app.done(&["stop-shift", "--shift", &shift]);
    // The process ended once the new place was chosen, before the folder was there.
    let b = &app.0;
    app.list_too(&b.listed("app", "app/notes"));
    let place = |rel: &str| b.path(rel).display().to_string();
    b.write(
        "app/.nightshift/runtime/moves/records-folder",
        &format!(
            "from={}\nto={}\n",
            place("app/.nightshift"),
            place("app/notes")
        ),
    );
    let (said, code) = b.ns("app", &["records-folder"]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains(&b.shown("app/.nightshift")), "{said}");

    app.done(&["records-folder", "move", "notes", "--apply"]);
    assert!(b.uses("app", "app/notes"));
    assert!(!b.path("app/.nightshift").exists());
    app.finds_its_worktrees("app/notes");
    let (said, code) = b.ns("app", &["records-folder", "move", "notes", "--apply"]);
    assert_eq!(code, 1, "nothing is left to finish: {said}");
}

#[test]
fn doctor_names_a_move_whose_last_step_is_missing_until_it_is_finished() {
    let app = App::new("move-half-written");
    let b = &app.0;
    app.done(&["records-folder", "move", "notes", "--apply"]);
    let place = |rel: &str| b.path(rel).display().to_string();
    // The process ended with the folder in its new place, before its records were written for it.
    b.write(
        "app/notes/runtime/moves/records-folder",
        &format!(
            "from={}\nto={}\n",
            place("app/.nightshift"),
            place("app/notes")
        ),
    );
    b.write(
        "app/notes/staging/work-orders.md",
        &format!("Look at {}\n", place("app/.nightshift/plans/first")),
    );
    let half_done = "something still names the earlier place";
    assert!(b.ns("app", &["doctor"]).0.contains(half_done));

    app.done(&["records-folder", "move", "notes", "--apply"]);
    assert!(!b.ns("app", &["doctor"]).0.contains(half_done));
    let order = crate::support::read_record(b.path("app/notes/staging/work-orders.md"));
    assert!(order.is_ok_and(|text| spelled(&text).contains(&b.shown("app/notes/plans/first"))));
}

#[test]
fn a_folder_that_was_moved_by_hand_is_taken_into_use_with_its_worktrees() {
    let app = App::new("move-by-hand");
    app.plan(".nightshift", "first", "aa11");
    let shift = app.start(".nightshift", "first");
    app.done(&["stop-shift", "--shift", &shift]);
    fs::rename(app.0.path("app/.nightshift"), app.0.path("app/notes")).expect("it is moved");
    app.done(&["records-folder", "use", "notes"]);
    assert!(app.0.uses("app", "app/notes"));
    app.finds_its_worktrees("app/notes");
}

#[test]
fn setup_keeps_the_records_where_it_is_told_to() {
    let b = Bench::new("move-setup");
    b.write("app/read-me.md", "The project.\n");
    b.repository("app");
    let set_up = |folder: &str| b.ns("app", &["setup-project", "--records-folder", folder]);
    let (said, code) = set_up("../kept/app");
    assert_eq!(code, 0, "{said}");
    assert!(b.uses("app", "kept/app"));
    assert!(b.path("kept/app/rules.json").is_file());
    assert!(!b.path("app/.nightshift").exists());
    let (said, code) = set_up("../kept/app");
    assert_eq!(code, 0, "a second run keeps what is there: {said}");
    let (said, code) = set_up("notes");
    assert_eq!(code, 2, "{said}");
    assert!(!b.path("app/notes").exists());

    // A clone whose own link leads to a folder that is not there yet.
    b.write(&format!("app/{LINK_FILE}"), "../shared/app\n");
    git(&b.path("app"), &["add", "-f", LINK_FILE]);
    git(&b.path("app"), &["commit", "-q", "-m", "a link"]);
    git(&b.path(""), &["clone", "-q", "app", "copy"]);
    let (said, code) = b.ns("copy", &["setup-project"]);
    assert_eq!(code, 2, "{said}");
    let gone = b.path("shared/app").display().to_string();
    let (said, code) = b.ns("copy", &["scaffold", "--records-folder", &gone]);
    assert_eq!(code, 0, "{said}");
    assert!(b.uses("copy", "shared/app"));
    assert!(!b.path("copy/.nightshift").exists());
}
