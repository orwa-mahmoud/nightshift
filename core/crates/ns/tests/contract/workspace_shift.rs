//! One shift across independent repositories: a worktree and a branch in each one it works in, from
//! that repository's own remote, Builders with worktrees only where their item works, and nothing
//! else in the folder touched.

use nightshift_application::project::paths::shown;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::reading::{ended, git, worktree};
use crate::support::{execute, without_worker_marks, Fixture};
use crate::workspace::{chosen, workspace};

const TEMPLATE: &str =
    include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json");

/// A preparation that makes a database of its own in the workspace, names it, and fails with 3
/// while `.refuse` is there; and the teardown that takes the database away and counts itself.
const PREPARE: &str = if cfg!(windows) {
    "$w = '../../../..'; $d = \\\"db-$env:NIGHTSHIFT_BUILDER_INDEX-$env:NIGHTSHIFT_REPOSITORY\\\"; Set-Content -Path $w/$d -Value $env:NIGHTSHIFT_ASSIGNMENT; Set-Content -Path $env:NIGHTSHIFT_RESOURCES -Value $d; if (Test-Path $w/.refuse) { exit 3 }"
} else {
    "w=../../../..; d=db-$NIGHTSHIFT_BUILDER_INDEX-$NIGHTSHIFT_REPOSITORY; echo $NIGHTSHIFT_ASSIGNMENT > $w/$d; echo $d > $NIGHTSHIFT_RESOURCES; if test -e $w/.refuse; then exit 3; fi"
};
const TEARDOWN: &str = if cfg!(windows) {
    "$w = '../../../..'; $d = \\\"db-$env:NIGHTSHIFT_BUILDER_INDEX-$env:NIGHTSHIFT_REPOSITORY\\\"; if (Test-Path $w/.stuck) { exit 4 }; Remove-Item $w/$d; Add-Content -Path $w/.torn -Value $d"
} else {
    "w=../../../..; d=db-$NIGHTSHIFT_BUILDER_INDEX-$NIGHTSHIFT_REPOSITORY; if test -e $w/.stuck; then echo busy; exit 4; fi; rm $w/$d && echo $d >> $w/.torn"
};

/// The items of the plan: the first works in web alone, the second in both repositories.
const ITEMS: &str = "- [ ] **1. One.** <!-- id: aa11 -->\n  - Repositories: web\n- [ ] **2. Two.** <!-- id: bb22 -->\n";

/// Two chosen repositories with a remote each, an unrelated checkout and a notes folder, and the
/// plan `later`. The default branch of web's remote is not known yet.
pub fn planned(name: &str, items: &str) -> (Fixture, String) {
    let (f, at) = workspace(name);
    chosen(&f, &at);
    let slow = f.project.join(".slow.sh");
    crate::support::write_record(&slow, "sleep 30\n").expect("the slow worker");
    f.file(
        "rules.json",
        &TEMPLATE.replacen(
            '{',
            &format!(
                "{{\n  \"agents\": {{\"custom\": {{\"quick\": {{\"command\": \"echo {{prompt}} {{workdir}}\"}}, \"slow\": {{\"command\": \"sh {} {{prompt}} {{workdir}}\"}}}}}},",
                crate::support::json_path(&slow)
            ),
            1,
        )
        .replace("\"prepare\": \"\"", &format!("\"prepare\": \"{PREPARE}\""))
        .replace("\"baselineGates\": false", "\"baselineGates\": true")
        .replace("\"teardown\": \"\"", &format!("\"teardown\": \"{TEARDOWN}\"")),
    );
    f.file(
        "plans/later/punch-list.md",
        &format!("# Punch List — Later\n\n## Items\n\n{items}"),
    );
    for dir in ["api", "web app"] {
        let top = f.project.join(dir);
        let remote = f.project.join(".remotes").join(dir);
        fs::create_dir_all(&remote).expect("the remote");
        git(&remote, &["init", "-q", "--bare", "-b", "trunk"]);
        crate::support::write_record(top.join("a.txt"), "theirs\n").expect("a file");
        git(&top, &["add", "a.txt"]);
        git(&top, &["commit", "-q", "-m", "on the remote"]);
        let at = remote.display().to_string();
        git(&top, &["remote", "add", "origin", &at]);
        git(&top, &["push", "-q", "origin", "HEAD:trunk", "HEAD:other"]);
        // The checkout itself is elsewhere, and keeps what its owner left in it.
        git(&top, &["reset", "-q", "--hard", "HEAD~1"]);
        git(&top, &["fetch", "-q"]);
        git(&top, &["remote", "set-head", "origin", "--delete"]);
        crate::support::write_record(top.join("mine.txt"), "unsaved\n").expect("the owner's file");
    }
    git(
        &f.project.join("api"),
        &["remote", "set-head", "origin", "trunk"],
    );
    (f, at)
}

