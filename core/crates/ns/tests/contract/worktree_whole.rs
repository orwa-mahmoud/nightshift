//! A worktree whose worker was told that it goes is deleted whole once its work is merged; what must
//! stay is in the worker's keep folder. Changes nobody committed and a program at work are put to the
//! Coordinator, and with the setting off nothing goes at all.

use std::fs;
#[cfg(unix)]
use std::path::Path;
use std::path::PathBuf;
#[cfg(unix)]
use std::process::{Child, Command, Stdio};

use nightshift_application::project::paths::shown;

use crate::competition::shift;
use crate::reading::{agent, git, worktree};
use crate::support::{native_hook, Fixture, HookCall};
use crate::workspace_shift::commit;
use crate::worktree_cleanup::{
    approval, archived, built, chosen, edit, ignore, kept, log, merged, night, tick, ONE,
};

/// The keep folder of `worker` in the shift `night`.
fn keep(f: &Fixture, worker: &str) -> PathBuf {
    f.project.join(".nightshift/shifts/night/keep").join(worker)
}

/// What the hook `hook` of the conversation that works the shift `night` says.
fn hook(f: &Fixture, hook: &str) -> String {
    f.file("shifts/night/runtime/.shift-session", "s1\n\n\n\nclaude\n");
    let call = HookCall {
        host: "claude",
        hook,
        payload: r#"{"session_id":"s1","hook_event_name":"PostToolUse","tool_name":"Read","tool_input":{}}"#,
        env: &|project| vec![("CLAUDE_PROJECT_DIR".into(), project.display().to_string())],
    };
    let (out, err, code) = native_hook(f, &call);
    assert_eq!(code, 0, "{err}");
    out + &err
}

/// A program at work in `folder`.
#[cfg(unix)]
fn at_work(folder: &Path) -> Child {
    Command::new("sleep")
        .arg("120")
        .current_dir(folder)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("a program")
}

fn off(f: &Fixture) {
    edit(
        &f.project
            .join(".nightshift/shifts/night/runtime/shift-policy.json"),
        "\"autoRemoveMergedWorktrees\": true",
        "\"autoRemoveMergedWorktrees\": false",
    );
}

#[test]
fn every_ignored_file_goes_and_the_keep_folder_outlives_the_archive() {
    let f = shift("whole-ignored", ONE);
    ignore(&f, "notes.local\n.env\nout/\nbuild/\n");
    let wt = built(&f);
    let told = crate::support::read_record(agent(&f, "builder-aa11").join("worker-output.log"))
        .expect("what the worker was told");
    let own = keep(&f, "builder-aa11");
    assert!(
        told.contains("deleted whole once your work is merged")
            && told.replace('\\', "/").contains(&shown(&own)),
        "{told}"
    );
    for file in ["notes.local", ".env", "out/result.csv", "build/notes.md"] {
        let at = wt.join(file);
        fs::create_dir_all(at.parent().expect("a folder")).expect("made");
        crate::support::write_record(at, "only here\n").expect("written");
    }
    crate::support::write_record(own.join("result.csv"), "1,2\n").expect("kept");
    let branch = git(&wt, &["branch", "--show-current"]);
    merged(&f);
    tick(&f, "night", "aa11");
    let (said, code) = night(&f, &["release-worktrees"]);
    assert_eq!(code, 0, "{said}");
    assert!(!wt.exists(), "{said}");
    assert!(git(&f.project, &["branch", "--list", &branch]).contains(&branch));
    assert!(own.join("result.csv").is_file());

    archived(&f);
    let filed = f
        .project
        .join(".nightshift/archive/night/keep/builder-aa11/result.csv");
    assert_eq!(
        crate::support::read_record(filed).expect("archived with it"),
        "1,2\n"
    );
}

#[test]
fn changes_nobody_committed_are_put_to_the_coordinator_and_go_once_it_discards_them() {
    let f = shift("whole-changes", ONE);
    ignore(&f, ".env\n");
    let wt = built(&f);
    merged(&f);
    tick(&f, "night", "aa11");
    crate::support::write_record(wt.join("half.txt"), "half\n").expect("an edit");
    crate::support::write_record(wt.join(".env"), "KEY=1\n").expect("ignored");
    let said = kept(&f, &wt);
    assert!(said.contains("not committed: half.txt"), "{said}");

    let told = hook(&f, "pulse");
    assert!(
        told.contains("half.txt") && told.contains("release-worktrees --shift night --worktree"),
        "{told}"
    );
    let again = hook(&f, "pulse");
    assert!(!again.contains("half.txt"), "said once: {again}");

    let (said, _) = chosen(&f, &wt, &[]);
    let seen = approval(&said);
    let (said, code) = chosen(&f, &wt, &["--losing", &seen]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("--why") && wt.is_dir(), "{said}");
    let why = ["--losing", &seen, "--why", "an old try, built anew since"];
    let (said, code) = chosen(&f, &wt, &why);
    assert_eq!(code, 0, "{said}");
    assert!(!wt.exists(), "{said}");
    let log = log(&f, "night");
    assert!(
        log.contains("half.txt - an old try, built anew since"),
        "{log}"
    );
    // The shift goes on with its record: the work is still known as merged.
    let (status, _) = night(&f, &["status"]);
    assert!(status.contains("1 commit(s), merged into"), "{status}");
}

