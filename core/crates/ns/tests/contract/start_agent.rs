//! `ns start-agent` refuses as the shell does, and takes back what it claimed when the agent
//! cannot get a worktree of its own.

use std::process::Command;

use regex::Regex;

use crate::competition::ns_with;
use crate::support::{compare_writes_as, project_args, Fixture};

const TEMPLATE: &str =
    include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json");

fn normal(t: &str) -> String {
    Regex::new(r"[0-9]{4}-[0-9]{2}-[0-9]{2} [0-9:]{5,8}( \(UTC[+-][0-9:]+\))?")
        .expect("compiles")
        .replace_all(t, "<time>")
        .into_owned()
}

fn site(f: &Fixture) {
    f.file("state-version", "5\n");
    f.file("rules.json", &TEMPLATE.replacen('{', "{\n  \"agents\": {\"custom\": {\"echoer\": {\"command\": \"echo {prompt} {workdir}\"}}},", 1));
    f.file("shifts/night/punch-list.md", "# Punch List — night\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n- [x] **2. Two.** <!-- id: bb22 -->\n");
    f.file("shifts/night/runtime/.shift-armed", "");
    std::fs::write(f.project.join(".gitignore"), ".nightshift/\n").expect("an ignore");
    let ok = Command::new("git")
        .args(["init", "-q", "-b", "main"])
        .current_dir(&f.project)
        .status()
        .expect("git")
        .success();
    assert!(ok);
}

/// The owner adds an item in the middle of the shift, by hand and with no id: naming it by its
/// title gives it one, and the refusal says which.
#[test]
fn an_item_added_in_the_shift_gets_the_id_an_agent_is_started_by() {
    let f = Fixture::new("start-agent-added");
    site(&f);
    let list = f.project.join(".nightshift/shifts/night/punch-list.md");
    let text = crate::support::read_record(&list).expect("the list");
    crate::support::write_record(&list, format!("{text}- [ ] **Water the roses**\n"))
        .expect("the added item");
    let (out, _, code) = ns_with(
        &f,
        &[
            "start-agent",
            "--item",
            "Water the roses",
            "--custom",
            "echoer",
        ],
        &[],
    );
    assert_eq!(code, 1, "{out}");
    let now = crate::support::read_record(&list).expect("the list");
    let line = now.lines().last().expect("the added item");
    let id = nightshift_domain::punch::item_id(line);
    assert!(!id.is_empty(), "{now}");
    assert!(out.contains(&format!("{id} (Water the roses)")), "{out}");
}

fn case(name: &str, build: impl Fn(&Fixture), rest: &'static [&'static str]) {
    compare_writes_as("start-agent", name, build, project_args(rest), &normal);
}

#[test]
fn start_agent_refuses_as_the_shell_refuses() {
    for (name, rest) in [
        ("sh-no-item", &["--host", "claude"][..]),
        ("sh-bad-item", &["--item", "A-1", "--host", "claude"][..]),
        (
            "sh-both",
            &["--item", "aa11", "--host", "claude", "--custom", "echoer"][..],
        ),
        (
            "sh-custom-model",
            &["--item", "aa11", "--custom", "echoer", "--model", "x"][..],
        ),
        ("sh-bad-custom", &["--item", "aa11", "--custom", "-x"][..]),
        ("sh-bad-host", &["--item", "aa11", "--host", "nobody"][..]),
        (
            "sh-bogus",
            &["--item", "aa11", "--host", "claude", "--bogus"][..],
        ),
        ("sh-no-value", &["--item"][..]),
        ("sh-ticked", &["--item", "bb22", "--host", "claude"][..]),
        ("sh-no-such", &["--item", "zz99", "--host", "claude"][..]),
        (
            "sh-undefined",
            &["--item", "aa11", "--custom", "nobody"][..],
        ),
        (
            "sh-no-worktree",
            &["--item", "aa11", "--custom", "echoer"][..],
        ),
        (
            "sh-review-no-worktree",
            &["--item", "aa11", "--custom", "echoer", "--review"][..],
        ),
    ] {
        let rest: &'static [&'static str] = rest;
        case(name, site, rest);
    }
    case(
        "sh-not-on-shift",
        |f| {
            site(f);
            std::fs::remove_file(
                f.project
                    .join(".nightshift/shifts/night/runtime/.shift-armed"),
            )
            .expect("disarmed");
        },
        &["--item", "aa11", "--host", "claude"],
    );
    case(
        "sh-stopped",
        |f| {
            site(f);
            f.file("shifts/night/STOP", "owner\n");
        },
        &["--item", "aa11", "--host", "claude"],
    );
    case(
        "sh-one-shift",
        |f| {
            site(f);
            f.file("state-version", "2\n");
        },
        &["--item", "aa11", "--host", "claude"],
    );
    case(
        "sh-several",
        |f| {
            site(f);
            f.file(
                "shifts/day/punch-list.md",
                "# Punch List — day\n\n## Items\n\n- [ ] **1. One.**\n",
            );
        },
        &["--item", "aa11", "--host", "claude"],
    );
}