pub fn known(f: &Fixture) {
    git(
        &f.project.join("web app"),
        &["remote", "set-head", "origin", "trunk"],
    );
}

pub fn ns(f: &Fixture, args: &[&str]) -> (String, i32) {
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .arg(args[0])
        .arg("--project")
        .arg(&f.project)
        .args(&args[1..])
        .current_dir(&f.project)
        .env("HOME", f.project.join(".home"))
        .env("XDG_CONFIG_HOME", f.project.join(".home/.config"))
        .env(
            "NIGHTSHIFT_PLUGIN_ROOT",
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift"),
        )
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR");
    without_worker_marks(&mut command);
    command.env_remove("NIGHTSHIFT_SHIFT");
    if args[0] != "start-shift" {
        command.env("NIGHTSHIFT_SHIFT", "later");
    }
    let (out, err, code) = execute(command, None);
    (format!("{out}{err}"), code)
}

pub fn start(f: &Fixture) -> (String, i32) {
    let args = [
        "start-shift",
        "--plan",
        "later",
        "--host",
        "claude",
        "--branch",
        "feat/later",
    ];
    ns(f, &args)
}

/// The plan started and armed.
pub fn started(name: &str, items: &str) -> Fixture {
    let (f, _) = planned(name, items);
    known(&f);
    let (said, code) = start(&f);
    assert_eq!(code, 0, "{said}");
    f.file("shifts/later/runtime/.shift-armed", "");
    f
}

pub fn runtime(f: &Fixture, agent: &str) -> PathBuf {
    let shift = f.project.join(".nightshift/shifts/later");
    if agent.is_empty() {
        shift.join("runtime")
    } else {
        shift.join("agents").join(agent).join("runtime")
    }
}

/// The worktree of the shift, or of `agent`, in `repository`.
pub fn place(f: &Fixture, agent: &str, repository: &str) -> PathBuf {
    worktree(
        &runtime(f, agent)
            .join("repository-worktrees")
            .join(repository),
    )
}

