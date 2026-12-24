//! `ns start-shift` starts a waiting plan as a shift of its own: the plan's whole folder moved once
//! into `shifts/`, its punch list active in place with its record beside it, the scaffold, the
//! shift's worktree rule, the Start phases, and every refusal.

use std::path::Path;
use std::process::Command;

use regex::Regex;

use crate::support::{compare_writes_as, Fixture};

const TEMPLATE: &str =
    include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json");

fn normal(t: &str) -> String {
    let rules = [
        r"[0-9]{4}-[0-9]{2}-[0-9]{2}([ T][0-9:]{5,8})?( \(UTC[+-][0-9:]+\))?Z?",
        r"\b[0-9a-f]{64}\b",
        r"\b[0-9a-f]{16}\b",
        r"\b[0-9a-f]{12}\.[0-9a-f]{12}\.[0-9a-f]{12}\b",
        r"id: [a-z][a-z0-9]{3} ",
        r"(?m)^item\t[a-z][a-z0-9]{3}\t",
        r"\b[0-9a-f]{7}\b",
        r"\b1[0-9]{9}\b",
    ];
    rules.iter().fold(t.to_owned(), |t, re| {
        Regex::new(re)
            .expect("compiles")
            .replace_all(&t, "<v>")
            .into_owned()
    })
}

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "T")
        .env("GIT_AUTHOR_EMAIL", "t@example.com")
        .env("GIT_COMMITTER_NAME", "T")
        .env("GIT_COMMITTER_EMAIL", "t@example.com")
        .env("GIT_AUTHOR_DATE", "1797000000 +0000")
        .env("GIT_COMMITTER_DATE", "1797000000 +0000")
        .output()
        .expect("git runs")
        .status
        .success();
    assert!(ok, "git {args:?}");
}

const PLAN: &str = "# Punch List — Night Work\n\n## Shift contract\n\nWork it.\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n";

fn site(f: &Fixture) {
    f.file("state-version", "4\n");
    f.file("rules.json", TEMPLATE);
    f.file("plans/night-work/punch-list.md", PLAN);
    std::fs::write(f.project.join(".gitignore"), ".nightshift/\n").expect("an ignore");
    git(&f.project, &["init", "-q", "-b", "main"]);
    git(&f.project, &["config", "user.name", "Runner"]);
    git(&f.project, &["add", ".gitignore"]);
    git(&f.project, &["commit", "-q", "-m", "start"]);
}

fn args(rest: &'static [&'static str]) -> impl Fn(&Path) -> Vec<String> {
    move |p| {
        let mut v = vec![
            "--project".to_owned(),
            p.display().to_string(),
            "--host".into(),
            "claude".into(),
        ];
        v.extend(rest.iter().map(|s| (*s).to_owned()));
        v
    }
}

fn case(name: &str, build: impl Fn(&Fixture), rest: &'static [&'static str]) {
    compare_writes_as("start-shift", name, build, args(rest), &normal);
}

#[test]
fn a_plan_starts_as_a_shift_as_the_shell_starts_it() {
    case("sr-new", site, &["--plan", "Night Work"]);
    case(
        "sr-branch",
        site,
        &["--plan", "Night Work", "--branch", "feature/night"],
    );
    case(
        "sr-again",
        |f| {
            site(f);
            f.file("shifts/night-work/.shift-id", "unknown\n");
            f.file("shifts/night-work/punch-list.md", PLAN);
        },
        &["--plan", "Night Work"],
    );
    case(
        "sr-other-list",
        |f| {
            site(f);
            f.file("shifts/night-work/.shift-id", "unknown\n");
            f.file(
                "shifts/night-work/punch-list.md",
                "# Punch List — Something Else\n",
            );
        },
        &["--plan", "Night Work"],
    );
}

#[test]
fn start_shift_refuses_as_the_shell_refuses() {
    case("sr-no-plan", site, &["--plan", "Nothing Here"]);
    case("sr-symbols", site, &["--plan", "!!!"]);
    case(
        "sr-bad-branch",
        site,
        &["--plan", "Night Work", "--branch", "a..b"],
    );
    case(
        "sr-settings",
        site,
        &["--plan", "Night Work", "--settings", "bob"],
    );
    case(
        "sr-bad-model",
        site,
        &["--plan", "Night Work", "--model", "-x"],
    );
    case(
        "sr-one-shift",
        |f| {
            site(f);
            f.file("state-version", "2\n");
        },
        &["--plan", "Night Work"],
    );
    case("sr-no-plan-arg", site, &[]);
    for (name, flags) in [
        ("sr-bad-host", &["--plan", "x", "--host", "nobody"][..]),
        ("sr-bogus", &["--bogus"][..]),
        ("sr-no-value", &["--plan"][..]),
    ] {
        let flags: &'static [&'static str] = flags;
        compare_writes_as(
            "start-shift",
            name,
            site,
            move |p| {
                let mut v = vec!["--project".to_owned(), p.display().to_string()];
                v.extend(flags.iter().map(|s| (*s).to_owned()));
                v
            },
            &normal,
        );
    }
}