/// Whichever flag names the agent the project adds, it is the same one.
#[test]
fn an_agent_that_gets_no_worktree_is_taken_back() {
    taken_back(&["--item", "aa11", "--custom", "echoer"]);
    taken_back(&["--item", "aa11", "--host", "echoer"]);
}

fn taken_back(rest: &'static [&'static str]) {
    let f = Fixture::new("sh-takeback");
    site(&f);
    let out = Command::new(env!("CARGO_BIN_EXE_ns"))
        .arg("start-agent")
        .args(project_args(rest)(&f.project))
        .env_remove("NIGHTSHIFT_SHIFT")
        .env_remove("CLAUDE_PROJECT_DIR")
        .output()
        .expect("ns runs");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("ok agent night-builder-aa11: the Builder of item aa11\n"),
        "{text}"
    );
    assert!(
        text.contains("refuse worktree the agent has no worktree"),
        "{text}"
    );
    assert!(
        !f.project.join(".nightshift/shifts/night/agents").exists(),
        "{text}"
    );
}

/// A shift that works in the checkout itself hands out items too: the agent has a worktree of its
/// own from the checkout's commit, and its work is merged back into the checkout.
#[test]
fn a_shift_in_the_checkout_starts_an_agent_in_a_worktree_and_takes_its_work_back() {
    let f = Fixture::new("start-agent-checkout");
    site(&f);
    let git = |dir: &std::path::Path, args: &[&str]| crate::reading::git(dir, args);
    let commit = |dir: &std::path::Path, name: &str| {
        std::fs::write(dir.join(name), "x\n").expect("a file");
        git(dir, &["add", "-A"]);
        git(
            dir,
            &[
                "-c",
                "user.name=T",
                "-c",
                "user.email=t@example.com",
                "commit",
                "-qm",
                name,
            ],
        )
    };
    commit(&f.project, "first.txt");
    f.file(
        "shifts/night/runtime/shift-policy.json",
        r#"{"schemaVersion":1,"shiftId":"0123456789abcdef","createdAt":"2026-12-12T00:00:00Z","source":"start-defaults","verificationLevel":"none","toolingPolicy":"auto-add","shift":{"hours":null,"isolation":"none"}}"#,
    );
    let (said, _, code) = ns_with(
        &f,
        &["start-agent", "--item", "aa11", "--custom", "echoer"],
        &[],
    );
    assert_eq!(code, 0, "{said}");
    let shift = f
        .project
        .join(".nightshift/shifts/night/agents/builder-aa11/runtime");
    crate::reading::ended(&shift);
    let record =
        crate::support::read_record(shift.join("shift-worktree")).expect("the worktree's record");
    let field = |name: &str| {
        record
            .lines()
            .find_map(|l| l.strip_prefix(name))
            .expect("the field")
            .to_owned()
    };
    let (worktree, branch) = (std::path::PathBuf::from(field("path=")), field("branch="));
    assert_eq!(branch, "main-builder-aa11");
    assert!(worktree.join("first.txt").is_file());
    commit(&worktree, "built.txt");
    assert!(!f.project.join("built.txt").exists());

    let (said, _, code) = ns_with(&f, &["integrate", "--item", "aa11"], &[]);
    assert_eq!(code, 0, "{said}");
    assert!(f.project.join("built.txt").is_file(), "{said}");
}

