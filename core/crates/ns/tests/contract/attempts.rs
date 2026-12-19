//! Several attempts at one item: `ns attempts start` runs each lane as a helper run of its own at
//! the pace the item names, the verdict takes one or combines several, and the receipt's section
//! says the choice and its reason with every attempt linked. An item not set is worked once.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use crate::support::{execute, without_worker_marks, Fixture};

const TEMPLATE: &str =
    include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json");

/// A shift `night` armed in a worktree of its own, whose rules name two stand-in workers: one
/// that ends at once and one that works for a while.
pub fn shift(name: &str, items: &str) -> Fixture {
    let f = Fixture::new(name);
    f.file("state-version", "4\n");
    // The slow worker is a script, since a worker's command is its words, not a shell line.
    let slow = f.project.join("slow.sh");
    fs::write(&slow, "sleep 30\n").expect("the slow worker");
    let rules = TEMPLATE
        .replacen(
            '{',
            &format!(
                "{{\n  \"agents\": {{\"custom\": {{\"quick\": {{\"command\": \"echo {{prompt}} {{workdir}}\"}}, \"slow\": {{\"command\": \"sh {} {{prompt}} {{workdir}}\"}}}}}},",
                crate::support::json_path(&slow)
            ),
            1,
        )
        .replace("\"isolation\": \"none\"", "\"isolation\": \"worktree\"");
    assert!(
        rules.contains("\"isolation\": \"worktree\""),
        "the template names shift.isolation"
    );
    f.file("rules.json", &rules);
    f.file(
        "shifts/night/punch-list.md",
        &format!("# Punch List — night\n\n## Items\n\n{items}"),
    );
    fs::write(f.project.join(".gitignore"), ".nightshift/\n").expect("an ignore");
    fs::write(f.project.join("a.txt"), "one\n").expect("a file");
    for args in [
        vec!["init", "-q", "-b", "main"],
        vec!["add", "a.txt", ".gitignore"],
        vec!["commit", "-q", "-m", "start"],
    ] {
        let ok = Command::new("git")
            .args(&args)
            .current_dir(&f.project)
            .status()
            .expect("git")
            .success();
        assert!(ok, "git {args:?}");
    }
    for phase in ["snapshot", "worktree"] {
        let (out, err, code) = ns(
            &f,
            &["start-preflight", "--host", "claude", "--phase", phase],
        );
        assert_eq!(code, 0, "the shift's {phase} phase: {out}{err}");
    }
    f.file("shifts/night/runtime/.shift-armed", "");
    f
}

fn ns(f: &Fixture, args: &[&str]) -> (String, String, i32) {
    ns_with(f, args, &[])
}

/// `ns` on the shift `night`, with `env` on top of what the fixture sets.
pub fn ns_with(f: &Fixture, args: &[&str], env: &[(&str, String)]) -> (String, String, i32) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .arg(args[0])
        .arg("--project")
        .arg(&f.project)
        .args(&args[1..])
        .current_dir(&f.project)
        .env("NIGHTSHIFT_RUN", "night")
        .env("HOME", f.project.join(".home"))
        .env("XDG_CONFIG_HOME", f.project.join(".home/.config"))
        .env(
            "NIGHTSHIFT_PLUGIN_ROOT",
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift"),
        )
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR");
    without_worker_marks(&mut command);
    command.env("NIGHTSHIFT_RUN", "night");
    command.envs(env.iter().map(|(k, v)| (k, v)));
    execute(command, None)
}

fn attempts(f: &Fixture, rest: &[&str]) -> (String, String, i32) {
    let mut args = vec!["attempts", rest[0], "--item", "aa11"];
    args.extend(&rest[1..]);
    ns(f, &args)
}

fn helpers(f: &Fixture) -> Vec<String> {
    let dir = f.project.join(".nightshift/shifts/night/agents");
    let mut names: Vec<String> = fs::read_dir(dir).map_or_else(
        |_| Vec::new(),
        |entries| {
            entries
                .filter_map(Result::ok)
                .filter_map(|e| e.file_name().into_string().ok())
                .collect()
        },
    );
    names.sort();
    names
}