#[test]
fn a_started_run_holds_the_plan_its_record_and_its_worktree() {
    let f = Fixture::new("sr-check");
    site(&f);
    let text = start(&f);
    let ns = f.project.join(".nightshift");
    assert!(text.contains("ok shift night-work\n"), "{text}");
    assert!(text.contains("ok worktree "), "{text}");
    assert!(
        text.contains("ok plan night-work moved to .nightshift/shifts/night-work\n"),
        "{text}"
    );
    assert!(text.contains("ok record started by Runner\n"), "{text}");
    assert!(!ns.join("plans/night-work").exists());
    assert!(ns.join("shifts/night-work/.plan-id").is_file(), "{text}");
    assert!(
        std::fs::read_to_string(ns.join("shifts/night-work/punch-list.md"))
            .is_ok_and(|t| t.contains("1. One."))
    );
    let record =
        std::fs::read_to_string(ns.join("shifts/night-work/plan-record.md")).unwrap_or_default();
    assert!(
        record.contains("- started · Runner · ") && record.contains(" · shift night-work"),
        "{record}"
    );
}

/// `ns start-shift` of the Night Work plan, its output.
fn start(f: &Fixture) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_ns"))
        .arg("start-shift")
        .args(args(&["--plan", "Night Work"])(&f.project))
        // The person's own folder, where the name they set would be.
        .env("XDG_CONFIG_HOME", f.project.join(".config"))
        .env("APPDATA", f.project.join(".config"))
        .env_remove("NIGHTSHIFT_SHIFT")
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR")
        .output()
        .expect("ns runs");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

const NEWER: &str = "# Punch List — Night Work\n\n## Shift contract\n\nWork it.\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n- [ ] **2. Two.**\n";

/// The identity a plan or shift folder holds.
fn identity(dir: &Path) -> String {
    std::fs::read_to_string(dir.join(".plan-id")).unwrap_or_default()
}

#[test]
fn a_second_start_of_the_same_plan_finishes_its_shift_and_starts_no_other() {
    let f = Fixture::new("sr-again");
    site(&f);
    let ns = f.project.join(".nightshift");
    let first = start(&f);
    let id = identity(&ns.join("shifts/night-work"));
    let again = start(&f);
    assert!(again.contains("ok shift night-work\n"), "{again}");
    assert!(!again.contains("moved"), "{again}");
    let shifts: Vec<_> = std::fs::read_dir(ns.join("shifts"))
        .expect("the shifts folder")
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.'))
        .collect();
    assert_eq!(shifts, ["night-work"], "{first}{again}");
    assert!(id.starts_with("id="), "{first}");
    assert_eq!(identity(&ns.join("shifts/night-work")), id);
    let id = id.lines().next().unwrap_or_default();
    let id = id.trim_start_matches("id=").to_owned();
    let by_id = Command::new(env!("CARGO_BIN_EXE_ns"))
        .arg("start-shift")
        .args([
            "--project",
            &f.project.display().to_string(),
            "--host",
            "claude",
            "--plan",
            &id,
        ])
        .env_remove("NIGHTSHIFT_SHIFT")
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR")
        .output()
        .expect("ns runs");
    let by_id = String::from_utf8_lossy(&by_id.stdout).into_owned();
    assert!(by_id.contains("ok shift night-work\n"), "{by_id}");
}

#[test]
fn a_new_plan_with_a_started_plans_title_is_a_shift_of_its_own() {
    let f = Fixture::new("sr-fresh");
    site(&f);
    let ns = f.project.join(".nightshift");
    let read = |file: &str| std::fs::read_to_string(ns.join(file)).unwrap_or_default();
    start(&f);
    let worked =
        read("shifts/night-work/punch-list.md").replace("- [ ] **1. One.**", "- [x] **1. One.**");
    f.file("shifts/night-work/punch-list.md", &worked);
    f.file("plans/night-work/punch-list.md", NEWER);
    let text = start(&f);
    assert!(
        text.contains("ok plan night-work moved to .nightshift/shifts/night-work-shift-2\n"),
        "{text}"
    );
    assert_eq!(read("shifts/night-work/punch-list.md"), worked, "{text}");
    assert!(
        read("shifts/night-work-shift-2/punch-list.md").contains("2. Two."),
        "{text}"
    );
    let (old, new) = (
        identity(&ns.join("shifts/night-work")),
        identity(&ns.join("shifts/night-work-shift-2")),
    );
    assert!(new.starts_with("id=") && new != old, "{old} {new}");
    assert!(!ns.join("plans/night-work").exists(), "{text}");
}