#[test]
fn an_item_whose_worker_crashed_is_handed_out_again_and_a_living_one_is_left_alone() {
    let start = |name: &str, pid: u32, result: &str| {
        let f = Fixture::new(name);
        site(&f);
        let run = "shifts/night-builder-aa11/runtime";
        f.file(&format!("{run}/agent"), "parent=night\nitem=aa11\n");
        f.file(&format!("{run}/.shift-armed"), "");
        f.file(
            &format!("{run}/.shift-lease"),
            &format!("h\ncodex\n1\nn1\n{pid}\n\n"),
        );
        f.file(&format!("{run}/worker-result"), result);
        let out = Command::new(env!("CARGO_BIN_EXE_ns"))
            .arg("start-agent")
            .args(project_args(&[
                "--shift", "night", "--item", "aa11", "--custom", "echoer",
            ])(&f.project))
            .env_remove("NIGHTSHIFT_SHIFT")
            .env_remove("CLAUDE_PROJECT_DIR")
            .output()
            .expect("ns runs");
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let mut gone = Command::new("true").spawn().expect("a process");
    let pid = gone.id();
    gone.wait().expect("it ends");
    let crashed = start("sh-crashed", pid, "host=codex\nexit=137\nsignal=KILL\n");
    assert!(
        !crashed.contains("already started")
            && crashed.contains("ok agent night-builder-aa11: the Builder of item aa11\n"),
        "{crashed}"
    );
    let alive = start("sh-alive", std::process::id(), "host=codex\n");
    assert!(
        alive.contains("refuse agent the Builder of item aa11 has already started"),
        "{alive}"
    );
}

#[test]
fn no_more_agents_work_at_once_than_the_plan_allows_nor_more_of_one_agent() {
    let start_after = |log: &str,
                       name: &str,
                       line: &str,
                       working: &[(&str, &str)],
                       host: &str,
                       model: &str| {
        let f = Fixture::new(name);
        site(&f);
        f.file(
            "shifts/night/punch-list.md",
            &format!("# Punch List — night\n\n## Run\n\n- Builders: {line}\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n"),
        );
        f.file("shifts/night/runtime/shift-log.md", log);
        for (at, (host, model)) in working.iter().enumerate() {
            let item = format!("cc1{at}");
            let run = format!("shifts/night/agents/builder-{item}/runtime");
            f.file(
                &format!("{run}/agent"),
                &format!("parent=night\nitem={item}\n"),
            );
            f.file(&format!("{run}/.shift-armed"), "");
            f.file(
                &format!("{run}/.shift-lease"),
                &format!("h\n{host}\n1\nn1\n{}\n\n", std::process::id()),
            );
            f.file(
                &format!("{run}/worker-result"),
                &format!("host={host}\nmodel={model}\n"),
            );
        }
        let args = [
            "--shift", "night", "--item", "aa11", "--host", host, "--model", model,
        ];
        let out = Command::new(env!("CARGO_BIN_EXE_ns"))
            .arg("start-agent")
            .arg("--project")
            .arg(&f.project)
            .args(args)
            // No agent's CLI is found, so a start the plan allows stops there.
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", &f.project)
            .env_remove("NIGHTSHIFT_SHIFT")
            .env_remove("CLAUDE_PROJECT_DIR")
            .output()
            .expect("ns runs");
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let start = |name: &str, line: &str, working: &[(&str, &str)], host: &str, model: &str| {
        start_after("# Shift Log\n", name, line, working, host, model)
    };
    let refused = |text: &str| text.contains("refuse builders ");
    let team = "at most 3 at once: 2 × cursor model grok; 1 × codex";
    let (grok, codex) = (("cursor", "grok"), ("codex", "gpt"));
    let text = start("sh-all-busy", team, &[grok, grok, codex], "claude", "opus");
    assert!(text.contains("3 of 3 are at work"), "{text}");
    let text = start("sh-two-grok", team, &[grok, grok], "cursor", "grok");
    assert!(text.contains("2 of 2 on cursor model grok"), "{text}");
    // Whoever takes an item over from one that dropped out counts in the total alone.
    let left = "2026-12-17 02:00:31 (UTC+04:00) · Builder of item aa11 left: crashed\n";
    let text = start_after(left, "sh-takes-over", team, &[grok, grok], "cursor", "grok");
    assert!(!refused(&text), "{text}");
    let text = start_after(
        left,
        "sh-no-seat",
        team,
        &[grok, grok, codex],
        "cursor",
        "grok",
    );
    assert!(text.contains("3 of 3 are at work"), "{text}");
    for (name, host, model) in [
        ("sh-room-codex", "codex", "gpt"),
        ("sh-room-fallback", "claude", "opus"),
    ] {
        let text = start(name, team, &[grok, grok], host, model);
        assert!(!refused(&text), "{name}: {text}");
    }
    assert!(refused(&start("sh-alone", "none", &[], "cursor", "grok")));
}

#[test]
fn status_names_the_process_of_an_agent_the_project_adds() {
    let f = Fixture::new("sh-custom-pid");
    site(&f);
    let pid = std::process::id();
    let run = "shifts/night-builder-aa11/runtime";
    f.file(
        &format!("{run}/agent"),
        "parent=night\nitem=aa11\nhost=echoer\n",
    );
    f.file(&format!("{run}/.shift-armed"), "");
    f.file(
        &format!("{run}/worker-result"),
        &format!("host=echoer\nworker=echoer\npid={pid}\n"),
    );
    let out = Command::new(env!("CARGO_BIN_EXE_ns"))
        .args(["status", "--shift", "night"])
        .current_dir(&f.project)
        .env_remove("NIGHTSHIFT_SHIFT")
        .env("CLAUDE_PROJECT_DIR", &f.project)
        .output()
        .expect("ns runs");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains(&format!("running (pid {pid})")), "{text}");
}
