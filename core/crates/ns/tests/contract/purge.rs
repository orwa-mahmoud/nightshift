//! `ns purge-workspace`: it deletes the records of every shift a project has and keeps each branch,
//! names what stays, leaves whatever is not this project's records alone, and finishes a delete that
//! was cut short.

use std::fs;
use std::path::Path;

use crate::records_choice::Bench;
use crate::records_move::{git_says, list, App};
use crate::support::files_under;
use crate::workspace::git;

/// Purge the project `project`, naming `records` as its folder.
fn purge(b: &Bench, project: &str, records: &str) -> (String, i32) {
    let records = b.path(records).display().to_string();
    b.ns(project, &["purge-workspace", "--confirm-path", &records])
}

/// Every worktree the repository in `dir` lists, its own checkout first.
fn listed_worktrees(dir: &Path) -> Vec<String> {
    git_says(dir, &["worktree", "list", "--porcelain"])
        .lines()
        .filter_map(|line| line.strip_prefix("worktree "))
        .map(str::to_owned)
        .collect()
}

fn branch_of(worktree: &Path) -> String {
    git_says(worktree, &["branch", "--show-current"])
        .trim()
        .to_owned()
}

/// Whether the repository in `dir` has the branch `name`.
fn has_branch(dir: &Path, name: &str) -> bool {
    let all = git_says(dir, &["branch", "--format=%(refname:short)"]);
    all.lines().any(|branch| branch == name)
}

#[test]
fn every_shift_goes_with_its_worktree_and_every_branch_stays() {
    let app = App::new("purge-shifts");
    let project = app.0.path("app");
    app.plan(".nightshift", "first", "aa11");
    app.start(".nightshift", "first");
    let second = "app/.nightshift/shifts/second/contract.md";
    app.0.write(second, &list("bb22"));
    let worktree = app.worktrees("app/.nightshift")[0].clone();
    let branch = branch_of(&worktree);
    assert_eq!(listed_worktrees(&project).len(), 2);

    let (said, code) = purge(&app.0, "app", "app/.nightshift");
    assert_eq!(code, 0, "{said}");
    assert!(!app.0.path("app/.nightshift").exists(), "{said}");
    assert_eq!(app.0.read("app/read-me.md"), "The project.\n");
    assert_eq!(listed_worktrees(&project).len(), 1, "{said}");
    assert!(has_branch(&project, &branch), "{branch}");
}

#[test]
fn a_project_without_a_shift_is_purged() {
    let app = App::new("purge-no-shift");
    let (said, code) = purge(&app.0, "app", "app/.nightshift");
    assert_eq!(code, 0, "{said}");
    assert!(!app.0.path("app/.nightshift").exists());
}

#[test]
fn a_project_is_purged_while_the_app_still_writes_into_its_records() {
    let app = App::new("purge-written");
    app.0.write("app/.nightshift/a-note.md", "");
    let records = app.0.path("app/.nightshift");
    let writer = std::thread::spawn({
        let records = records.clone();
        move || {
            // It writes from the first file the delete takes until well inside the time it goes on.
            while records.join("a-note.md").exists() {
                std::thread::yield_now();
            }
            let until = std::time::Instant::now() + std::time::Duration::from_millis(600);
            let mut n = 0;
            while std::time::Instant::now() < until && records.is_dir() {
                n += 1;
                let _ = fs::write(records.join(format!("late-{n}")), "");
            }
        }
    });
    let (said, code) = purge(&app.0, "app", "app/.nightshift");
    writer.join().expect("the writer ends");
    assert_eq!(code, 0, "{said}");
    assert!(!records.exists(), "{said}");
}

#[test]
fn a_clone_is_purged_with_a_shift_another_one_started() {
    let app = App::ignoring("purge-clone", "");
    app.done(&["scaffold", "shared"]);
    app.plan(".nightshift", "first", "aa11");
    app.0.commit("app");
    let shift = app.start(".nightshift", "first");
    app.done(&["stop-shift", "--shift", &shift]);
    app.0.commit("app");
    git(&app.0.path(""), &["clone", "-q", "app", "copy"]);
    let list = format!("copy/.nightshift/shifts/{shift}/contract.md");
    assert!(app.0.path(&list).is_file());

    let (said, code) = purge(&app.0, "copy", "copy/.nightshift");
    assert_eq!(code, 0, "{said}");
    assert!(!app.0.path("copy/.nightshift").exists(), "{said}");
    assert!(app.0.path("app/.nightshift/state-version").is_file());
}

#[test]
fn a_worktree_outside_the_records_stays_and_is_named() {
    let app = App::new("purge-outside");
    let project = app.0.path("app");
    app.plan(".nightshift", "first", "aa11");
    let shift = app.start(".nightshift", "first");
    app.done(&["stop-shift", "--shift", &shift]);
    let outside = app.0.path("elsewhere");
    let at = outside.display().to_string();
    git(&project, &["worktree", "add", "-q", "-b", "aside", &at]);
    let its = [app.0.path(&format!("app/.nightshift/shifts/{shift}"))];
    let own = files_under(&its, &|f| f.ends_with("shift-worktree"));
    let runtime = own[0].parent().expect("a record has a folder");
    let others = runtime.join("repository-worktrees");
    fs::create_dir_all(&others).expect("the folder of the other records");
    let record = format!(
        "path={at}\nbranch=aside\ncheckout={}\nshift={shift}\n",
        project.display()
    );
    crate::support::write_record(others.join("web"), record).expect("the record is written");

    let (said, code) = purge(&app.0, "app", "app/.nightshift");
    assert_eq!(code, 0, "{said}");
    assert!(!app.0.path("app/.nightshift").exists());
    assert!(outside.join("read-me.md").is_file());
    assert!(said.contains(&app.0.shown("elsewhere")), "{said}");
    let left = listed_worktrees(&project);
    let its_own = git_says(&outside, &["rev-parse", "--show-toplevel"]);
    assert_eq!(left.len(), 2, "{left:?}");
    assert!(left.contains(&its_own.trim().to_owned()), "{left:?}");
}