#[test]
fn a_plan_edited_while_start_reads_it_is_never_lost() {
    let f = Fixture::new("sr-edited");
    site(&f);
    let ns = f.project.join(".nightshift");
    // The lock Start takes for the move is held, as by an edit being saved: nothing moves.
    let lock = ns.join("runtime/.lock.d");
    std::fs::create_dir_all(&lock).expect("the lock folder");
    std::fs::write(lock.join("pid"), format!("{}\n", std::process::id())).expect("the holder");
    let out = Command::new(env!("CARGO_BIN_EXE_ns"))
        .arg("start-shift")
        .args(args(&["--plan", "Night Work"])(&f.project))
        .env_remove("NIGHTSHIFT_SHIFT")
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR")
        .output()
        .expect("ns runs");
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert!(text.contains("refuse lock "), "{text}");
    assert_eq!(
        std::fs::read_to_string(ns.join("plans/night-work/punch-list.md")).unwrap_or_default(),
        PLAN
    );
    assert!(!ns.join("shifts/night-work").exists(), "{text}");
}

#[test]
fn a_move_cut_short_is_settled_before_start_goes_on() {
    let f = Fixture::new("sr-cut");
    site(&f);
    let ns = f.project.join(".nightshift");
    // A copy that stopped before it was verified: the plan still waits, a hidden partial copy
    // and the journal are left.
    let partial = ns.join("shifts/.moving-night-work");
    std::fs::create_dir_all(&partial).expect("the partial copy");
    std::fs::write(partial.join("punch-list.md"), "# Punch").expect("a partial file");
    std::fs::create_dir_all(ns.join("runtime/moves")).expect("the journals");
    std::fs::write(
        ns.join("runtime/moves/night-work.move"),
        format!(
            "from={}\nto={}\n",
            ns.join("plans/night-work").display(),
            ns.join("shifts/night-work").display()
        ),
    )
    .expect("the journal");
    let text = start(&f);
    assert!(text.contains("ok move rolled back"), "{text}");
    assert!(text.contains("ok shift night-work\n"), "{text}");
    assert!(
        !partial.exists() && !ns.join("plans/night-work").exists(),
        "{text}"
    );
    assert!(
        ns.join("shifts/night-work/punch-list.md").is_file(),
        "{text}"
    );
    assert!(!ns.join("runtime/moves/night-work.move").exists(), "{text}");
}

#[test]
fn a_project_on_layout_3_is_refused_with_the_migration_command() {
    let f = Fixture::new("sr-layout-3");
    site(&f);
    f.file("state-version", "3\n");
    let out = Command::new(env!("CARGO_BIN_EXE_ns"))
        .arg("start-shift")
        .args(args(&["--plan", "Night Work"])(&f.project))
        .env_remove("NIGHTSHIFT_SHIFT")
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR")
        .output()
        .expect("ns runs");
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert_eq!(text.lines().count(), 1, "{text}");
    assert!(text.contains("ns migrate-state --apply"), "{text}");
    assert!(f
        .project
        .join(".nightshift/plans/night-work/punch-list.md")
        .is_file());
}