#[test]
fn a_change_that_is_committed_and_merged_lets_the_folder_go() {
    let f = shift("whole-commits", ONE);
    let wt = built(&f);
    merged(&f);
    tick(&f, "night", "aa11");
    commit(&wt, "later.txt", "it counted after all");
    merged(&f);
    let (said, _) = night(&f, &["release-worktrees"]);
    assert!(!wt.exists(), "{said}");
    let own = f
        .project
        .join(".nightshift/shifts/night/runtime/shift-worktree");
    assert!(worktree(&own).join("later.txt").is_file());
}

#[cfg(unix)]
#[test]
fn a_program_at_work_is_named_to_the_coordinator_and_the_folder_goes_once_it_ended() {
    let f = shift("whole-program", ONE);
    let wt = built(&f);
    merged(&f);
    tick(&f, "night", "aa11");
    let mut program = at_work(&wt);
    let said = kept(&f, &wt);
    let named = format!("sleep (process {})", program.id());
    assert!(said.contains(&named), "{said}");
    let told = hook(&f, "pulse");
    assert!(
        told.contains(&named) && told.contains("Stop it, or leave it"),
        "{told}"
    );
    assert_eq!(log(&f, "night").matches("sleep (process").count(), 1);
    program.kill().expect("stopped");
    program.wait().expect("reaped");
    let (said, _) = night(&f, &["release-worktrees"]);
    assert!(!wt.exists(), "{said}");
}

/// Nobody looks at the worktree between the last tick and the end, so the end asks, once.
#[test]
fn the_end_of_the_shift_waits_once_for_the_decision() {
    let f = shift("whole-end", ONE);
    let wt = built(&f);
    merged(&f);
    crate::support::write_record(wt.join("half.txt"), "half\n").expect("an edit");
    tick(&f, "night", "aa11");
    f.file("shifts/night/receipts/01-one-aa11.md", "# One\n\nDone.\n");
    f.file("shifts/night/receipts/architecture.md", "# Shape\n");
    let first = hook(&f, "clock-out-gate");
    assert!(first.contains("half.txt"), "{first}");
    let armed = f
        .project
        .join(".nightshift/shifts/night/runtime/.shift-armed");
    assert!(armed.is_file(), "the shift goes on");
    let second = hook(&f, "clock-out-gate");
    assert!(!second.contains("half.txt"), "{second}");
    assert!(!armed.is_file(), "it ends: {second}");
    assert!(wt.join("half.txt").is_file());
}

/// The files decide whether the question is new: fewer of them ask nothing, and one more is asked
/// about also when the sentence only counts it.
#[test]
fn only_a_file_the_coordinator_was_not_told_of_is_asked_about() {
    const ASKED: &str = "stays for you to decide";
    let f = shift("whole-anew", ONE);
    let wt = built(&f);
    merged(&f);
    tick(&f, "night", "aa11");
    let change = |name: &str| {
        crate::support::write_record(wt.join(name), "half\n").expect("an edit");
    };
    for n in 1..=7 {
        change(&format!("f{n}.txt"));
    }
    kept(&f, &wt);
    let told = hook(&f, "pulse");
    assert!(told.contains(ASKED), "{told}");

    fs::remove_file(wt.join("f7.txt")).expect("taken back");
    kept(&f, &wt);
    let fewer = hook(&f, "pulse");
    assert!(!fewer.contains(ASKED), "{fewer}");

    fs::remove_file(wt.join("f6.txt")).expect("taken back");
    change("f8.txt");
    kept(&f, &wt);
    let other = hook(&f, "pulse");
    assert!(other.contains(ASKED), "{other}");
}

#[test]
fn with_the_setting_off_nobody_is_told_and_nothing_goes() {
    let f = shift("whole-off", ONE);
    off(&f);
    let wt = built(&f);
    let told = crate::support::read_record(agent(&f, "builder-aa11").join("worker-output.log"))
        .expect("what the worker was told");
    assert!(!told.contains("deleted"), "{told}");
    assert!(!keep(&f, "builder-aa11").exists());
    merged(&f);
    tick(&f, "night", "aa11");
    crate::support::write_record(wt.join("half.txt"), "half\n").expect("an edit");
    kept(&f, &wt);
    assert!(!hook(&f, "pulse").contains("half.txt"));
    let (said, _) = chosen(&f, &wt, &["--losing", "x", "--why", "y"]);
    assert!(said.contains("autoRemoveMergedWorktrees is off"), "{said}");
    fs::remove_file(wt.join("half.txt")).expect("taken back");

    let own = worktree(
        &f.project
            .join(".nightshift/shifts/night/runtime/shift-worktree"),
    );
    let branch = git(&own, &["branch", "--show-current"]);
    git(&f.project, &["merge", "-q", "--no-edit", &branch]);
    archived(&f);
    assert!(wt.is_dir() && own.is_dir(), "both stay after the archive");
}