fn repositories(f: &Fixture, agent: &str) -> Vec<String> {
    let mut all: Vec<String> = fs::read_dir(runtime(f, agent).join("repository-worktrees"))
        .expect("the records")
        .map(|e| {
            e.expect("a record")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    all.sort();
    all
}

pub fn hand_out(f: &Fixture, item: &str, rest: &[&str]) -> (String, i32) {
    let mut args = vec!["start-agent", "--item", item];
    args.extend(rest);
    ns(f, &args)
}

pub fn commit(wt: &Path, file: &str, text: &str) {
    crate::support::write_record(wt.join(file), text).expect("a change");
    git(wt, &["add", file]);
    git(wt, &["commit", "-q", "-m", text]);
}

pub fn worktrees(top: &Path) -> usize {
    git(top, &["worktree", "list"]).lines().count()
}

#[test]
fn a_plan_offers_the_repositories_chosen_for_the_workspace_and_refuses_any_other() {
    use nightshift_application::app::{plan_edits, plans};
    let (f, _) = planned("workspace-plan-edit", ITEMS);
    assert_eq!(plans::repositories(&f.project), ["api", "web"]);
    let edit = serde_json::json!({ "op": "repositories", "item": "bb22", "names": ["unrelated"] });
    let refused = plan_edits::edit(&f.project, "later", &edit)
        .expect_err("it was not chosen for the workspace");
    assert!(format!("{refused:?}").contains("api, web"), "{refused:?}");
}

#[test]
fn a_repository_the_workspace_does_not_have_is_named_before_the_plan_moves() {
    use nightshift_application::app::plans;
    let (f, _) = planned(
        "workspace-gone",
        &ITEMS.replace("Repositories: web", "Repositories: web, gone"),
    );
    known(&f);
    let waits = f.project.join(".nightshift/plans/later/contract.md");
    let (said, code) = start(&f);
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("refuse repositories item 1") && said.contains("gone"),
        "{said}"
    );
    assert!(waits.is_file(), "{said}");

    // The branches offered are the ones no repository of the plan has in use.
    git(&f.project.join("api"), &["branch", "feature/free"]);
    let offered = plans::start_options(&f.project, "later").expect("the options");
    assert_eq!(
        (offered.branch, offered.branches),
        (None, vec!["feature/free".to_owned()])
    );
    crate::support::write_record(
        &waits,
        crate::support::read_record(&waits)
            .expect("the plan")
            .replace(", gone", ""),
    )
    .expect("the plan");
    let (said, code) = start(&f);
    assert_eq!(code, 0, "{said}");
}

#[test]
fn a_base_that_is_not_known_is_named_before_anything_is_made() {
    let (f, _) = planned("shift-bases", ITEMS);
    let (said, code) = start(&f);
    assert_eq!(code, 1, "{said}");
    let refused: Vec<&str> = said.lines().filter(|l| l.starts_with("refuse ")).collect();
    let [only] = refused.as_slice() else {
        panic!("web alone is refused: {said}");
    };
    assert!(
        only.contains("web") && only.contains("other, trunk") && only.contains("set-head"),
        "{said}"
    );
    assert!(crate::support::has_record(
        f.project.join(".nightshift/plans/later/contract.md")
    ));
    assert_eq!(worktrees(&f.project.join("api")), 1);

    known(&f);
    let (said, code) = start(&f);
    assert_eq!(code, 0, "{said}");
}

#[test]
fn deleting_a_shift_takes_its_branch_out_of_every_repository_it_worked_in() {
    let f = started("shift-deleted", ITEMS);
    let (said, code) = ns(&f, &["stop-shift"]);
    assert_eq!(code, 0, "{said}");
    commit(&place(&f, "", "web"), "web.txt", "work in web");
    commit(&place(&f, "", "api"), "api.txt", "work in api");
    let (said, code) = ns(&f, &["delete-shift", "--check"]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("feat/later") && said.contains('2'), "{said}");

    let trees = ["api", "web"].map(|name| place(&f, "", name).display().to_string());
    let refused = [
        "delete-shift",
        "--name",
        "later",
        "--worktree",
        &trees[0],
        "--branch",
        "feat/later",
    ];
    let (said, code) = ns(&f, &refused);
    assert_eq!(code, 2, "a worktree that stays needs it: {said}");
    let (said, code) = ns(
        &f,
        &[
            "delete-shift",
            "--name",
            "later",
            "--worktree",
            &trees[0],
            "--worktree",
            &trees[1],
            "--branch",
            "feat/later",
        ],
    );
    assert_eq!(code, 0, "{said}");
    for dir in ["api", "web app"] {
        let top = f.project.join(dir);
        assert_eq!(git(&top, &["branch", "--list", "feat/later"]).trim(), "");
        assert_eq!(worktrees(&top), 1);
        assert!(top.join("mine.txt").is_file(), "the owner's file stays");
    }
}

#[test]
fn a_file_to_copy_is_found_by_the_folder_of_its_repository() {
    let (f, _) = planned("shift-copies", ITEMS);
    known(&f);
    let rules =
        crate::support::read_record(f.project.join(".nightshift/rules.json")).expect("the rules");
    let named = rules.replace("\"copyIn\": []", "\"copyIn\": [\"web app/mine.txt\"]");
    assert_ne!(named, rules, "the rules name no file to copy");
    f.file("rules.json", &named);
    let (said, code) = start(&f);
    assert_eq!(code, 0, "{said}");
    // The repository in the folder `web app` is called `web`.
    assert_eq!(
        crate::support::read_record(place(&f, "", "web").join("mine.txt"))
            .ok()
            .as_deref(),
        Some("unsaved\n"),
        "{said}"
    );
    assert!(!place(&f, "", "api").join("mine.txt").exists(), "{said}");
}

#[test]
fn the_shift_and_its_builders_work_in_worktrees_of_the_repositories_in_scope() {
    let f = started("shift-worktrees", ITEMS);
    assert_eq!(repositories(&f, ""), ["api", "web"]);
    let (api, web) = (place(&f, "", "api"), place(&f, "", "web"));
    assert_eq!(api.parent(), web.parent(), "side by side");
    for (wt, dir) in [(&api, "api"), (&web, "web app")] {
        let top = f.project.join(dir);
        assert_eq!(git(wt, &["branch", "--show-current"]), "feat/later");
        assert_eq!(
            git(wt, &["rev-parse", "HEAD"]),
            git(&top, &["rev-parse", "origin/trunk"]),
            "{dir} starts from its own remote"
        );
        assert_eq!(git(&top, &["branch", "--show-current"]), "main");
        assert_eq!(
            crate::support::read_record(top.join("mine.txt"))
                .ok()
                .as_deref(),
            Some("unsaved\n")
        );
    }

    let (said, code) = hand_out(&f, "aa11", &["--custom", "quick"]);
    assert_eq!(code, 0, "{said}");
    commit(&api, "b.txt", "the coordinator's own");
    let (said, code) = hand_out(&f, "bb22", &["--custom", "quick"]);
    assert_eq!(code, 0, "{said}");
    for agent in ["builder-aa11", "builder-bb22"] {
        ended(&runtime(&f, agent));
    }
    assert_eq!(repositories(&f, "builder-aa11"), ["web"]);
    assert_eq!(repositories(&f, "builder-bb22"), ["api", "web"]);
    let theirs = place(&f, "builder-bb22", "api");
    assert_eq!(
        git(&theirs, &["branch", "--show-current"]),
        "feat/later-builder-bb22"
    );
    assert_eq!(
        git(&theirs, &["rev-parse", "HEAD"]),
        git(&api, &["rev-parse", "HEAD"]),
        "from the shift's commit there now"
    );
    let told = crate::support::read_record(runtime(&f, "builder-bb22").join("worker-output.log"))
        .expect("its output");
    let folder = theirs.parent().expect("a folder").display().to_string();
    assert!(told.trim_end().ends_with(&folder), "{told}");

    let (status, _) = ns(&f, &["status"]);
    for line in [
        format!("worktree api {} branch feat/later\n", shown(&api)),
        format!(
            "worktree web {} branch feat/later\n",
            nightshift_application::project::paths::shown(&web)
        ),
    ] {
        assert!(status.contains(&line), "{status}");
    }
    for (dir, files) in [("unrelated", 1), ("notes", 1)] {
        let left = fs::read_dir(f.project.join(dir)).expect("read").count();
        assert_eq!(left, files, "{dir} is as it was");
    }
    assert_eq!(worktrees(&f.project.join("unrelated")), 1);
}

#[test]
fn a_start_cut_short_goes_on_from_the_worktrees_it_made() {
    let f = started("shift-resumed", ITEMS);
    let (api, web) = (place(&f, "", "api"), place(&f, "", "web"));
    commit(&api, "b.txt", "kept");
    crate::support::write_record(api.join("half.txt"), "half\n").expect("unfinished work");
    // The second repository's worktree never came to be.
    let top = f.project.join("web app");
    git(
        &top,
        &["worktree", "remove", "--force", &web.display().to_string()],
    );
    git(&top, &["branch", "-D", "feat/later"]);
    let record = runtime(&f, "").join("repository-worktrees/web");
    let written = crate::support::read_record(&record).expect("its record");
    crate::support::write_record(&record, written.replace("ready=yes\n", ""))
        .expect("not ready yet");
    let head = git(&api, &["rev-parse", "HEAD"]);
    let (said, code) = start(&f);
    assert_eq!(code, 0, "{said}");
    assert_eq!(git(&web, &["branch", "--show-current"]), "feat/later");
    assert_eq!(git(&api, &["rev-parse", "HEAD"]), head);
    assert!(api.join("half.txt").is_file());
    // Its folder deleted by hand, the same branch is checked out there again.
    commit(&web, "c.txt", "kept too");
    let head = git(&web, &["rev-parse", "HEAD"]);
    fs::remove_dir_all(&web).expect("removed");
    let (said, code) = start(&f);
    assert_eq!(code, 0, "{said}");
    assert_eq!(git(&web, &["rev-parse", "HEAD"]), head);
    // Gone with its branch, the work in it cannot be gone on from: nothing is made in its place.
    git(
        &top,
        &["worktree", "remove", "--force", &web.display().to_string()],
    );
    git(&top, &["branch", "-m", "feat/later", "put-aside"]);
    let (said, code) = start(&f);
    assert!(
        code == 1 && said.contains("web: the folder") && said.contains("its branch feat/later"),
        "{said}"
    );
    assert!(!web.exists());
    git(&top, &["branch", "-m", "put-aside", "feat/later"]);
    let (said, code) = start(&f);
    assert_eq!(code, 0, "{said}");
    assert_eq!(git(&web, &["rev-parse", "HEAD"]), head);
    for dir in ["api", "web app"] {
        assert_eq!(worktrees(&f.project.join(dir)), 2, "no second one");
    }
}

#[test]
fn work_in_one_repository_alone_is_progress_of_the_shift() {
    let f = started("shift-progress", ITEMS);
    hand_out(&f, "bb22", &["--custom", "quick"]);
    ended(&runtime(&f, "builder-bb22"));
    let site =
        nightshift_application::project::site::Site::open(&f.project, Some("later".to_owned()))
            .expect("the site opens");
    let mut before = nightshift_application::shift::progress::read(&site);
    for (agent, repository) in [
        ("", "web"),
        ("builder-bb22", "web"),
        ("builder-bb22", "api"),
    ] {
        commit(&place(&f, agent, repository), "d.txt", "more");
        let now = nightshift_application::shift::progress::read(&site);
        assert!(now.since(&before.snapshot).moved(), "{agent} {repository}");
        before = now;
    }
    let now = nightshift_application::shift::progress::read(&site);
    assert!(now.since(&before.snapshot).proven_still());
}

#[test]
fn a_review_reads_every_repository_of_the_item_where_it_was_built() {
    let f = started("shift-review", ITEMS);
    hand_out(&f, "bb22", &["--custom", "quick"]);
    ended(&runtime(&f, "builder-bb22"));
    let web = place(&f, "builder-bb22", "web");
    commit(&web, "d.txt", "more");
    let before = worktrees(&f.project.join("web app"));
    let (said, code) = hand_out(&f, "bb22", &["--custom", "quick", "--review"]);
    assert_eq!(code, 0, "{said}");
    ended(&runtime(&f, "review-bb22"));
    for repository in ["api", "web"] {
        let wt = place(&f, "builder-bb22", repository);
        assert!(
            said.contains(&format!("ok reading {repository}: {}", shown(&wt))),
            "{said}"
        );
    }
    assert_eq!(worktrees(&f.project.join("web app")), before);
}

#[test]
fn a_builder_that_never_started_leaves_nothing_in_any_repository() {
    let f = started("shift-undone", ITEMS);
    crate::support::write_record(f.project.join(".refuse"), "").expect("the preparation fails");
    let (said, code) = hand_out(&f, "bb22", &["--custom", "quick"]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("prepare exited 3"), "{said}");
    for dir in ["api", "web app"] {
        let top = f.project.join(dir);
        assert_eq!(worktrees(&top), 2, "{said}");
        assert_eq!(git(&top, &["branch", "--list", "*builder*"]), "");
    }
    assert!(!runtime(&f, "builder-bb22").exists());
    assert_eq!(databases(&f), ["db-0-api", "db-0-web"], "nor a resource");
}

/// What the preparations made and no teardown took away.
pub fn databases(f: &Fixture) -> Vec<String> {
    let mut all: Vec<String> = fs::read_dir(&f.project)
        .expect("the workspace")
        .map(|e| {
            e.expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|n| n.starts_with("db-"))
        .collect();
    all.sort();
    all
}

#[test]
fn each_builder_has_an_index_and_resources_that_are_torn_down_once() {
    let f = started(
        "shift-resources",
        &format!("{ITEMS}- [ ] **3. Three.** <!-- id: cc33 -->\n  - Repositories: api\n"),
    );
    assert_eq!(databases(&f), ["db-0-api", "db-0-web"]);
    for (item, index) in [("aa11", "1"), ("bb22", "2")] {
        let (said, code) = hand_out(&f, item, &["--custom", "quick"]);
        assert_eq!(code, 0, "{said}");
        assert!(said.contains(&format!("ok index {index} - ")), "{said}");
        ended(&runtime(&f, &format!("builder-{item}")));
    }
    let made = ["db-0-api", "db-0-web", "db-1-web", "db-2-api", "db-2-web"];
    assert_eq!(databases(&f), made);
    let (status, _) = ns(&f, &["status"]);
    for line in [
        "resources later api: index 0, ready, db-0-api\n",
        "resources later-builder-bb22 web: index 2, ready, db-2-web\n",
    ] {
        assert!(status.contains(line), "{status}");
    }
    // One that goes on keeps its index and what was prepared for it, and the next gets another.
    commit(&place(&f, "builder-aa11", "web"), "b.txt", "some work");
    let (said, _) = hand_out(&f, "aa11", &["--custom", "quick"]);
    assert!(said.contains("ok index 1 - "), "{said}");
    ended(&runtime(&f, "builder-aa11"));
    assert_eq!(databases(&f), made);
    let (said, _) = hand_out(&f, "cc33", &["--custom", "slow"]);
    assert!(said.contains("ok index 3 - "), "{said}");

    // Stopped, the shift lets everything go that its own assignments made. A teardown that fails
    // stays on record for the next time.
    crate::support::write_record(f.project.join("db-9-other"), "someone else's\n")
        .expect("not the shift's");
    crate::support::write_record(f.project.join(".stuck"), "").expect("the teardown fails");
    let (said, code) = ns(&f, &["stop-shift"]);
    assert_eq!(code, 2, "{said}");
    assert_eq!(databases(&f).len(), 7);
    let (status, _) = ns(&f, &["status"]);
    assert!(
        status.contains("later api: index 0, teardown failed, db-0-api"),
        "{status}"
    );
    fs::remove_file(f.project.join(".stuck")).expect("settled");
    for _ in 0..2 {
        let (said, code) = ns(&f, &["stop-shift"]);
        assert_eq!(code, 0, "{said}");
        assert_eq!(databases(&f), ["db-9-other"]);
    }
    let torn = crate::support::read_record(f.project.join(".torn")).expect("what was torn down");
    assert_eq!(torn.lines().count(), 6, "each once: {torn}");

    // Started again, the shift has its resources back.
    fs::remove_file(f.project.join(".nightshift/shifts/later/STOP")).expect("the order is lifted");
    let (said, code) = start(&f);
    assert_eq!(code, 0, "{said}");
    assert_eq!(databases(&f), ["db-0-api", "db-0-web", "db-9-other"]);
}

#[test]
fn the_plans_limit_on_builders_holds_across_repositories_and_for_one_that_is_starting() {
    let (f, _) = planned("shift-limit", ITEMS);
    known(&f);
    let plan = f.project.join(".nightshift/plans/later/contract.md");
    let text = crate::support::read_record(&plan).expect("the plan");
    let limited = text.replace(
        "## Items",
        "## Run\n\n- Builders: at most 1 at once\n\n## Items",
    );
    crate::support::write_record(&plan, limited).expect("the limit");
    let (said, code) = start(&f);
    assert_eq!(code, 0, "{said}");
    f.file("shifts/later/runtime/.shift-armed", "");
    // Both at the same moment: one gets the place.
    let codes = std::thread::scope(|s| {
        let both = ["aa11", "bb22"].map(|item| {
            let f = &f;
            s.spawn(move || hand_out(f, item, &["--custom", "slow"]))
        });
        both.map(|one| one.join().expect("it answers"))
    });
    let refused: Vec<&String> = codes.iter().filter(|c| c.1 == 1).map(|c| &c.0).collect();
    let [one] = refused.as_slice() else {
        panic!("one of them waits: {codes:?}");
    };
    assert!(one.contains("1 of 1 are at work"), "{one}");
    ns(&f, &["stop-shift"]);
}

#[test]
fn a_filed_shift_lets_each_repositorys_worktrees_go_by_themselves() {
    let f = started("shift-filed", ITEMS);
    hand_out(&f, "bb22", &["--custom", "quick"]);
    ended(&runtime(&f, "builder-bb22"));
    for repository in ["api", "web"] {
        commit(&place(&f, "builder-bb22", repository), "b.txt", "a change");
    }
    let (said, code) = ns(&f, &["integrate", "--item", "bb22"]);
    assert_eq!(code, 0, "{said}");
    let shown = nightshift_application::app::shifts::diff(&f.project, "later")
        .expect("the run reads")
        .expect("its diff");
    assert_eq!(shown.branch, "feat/later");
    for path in ["b/api/b.txt", "b/web/b.txt"] {
        assert!(shown.patch.contains(path), "{}", shown.patch);
    }
    // The owner took the branch in one repository alone.
    let api = f.project.join("api");
    git(&api, &["merge", "-q", "--no-edit", "feat/later"]);
    let web = place(&f, "", "web");
    let theirs = place(&f, "builder-bb22", "api");
    let list = f.project.join(".nightshift/shifts/later/punch-list.md");
    let text = crate::support::read_record(&list).expect("the list");
    crate::support::write_record(&list, text.replace("- [ ]", "- [x]")).expect("ticked");
    let policy =
        crate::support::read_record(runtime(&f, "").join("shift-policy.json")).expect("the policy");
    let policy: serde_json::Value = serde_json::from_str(&policy).expect("it reads");
    let id = policy["shiftId"].as_str().expect("an id").to_owned();
    fs::remove_file(runtime(&f, "").join(".shift-armed")).expect("disarmed");
    f.file("shifts/later/runtime/.ended", &format!("shiftId={id}\n"));
    let (said, code) = ns(&f, &["archive-receipts"]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(worktrees(&api), 1, "{said}");
    assert!(!theirs.exists());
    // Unmerged work goes on being held by its branch, so its folder goes too.
    assert!(!web.exists(), "{said}");
    let held = git(
        &f.project.join("web app"),
        &["ls-tree", "--name-only", "feat/later"],
    );
    assert!(held.lines().any(|name| name == "b.txt"), "{held}");
    assert_eq!(databases(&f), Vec::<String>::new());
    let branches = git(&api, &["branch", "--list", "feat/*"]);
    assert_eq!(branches.lines().count(), 2, "branches stay: {branches}");
}

#[test]
fn each_repositorys_own_gates_are_tried_in_it_before_the_shift() {
    let (f, _) = planned("shift-baseline", ITEMS);
    known(&f);
    let plan = f.project.join(".nightshift/plans/later/contract.md");
    let text = crate::support::read_record(&plan).expect("the plan");
    let gates = "## Gates\n\n- api: `git rev-parse --verify main`\n- web: `git rev-parse --verify nothing`\n\n## Items";
    crate::support::write_record(&plan, text.replace("## Items", gates)).expect("the gates");
    let (said, code) = start(&f);
    assert_eq!(code, 0, "{said}");
    // PowerShell, which runs a gate on Windows, says 1 for a program that failed with any status.
    let exit = if cfg!(windows) { 1 } else { 128 };
    let red = format!(
        "warn gate-baseline red before the shift (exit {exit}): git rev-parse --verify nothing"
    );
    assert!(said.contains(&red), "{said}");
    assert_eq!(said.matches("gate-baseline red").count(), 1, "{said}");
}

#[test]
fn a_vote_is_for_a_candidates_commits_in_every_repository() {
    let f = started(
        "shift-votes",
        "- [ ] **1. One.** <!-- id: aa11 -->\n  - Candidates: 2\n    - quick\n    - quick\n  - Judge: quick; quick\n  - Judging: majority vote\n",
    );
    let compete = |rest: &[&str]| {
        let mut args = vec!["competition", rest[0], "--item", "aa11"];
        args.extend(&rest[1..]);
        ns(&f, &args)
    };
    let (said, code) = compete(&["start"]);
    assert_eq!(code, 0, "{said}");
    for (agent, repository) in [("builder1-aa11", "api"), ("builder2-aa11", "web")] {
        ended(&runtime(&f, agent));
        commit(&place(&f, agent, repository), "b.txt", "a change");
    }
    let examined = || {
        let (shown, _) = compete(&["show"]);
        let line = shown.lines().find_map(|l| l.strip_prefix("examined "));
        line.unwrap_or_else(|| panic!("what is on offer: {shown}"))
            .to_owned()
    };
    let vote = |on: &str| {
        let why = ["--why", "It reads best."];
        let mut args = vec!["vote", "--judge", "1", "--candidate", "1", "--examined", on];
        args.extend(why);
        compete(&args)
    };
    // Both repositories count, the one a candidate left as it was included.
    let before = examined();
    let web = place(&f, "builder1-aa11", "web");
    let tip = |wt: &Path| git(wt, &["rev-parse", "--short=10", "HEAD"]);
    let own = [tip(&place(&f, "builder1-aa11", "api")), tip(&web)].join("+");
    assert!(before.starts_with(&format!("1={own},2=")), "{before}");

    // The Judges end without a vote, so one can be recorded for them.
    let (said, code) = compete(&["start", "--judges"]);
    assert_eq!(code, 0, "{said}");
    for agent in ["judge1-aa11", "judge2-aa11"] {
        ended(&runtime(&f, agent));
    }
    commit(&web, "c.txt", "a change in the other repository alone");
    assert_ne!(examined(), before);
    let (said, code) = vote(&before);
    assert!(
        code == 2 && said.contains("changed since it was examined: candidate 1"),
        "{said}"
    );
    let (said, code) = vote(&examined());
    assert_eq!(code, 0, "{said}");
}

#[test]
fn the_coordinators_name_is_the_branch_in_every_repository() {
    let both = "- [ ] **1. One.** <!-- id: aa11 -->\n  - Repositories: web, api\n";
    let (f, _) = planned("ws-name", both);
    known(&f);
    let (said, code) = ns(&f, &["start-shift", "--plan", "later", "--host", "claude"]);
    assert_eq!(code, 0, "{said}");
    let branch = |repository: &str| {
        let out = Command::new("git")
            .args(["branch", "--show-current"])
            .current_dir(place(&f, "", repository))
            .output()
            .expect("git runs");
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    };
    let own = branch("web");
    assert_eq!(branch("api"), own);

    // A name one repository has already is refused in all of them.
    let api = f.project.join("api");
    let taken = Command::new("git")
        .args(["branch", "feat/taken"])
        .current_dir(&api)
        .status();
    assert!(taken.is_ok_and(|s| s.success()));
    let (said, code) = ns(&f, &["name-branch", "--name", "feat/taken"]);
    assert_eq!(code, 1, "{said}");
    assert_eq!((branch("web"), branch("api")), (own.clone(), own));

    let (said, code) = ns(&f, &["name-branch", "--name", "feat/export"]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(
        (branch("web"), branch("api")),
        ("feat/export".into(), "feat/export".into())
    );
    let (said, code) = ns(&f, &["start-shift", "--plan", "later", "--host", "claude"]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(branch("api"), "feat/export");
}