/// Every worker record and output under the fixture's runs, and whether each helper reads as
/// running from this process, for a failure to show.
fn worker_records(f: &Fixture) -> String {
    let site = nightshift_infra::site::Site::open(&f.project, Some("night".to_owned()))
        .expect("the site opens");
    let mut out = String::new();
    for helper in nightshift_infra::helpers::of(&site, "night") {
        let pid =
            nightshift_infra::helpers::worker_result(&site, &helper, "pid").unwrap_or_default();
        let line = format!(
            "\n{helper}: running {} (pid {pid}: {:?})",
            nightshift_infra::helpers::running(&site, &helper),
            nightshift_infra::process::pid_alive(&pid)
        );
        out.push_str(&line);
    }
    let mut stack = vec![f.project.join(".nightshift/shifts")];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
        {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                stack.push(path);
            } else if name.starts_with("worker-") {
                let text = fs::read_to_string(&path).unwrap_or_default();
                out.push_str("\n--- ");
                out.push_str(&path.display().to_string());
                out.push('\n');
                out.push_str(&text);
            }
        }
    }
    out
}

/// Wait until `show` reports no attempt running.
fn settled(f: &Fixture) -> String {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let (out, _, _) = attempts(f, &["show"]);
        if !out.contains(" running on ") || Instant::now() > deadline {
            return out;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn receipts(f: &Fixture) -> PathBuf {
    f.project.join(".nightshift/shifts/night/receipts")
}

const FOUR: &str = "- [ ] **1. Speed up the export.** <!-- id: aa11 -->\n  - Attempts: 4\n    - quick\n    - quick\n    - quick\n    - quick\n  - Judge: coordinator\n  - Verify: `true`\n- [ ] **2. Plain.** <!-- id: bb22 -->\n  - Verify: `true`\n";

#[test]
fn four_attempts_all_run_and_the_receipt_says_the_choice_and_its_reason() {
    let f = shift("attempts-four", FOUR);
    let (out, err, code) = attempts(&f, &["start"]);
    assert_eq!(code, 0, "{out}{err}");
    for lane in 1..=4 {
        assert!(
            out.contains(&format!("ok attempt {lane} started on quick")),
            "{out}"
        );
    }
    assert_eq!(
        helpers(&f),
        [
            "builder1-aa11",
            "builder2-aa11",
            "builder3-aa11",
            "builder4-aa11"
        ]
    );
    let shown = settled(&f);
    assert!(
        shown.starts_with("plan 4 attempts, all at once, judge coordinator\n"),
        "{shown}"
    );
    for lane in 1..=4 {
        assert!(shown.contains(&format!("attempt {lane} ")), "{shown}");
        assert!(
            shown.contains(&format!("run night-builder{lane}-aa11")),
            "{shown}"
        );
    }
    // Each attempt works on a branch and in a worktree of its own.
    let branches = String::from_utf8_lossy(
        &Command::new("git")
            .args(["branch", "--list", "*builder[0-9]*"])
            .current_dir(&f.project)
            .output()
            .expect("git")
            .stdout,
    )
    .into_owned();
    assert_eq!(branches.lines().count(), 4, "{branches}");
    // Starting again starts no lane twice.
    let (again, _, code) = attempts(&f, &["start"]);
    assert_eq!(code, 0, "{again}");
    assert!(again.contains("ok attempts 0 of 4 started now"), "{again}");
    assert!(again.contains("every attempt has ended"), "{again}");
    assert_eq!(helpers(&f).len(), 4);
    the_verdict_lands_in_the_receipt(&f);
}

/// Attempt 2 writes its own account, the coordinator takes it, and the receipt says so.
fn the_verdict_lands_in_the_receipt(f: &Fixture) {
    // Attempt 2 writes its own account where the command says; the coordinator's receipt exists.
    let (account, _, code) = attempts(f, &["account", "--lane", "2"]);
    assert_eq!(code, 0);
    let account = PathBuf::from(account.trim());
    assert!(
        account.ends_with("attempts/attempt-2.md"),
        "{}",
        account.display()
    );
    fs::write(&account, "# Attempt 2\n\nBuilt it the short way.\n").expect("the account");
    let base = account
        .parent()
        .and_then(Path::parent)
        .and_then(Path::file_name)
        .expect("the receipt's folder")
        .to_string_lossy()
        .into_owned();
    let receipt = receipts(f).join(format!("{base}.md"));
    fs::write(&receipt, "# 1. Speed up the export.\n\n## Progress\n\nFour attempts made.\n\n<!-- item: 1. Speed up the export. -->\n").expect("the receipt");

    let (_, err, code) = attempts(f, &["judge", "--take", "2"]);
    assert_eq!(code, 1, "a verdict needs its reason: {err}");
    let (_, _, code) = attempts(f, &["judge", "--take", "7", "--why", "x"]);
    assert_eq!(code, 2, "no attempt 7");
    let (section, err, code) = attempts(
        f,
        &[
            "judge",
            "--take",
            "2",
            "--why",
            "The only one that passes the bench.",
        ],
    );
    assert_eq!(code, 0, "{section}{err}");
    assert!(
        section.starts_with("## Attempts\n\nAttempt 2 was taken, by the coordinator, "),
        "{section}"
    );
    let text = fs::read_to_string(&receipt).expect("the receipt");
    assert!(text.contains("## Progress\n\nFour attempts made.\n\n## Attempts\n\nAttempt 2 was taken, by the coordinator, "), "{text}");
    assert!(
        text.contains("The only one that passes the bench."),
        "{text}"
    );
    for lane in 1..=4 {
        assert!(text.contains(&format!("| {lane} | quick | `")), "{text}");
    }
    assert!(
        text.contains(&format!("[attempt 2](./{base}/attempts/attempt-2.md)")),
        "{text}"
    );
    assert!(
        text.contains("| 1 | quick | `") && text.contains("none written"),
        "{text}"
    );
    assert!(
        text.trim_end()
            .ends_with("<!-- item: 1. Speed up the export. -->"),
        "{text}"
    );
    let record =
        fs::read_to_string(receipts(f).join(&base).join("attempts.md")).expect("the record");
    assert!(
        record.contains("- take: 2\n- with: \n- by: the coordinator\n- standing: chosen\n"),
        "{record}"
    );
}

#[test]
fn a_person_chooses_after_a_recommendation_and_parts_of_others_can_be_combined() {
    let f = shift(
        "attempts-person",
        &FOUR
            .replace("Judge: coordinator", "Judge: person after coordinator")
            .replace("Attempts: 4", "Attempts: 3")
            .replacen("    - quick\n", "", 1),
    );
    let (out, err, code) = attempts(&f, &["start"]);
    assert_eq!(code, 0, "{out}{err}");
    let shown = settled(&f);
    assert!(
        shown.starts_with("plan 3 attempts, all at once, judge person after coordinator\n"),
        "{shown}"
    );
    let (again, _, _) = attempts(&f, &["start"]);
    assert!(again.contains("the person chooses in the app"), "{again}");

    let (first, err, code) = attempts(
        &f,
        &[
            "judge",
            "--recommend",
            "--take",
            "1",
            "--why",
            "Smallest change.",
        ],
    );
    assert_eq!(code, 0, "{first}{err}");
    assert!(
        first.contains("Attempt 1 is recommended, by the coordinator, "),
        "{first}"
    );
    let (chosen, err, code) = attempts(
        &f,
        &[
            "judge",
            "--take",
            "3",
            "--with",
            "1,2",
            "--by",
            "the person",
            "--why",
            "Three reads best; keep the tests from one and two.",
        ],
    );
    assert_eq!(code, 0, "{chosen}{err}");
    assert!(
        chosen
            .starts_with("## Attempts\n\nAttempt 3 with parts of 1, 2 was taken, by the person, "),
        "{chosen}"
    );
    assert!(chosen.contains("Other verdicts, in the order given:\n\n- Attempt 1 is recommended, by the coordinator, "), "{chosen}");
    let (shown, _, _) = attempts(&f, &["show"]);
    assert!(
        shown.contains("verdict recommended Attempt 1 is recommended"),
        "{shown}"
    );
    assert!(
        shown.contains("verdict chosen Attempt 3 with parts of 1, 2 was taken, by the person"),
        "{shown}"
    );
    let (_, err, code) = attempts(&f, &["judge", "--take", "2", "--with", "2", "--why", "x"]);
    assert_eq!(code, 1, "{err}");
    // The shift is told the person's choice once, with what to do about it.
    let site = nightshift_infra::site::Site::open(&f.project, Some("night".to_owned()))
        .expect("the site opens");
    let told = nightshift_infra::attempts::notice(&site);
    assert!(
        told.starts_with("attempts: Attempt 3 with parts of 1, 2 was taken, by the person, "),
        "{told}"
    );
    assert!(told.contains("merge that attempt's branch"), "{told}");
    assert_eq!(nightshift_infra::attempts::notice(&site), "");
}

#[test]
fn one_after_the_other_starts_the_next_only_when_one_has_ended() {
    let f = shift(
        "attempts-turn",
        "- [ ] **1. Speed up the export.** <!-- id: aa11 -->\n  - Attempts: one after the other\n    - slow\n    - quick\n    - quick\n  - Verify: `true`\n",
    );
    let started = Instant::now();
    let (out, err, code) = attempts(&f, &["start"]);
    let took = started.elapsed();
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("ok attempt 1 started on slow"), "{out}");
    assert!(
        out.contains("ok attempts 1 of 3 started now, 1 running, 0 ended, 2 waiting their turn (one after the other)"),
        "{out}{err}\nthe start took {took:?}{}",
        worker_records(&f)
    );
    assert_eq!(helpers(&f), ["builder1-aa11"]);
    // While the first still works, nothing else starts.
    let again = Instant::now();
    let (held, held_err, _) = attempts(&f, &["start"]);
    assert!(
        held.contains("ok attempts 0 of 3 started now, 1 running"),
        "{held}{held_err}\nthe first start took {took:?}, this one {:?}{}",
        again.elapsed(),
        worker_records(&f)
    );
    assert_eq!(helpers(&f), ["builder1-aa11"]);
    // Once it is stopped, the next one takes its turn, and then the last.
    let (_, _, code) = ns(&f, &["stop-shift", "--run", "night-builder1-aa11"]);
    assert_eq!(code, 0);
    settled(&f);
    let (next, _, _) = attempts(&f, &["start"]);
    assert!(next.contains("ok attempt 2 started on quick"), "{next}");
    assert!(!next.contains("attempt 3 started"), "{next}");
    settled(&f);
    let (last, _, _) = attempts(&f, &["start"]);
    assert!(last.contains("ok attempt 3 started on quick"), "{last}");
    assert_eq!(
        helpers(&f),
        ["builder1-aa11", "builder2-aa11", "builder3-aa11"]
    );
    // The last attempt finishes before its folder is cleaned up, so nothing writes into it then.
    settled(&f);
}

#[test]
fn an_item_not_set_for_several_attempts_is_worked_once() {
    let f = shift("attempts-once", FOUR);
    let (out, _, code) = ns(&f, &["attempts", "start", "--item", "bb22"]);
    assert_eq!(code, 2, "{out}");
    assert!(
        out.contains("refuse item bb22 is not set for several attempts, so it is worked once"),
        "{out}"
    );
    let (shown, _, code) = ns(&f, &["attempts", "show", "--item", "bb22"]);
    assert_eq!(code, 0);
    assert_eq!(
        shown,
        "plan one attempt: the item is worked once\nverdict none yet\n"
    );
    assert_eq!(helpers(&f), Vec::<String>::new());
    // The usual single helper still works such an item, under its usual name.
    let (helper, err, code) = ns(&f, &["start-helper", "--item", "bb22", "--worker", "quick"]);
    assert_eq!(code, 0, "{helper}{err}");
    assert_eq!(helpers(&f), ["builder-bb22"]);
    ended(&f, "builder-bb22");
}

/// Wait until `helper`'s worker has recorded its exit, so nothing it runs still holds the shift's
/// files when the test removes them.
fn ended(f: &Fixture, helper: &str) {
    let deadline = Instant::now() + Duration::from_secs(30);
    let root = f
        .project
        .join(".nightshift/shifts/night/agents")
        .join(helper);
    loop {
        let mut found = false;
        let mut seen = vec![root.clone()];
        while let Some(dir) = seen.pop() {
            for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    seen.push(path);
                } else if entry.file_name() == "worker-result" {
                    found |= fs::read_to_string(&path)
                        .is_ok_and(|text| text.lines().any(|l| l.starts_with("exit=")));
                }
            }
        }
        if found {
            return;
        }
        assert!(Instant::now() < deadline, "{helper} recorded no exit");
        std::thread::sleep(Duration::from_millis(200));
    }
}