#[test]
fn the_shifts_own_worktree_goes_with_the_archive_once_only_a_branch_holds_its_work() {
    let f = shift("whole-own", ONE);
    let own = worktree(
        &f.project
            .join(".nightshift/shifts/night/runtime/shift-worktree"),
    );
    crate::support::write_record(own.join("built.txt"), "work\n").expect("work");
    git(&own, &["add", "built.txt"]);
    git(&own, &["commit", "-qm", "Build it"]);
    crate::support::write_record(keep(&f, "coordinator").join("plan.md"), "mine\n").expect("kept");
    let (said, code) = night(&f, &["start-preflight", "--phase", "worktree"]);
    assert_eq!(code, 0, "{said}");
    let folder = shown(&keep(&f, "coordinator"));
    assert!(
        said.contains("ok keep This worktree is deleted once the shift is archived")
            && said.replace('\\', "/").contains(&folder),
        "{said}"
    );
    archived(&f);
    assert!(!own.exists());
    let filed = f
        .project
        .join(".nightshift/archive/night/keep/coordinator/plan.md");
    assert!(filed.is_file());
}

#[test]
fn a_file_only_the_shifts_own_worktree_holds_keeps_it_at_the_archive() {
    let f = shift("whole-private", ONE);
    ignore(&f, "notes.local\n");
    let own = worktree(
        &f.project
            .join(".nightshift/shifts/night/runtime/shift-worktree"),
    );
    crate::support::write_record(own.join("notes.local"), "only here\n").expect("ignored");
    let (_, code) = night(&f, &["start-preflight", "--phase", "worktree"]);
    assert_eq!(code, 0);
    archived(&f);
    assert!(own.join("notes.local").is_file());
}

/// Git's own file watcher holds a worktree for as long as it runs.
#[cfg(target_os = "macos")]
#[test]
fn a_worktree_only_gits_watcher_holds_goes_and_the_other_watchers_run_on() {
    let f = shift("whole-watcher", ONE);
    let wt = built(&f);
    merged(&f);
    tick(&f, "night", "aa11");
    for folder in [&wt, &f.project] {
        git(folder, &["fsmonitor--daemon", "start"]);
    }
    let held = nightshift_application::system::process::inside(&wt).expect("what is in it");
    let [watcher] = held.as_slice() else {
        panic!("only its watcher: {held:?}");
    };
    let (said, code) = night(&f, &["release-worktrees"]);
    let other = git(&f.project, &["fsmonitor--daemon", "status"]);
    git(&f.project, &["fsmonitor--daemon", "stop"]);
    assert_eq!(code, 0, "{said}");
    assert!(!wt.exists(), "{said}");
    assert!(other.contains("is watching"), "{other}");
    let left = Command::new("ps")
        .args(["-p", &watcher.pid.to_string()])
        .stdout(Stdio::null())
        .status()
        .expect("the process list");
    assert!(!left.success(), "its watcher ended");
}

/// Git finds a watcher by its socket, and says that none runs once the socket is gone.
#[cfg(target_os = "macos")]
#[test]
fn a_watcher_git_no_longer_finds_ends_with_its_worktree_and_no_other_one_does() {
    let f = shift("whole-lost-watcher", ONE);
    let wt = built(&f);
    merged(&f);
    tick(&f, "night", "aa11");
    for folder in [&wt, &f.project] {
        git(folder, &["fsmonitor--daemon", "start"]);
        let socket = git(
            folder,
            &[
                "rev-parse",
                "--path-format=absolute",
                "--git-path",
                "fsmonitor--daemon.ipc",
            ],
        );
        std::fs::remove_file(socket.trim()).expect("its socket");
    }
    let inside = |folder: &Path| {
        nightshift_application::system::process::inside(folder).expect("what is in it")
    };
    let [watcher] = inside(&wt).try_into().expect("only its watcher");
    let (said, code) = night(&f, &["release-worktrees"]);
    let other = inside(&f.project);
    let ended = !nightshift_application::system::process::commands()
        .expect("the process list")
        .iter()
        .any(|(pid, _)| *pid == watcher.pid);
    for one in &other {
        assert!(nightshift_application::system::process::signal(
            one.pid,
            nightshift_application::system::process::Signal::Term
        ));
    }
    assert_eq!(code, 0, "{said}");
    assert!(!wt.exists(), "{said}");
    assert!(ended, "its watcher ended");
    assert_eq!(
        other.len(),
        1,
        "the project's own watcher runs on: {other:?}"
    );
}