#[test]
fn a_start_that_names_no_agent_runs_on_the_one_the_plan_names() {
    let bare = |f: &Fixture, plan: &str| {
        let out = Command::new(env!("CARGO_BIN_EXE_ns"))
            .args(["start-shift", "--plan", plan, "--project"])
            .arg(&f.project)
            .env_remove("NIGHTSHIFT_SHIFT")
            .env_remove("CLAUDE_PROJECT_DIR")
            .env_remove("CODEX_PROJECT_DIR")
            .output()
            .expect("ns runs");
        (
            out.status.code(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    };
    let f = Fixture::new("sr-main");
    site(&f);
    let (code, _, err) = bare(&f, "Night Work");
    assert_eq!(code, Some(2), "{err}");
    assert!(err.contains("--host is required"), "{err}");
    let (code, out, err) = bare(&f, "Night Wrok");
    assert_eq!(code, Some(1), "{out}{err}");
    assert!(
        out.contains("there is no waiting plan named Night Wrok") && out.contains("night-work"),
        "the plan is what is wrong, not its agent: {out}"
    );
    f.file(
        "plans/night-work/punch-list.md",
        &PLAN.replace(
            "## Items",
            "## Run\n\n- Main: codex model gpt effort high\n\n## Items",
        ),
    );
    let (code, out, err) = bare(&f, "Night Work");
    assert_eq!(code, Some(0), "{out}{err}");
    assert!(
        out.contains("ok main codex model gpt effort high\n"),
        "{out}"
    );
    assert!(out.contains("ok shift night-work\n"), "{out}");
}

#[test]
fn a_start_that_names_only_a_model_keeps_it_over_the_plans_own() {
    let f = Fixture::new("sr-model-alone");
    site(&f);
    f.file(
        "plans/night-work/punch-list.md",
        &PLAN.replace(
            "## Items",
            "## Run\n\n- Main: codex model gpt effort high\n\n## Items",
        ),
    );
    let out = Command::new(env!("CARGO_BIN_EXE_ns"))
        .args(["start-shift", "--plan", "Night Work", "--project"])
        .arg(&f.project)
        .args(["--model", "other"])
        .env_remove("NIGHTSHIFT_SHIFT")
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR")
        .output()
        .expect("ns runs");
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{text}");
    assert!(text.contains("ok main codex model other\n"), "{text}");
}

#[cfg(unix)]
#[test]
fn a_plan_waits_where_it_is_while_the_git_folder_is_closed() {
    use std::os::unix::fs::PermissionsExt;

    let f = Fixture::new("sr-git-closed");
    site(&f);
    let ns = f.project.join(".nightshift");
    let git_folder = f.project.join(".git");
    let mode = |bits| {
        std::fs::set_permissions(&git_folder, std::fs::Permissions::from_mode(bits))
            .expect("the folder's mode");
    };
    mode(0o555);
    let out = Command::new(env!("CARGO_BIN_EXE_ns"))
        .arg("start-shift")
        .args(["--project", &f.project.display().to_string()])
        .args(["--host", "codex", "--plan", "Night Work"])
        .env_remove("NIGHTSHIFT_SHIFT")
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR")
        .output()
        .expect("ns runs");
    mode(0o755);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(!out.status.success(), "{text}");
    assert!(text.contains("--add-dir .git"), "{text}");
    assert!(
        ns.join("plans/night-work/punch-list.md").is_file(),
        "{text}"
    );
    assert!(!ns.join("shifts/night-work").exists(), "{text}");
}

#[test]
fn a_plan_with_no_open_item_stays_where_it_waits() {
    let f = Fixture::new("sr-empty");
    site(&f);
    let ns = f.project.join(".nightshift");
    let empty = "# Punch List — Night Work\n\n## Shift contract\n\nWork it.\n\n## Items\n";
    f.file("plans/night-work/punch-list.md", empty);
    let text = start(&f);
    assert!(
        text.contains("refuse plan Night Work has no open item"),
        "{text}"
    );
    assert_eq!(
        std::fs::read_to_string(ns.join("plans/night-work/punch-list.md")).unwrap_or_default(),
        empty
    );
    assert!(!ns.join("shifts/night-work").exists(), "{text}");
}

#[test]
fn starts_at_the_same_instant_move_the_plan_once() {
    let f = Fixture::new("sr-race");
    site(&f);
    let ns = f.project.join(".nightshift");
    let texts: Vec<String> = std::thread::scope(|s| {
        let all: Vec<_> = (0..5).map(|_| s.spawn(|| start(&f))).collect();
        all.into_iter()
            .map(|h| h.join().expect("a start ends"))
            .collect()
    });
    let moved = texts
        .iter()
        .filter(|t| t.contains("ok plan night-work moved"))
        .count();
    assert_eq!(moved, 1, "{texts:#?}");
    assert!(
        ns.join("shifts/night-work/punch-list.md").is_file()
            && !ns.join("plans/night-work").exists(),
        "{texts:#?}"
    );
    assert!(!ns.join("shifts/night-work-shift-2").exists(), "{texts:#?}");
}

#[test]
fn a_move_still_under_way_is_not_settled_by_another_start() {
    let f = Fixture::new("sr-moving");
    site(&f);
    let ns = f.project.join(".nightshift");
    let partial = ns.join("shifts/.moving-night-work");
    std::fs::create_dir_all(&partial).expect("the copy being made");
    std::fs::create_dir_all(ns.join("runtime/moves")).expect("the journals");
    std::fs::write(
        ns.join("runtime/moves/night-work.move"),
        format!(
            "from={}\nto={}\n",
            ns.join("plans/night-work").display(),
            ns.join("shifts/night-work").display()
        ),
    )
    .expect("the journal");
    // The Start that makes the copy holds the site lock.
    let lock = ns.join("runtime/.lock.d");
    std::fs::create_dir_all(&lock).expect("the lock folder");
    std::fs::write(lock.join("pid"), format!("{}\n", std::process::id())).expect("the holder");
    let text = start(&f);
    assert!(text.contains("refuse lock "), "{text}");
    assert!(partial.is_dir(), "the copy under way was removed: {text}");
}