/// The projects `app` and `web` with the person's list as `lines` makes it. `records` tells whether the
/// folder `kept/app`, which holds a file, is a records folder.
fn chosen(name: &str, records: bool, lines: &dyn Fn(&Bench) -> String) -> App {
    let app = App::new(name);
    app.0.write("web/read-me.md", "Another project.\n");
    app.0.write("kept/app/mine.md", "mine\n");
    if records {
        app.0.records("kept/app");
    }
    app.0.list(&lines(&app.0));
    app
}

#[test]
fn what_is_not_this_projects_records_alone_stays_whole() {
    let kept = |b: &Bench| b.listed("app", "kept/app");
    let shared = |b: &Bench| kept(b) + &b.listed("web", "kept/app");
    let holding = |b: &Bench| {
        b.write("kept/app/inner/read-me.md", "A project.\n");
        format!("{}{}\n", kept(b), b.path("kept/app/inner").display())
    };
    let unconnected = |b: &Bench| b.listed("app", "disk/records/app");
    let cases: [(&str, App, &str); 5] = [
        (
            "another folder than the one in use",
            chosen("purge-another", true, &kept),
            "app/.nightshift",
        ),
        (
            "another project keeps its records in it",
            chosen("purge-shared", true, &shared),
            "kept/app",
        ),
        (
            "another project is in it",
            chosen("purge-holding", true, &holding),
            "kept/app",
        ),
        (
            "it holds no records",
            chosen("purge-photos", false, &kept),
            "kept/app",
        ),
        (
            "its disk is not connected",
            chosen("purge-unconnected", true, &unconnected),
            "disk/records/app",
        ),
    ];
    for (case, app, records) in cases {
        let before = app.everything();
        let (said, code) = purge(&app.0, "app", records);
        assert_eq!(code, 1, "{case}: {said}");
        assert!(app.everything() == before, "{case}: {said}");
    }
}

#[test]
fn a_shifts_own_worktree_on_the_list_does_not_hold_the_records() {
    let app = App::new("purge-listed-worktree");
    app.plan(".nightshift", "first", "aa11");
    let shift = app.start(".nightshift", "first");
    app.done(&["stop-shift", "--shift", &shift]);
    let worktree = app.worktrees("app/.nightshift")[0].clone();
    app.list_too(&format!("{}\n", worktree.display()));

    let (said, code) = purge(&app.0, "app", "app/.nightshift");
    assert_eq!(code, 0, "{said}");
    assert!(!app.0.path("app/.nightshift").exists(), "{said}");
}

#[cfg(unix)]
#[test]
fn records_stay_while_the_list_that_may_share_them_cannot_be_read() {
    use std::os::unix::fs::PermissionsExt;

    let app = App::new("purge-unread-list");
    let list = app.0.path("person/nightshift/projects.md");
    app.0.list(&app.0.listed("web", "app/.nightshift"));
    let mode = |m| fs::set_permissions(&list, fs::Permissions::from_mode(m)).expect("the mode");
    mode(0o000);
    let (said, code) = purge(&app.0, "app", "app/.nightshift");
    mode(0o644);
    assert_eq!(code, 1, "{said}");
    assert_eq!(app.0.read("app/.nightshift/state-version"), "5\n");
}

#[cfg(unix)]
#[test]
fn a_purge_that_was_cut_short_is_finished_by_the_next() {
    use std::os::unix::fs::PermissionsExt;

    use nightshift_application::project::workspace::LINK_FILE;

    let app = App::new("purge-cut-short");
    let b = &app.0;
    app.plan(".nightshift", "first", "aa11");
    let shift = app.start(".nightshift", "first");
    app.done(&["stop-shift", "--shift", &shift]);
    app.plan(".nightshift", "later", "cc33");
    app.done(&["records-folder", "move", "notes", "--apply"]);
    let branch = branch_of(&app.worktrees("app/notes")[0]);
    let held = b.path("app/notes/plans/later");
    let choice = b.read("person/nightshift/projects.md");
    let link = b.read(&format!("app/{LINK_FILE}"));

    // A folder that takes no change, as one another program holds.
    let mode = |m| fs::set_permissions(&held, fs::Permissions::from_mode(m)).expect("the mode");
    mode(0o555);
    let (said, code) = purge(b, "app", "app/notes");
    mode(0o755);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains(&b.shown("app/notes/plans/later")), "{said}");
    assert!(crate::support::has_record(held.join("punch-list.md")));
    assert_eq!(b.read("person/nightshift/projects.md"), choice);
    assert_eq!(b.read(&format!("app/{LINK_FILE}")), link);
    assert!(b.uses("app", "app/notes"), "they are still its records");

    let (said, code) = purge(b, "app", "app/notes");
    assert_eq!(code, 0, "{said}");
    assert!(!b.path("app/notes").exists());
    assert!(!b.path(&format!("app/{LINK_FILE}")).exists());
    let left = b.read("person/nightshift/projects.md");
    let records = b.path("app/notes").display().to_string();
    assert!(!left.contains(&records), "{left}");
    assert_eq!(listed_worktrees(&b.path("app")).len(), 1);
    assert!(has_branch(&b.path("app"), &branch));
}
