//! A competition at one item: `ns competition start` starts a Builder for each candidate at the pace
//! the item names, the verdict takes one or combines several, and the receipt's section says the
//! choice and its reason with every candidate linked. An item with none is built once.

use std::fmt::Write as _;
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
    shift_with(name, items, &[])
}

/// As [`shift`], with more stand-in workers: each a name and the script that runs, with the prompt
/// and the worktree as its arguments.
pub fn shift_with(name: &str, items: &str, workers: &[(&str, &str)]) -> Fixture {
    let f = Fixture::new(name);
    f.file("state-version", "5\n");
    // The slow worker is a script, since a worker's command is its words, not a shell line.
    let slow = f.project.join("slow.sh");
    crate::support::write_record(&slow, "sleep 30\n").expect("the slow worker");
    let mut more = String::new();
    for (name, script) in workers {
        let file = f.project.join(format!("{name}.sh"));
        crate::support::write_record(&file, script).expect("a worker's script");
        write!(
            more,
            ", \"{name}\": {{\"command\": \"sh {} {{prompt}} {{workdir}}\"}}",
            crate::support::json_path(&file)
        )
        .expect("a String takes any text");
    }
    let rules = TEMPLATE
        .replacen(
            '{',
            &format!(
                "{{\n  \"agents\": {{\"custom\": {{\"quick\": {{\"command\": \"echo {{prompt}} {{workdir}}\"}}, \"slow\": {{\"command\": \"sh {} {{prompt}} {{workdir}}\"}}{more}}}}},",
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
    crate::support::write_record(f.project.join(".gitignore"), ".nightshift/\n")
        .expect("an ignore");
    crate::support::write_record(f.project.join("a.txt"), "one\n").expect("a file");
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
        .env("NIGHTSHIFT_SHIFT", "night")
        .env("HOME", f.project.join(".home"))
        .env("XDG_CONFIG_HOME", f.project.join(".home/.config"))
        .env(
            "NIGHTSHIFT_PLUGIN_ROOT",
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift"),
        )
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR")
        .env_remove("CURSOR_PROJECT_DIR");
    without_worker_marks(&mut command);
    command.env("NIGHTSHIFT_SHIFT", "night");
    command.envs(env.iter().map(|(k, v)| (k, v)));
    execute(command, None)
}

fn competition(f: &Fixture, rest: &[&str]) -> (String, String, i32) {
    let mut args = vec!["competition", rest[0], "--item", "aa11"];
    args.extend(&rest[1..]);
    ns(f, &args)
}

#[test]
fn a_custom_agent_finds_its_project_and_its_shift_for_the_commands_it_is_told_to_run() {
    let asks = format!(
        "{{ \"{0}\" dispatch punch-list item aa11; \"{0}\" dispatch competition account --item aa11 --candidate 1; command -v ns; }} > \"$0.out\" 2>&1; echo \"$NIGHTSHIFT_SHIFT\" > \"$0.done\"\n",
        env!("CARGO_BIN_EXE_ns").replace('\\', "/")
    );
    for (n, role) in [&[][..], &["--candidate", "1"], &["--review"]]
        .into_iter()
        .enumerate()
    {
        let f = shift_with(
            &format!("custom-finds-{n}"),
            "- [ ] **1. Speed up the export.** <!-- id: aa11 -->\n  - Candidates: 2\n",
            &[("asks", &asks)],
        );
        let mut args = vec!["start-agent", "--item", "aa11", "--custom", "asks"];
        args.extend(role);
        let (out, err, code) = ns(&f, &args);
        assert_eq!(code, 0, "{out}{err}");
        let deadline = Instant::now() + Duration::from_secs(30);
        let read =
            |name: &str| crate::support::read_record(f.project.join(name)).unwrap_or_default();
        let site =
            nightshift_application::project::site::Site::open(&f.project, Some("night".to_owned()))
                .expect("the site opens");
        // How it ended is the last thing written of it, after its own ending and the shift's log.
        let ended = || {
            nightshift_application::crew::agents::of(&site, "night")
                .iter()
                .all(|agent| {
                    nightshift_application::crew::agents::worker_result(&site, agent, "exit")
                        .is_some()
                })
        };
        while read("asks.sh.done").is_empty() || !ended() {
            assert!(Instant::now() < deadline, "it never ended");
            std::thread::sleep(Duration::from_millis(100));
        }
        let heard = read("asks.sh.out");
        assert!(heard.contains("1. Speed up the export."), "{heard}");
        assert!(heard.contains("candidates/candidate-1.md"), "{heard}");
        assert!(heard.contains("plugins/nightshift/runtime/ns"), "{heard}");
        let agent = read("asks.sh.done");
        assert!(
            agent.starts_with("night-") && agent.ends_with("-aa11\n"),
            "{agent}"
        );
    }
}

fn agents(f: &Fixture) -> Vec<String> {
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

/// Every worker record and output under the fixture's runs, and whether each agent reads as
/// running from this process, for a failure to show.
fn worker_records(f: &Fixture) -> String {
    let site =
        nightshift_application::project::site::Site::open(&f.project, Some("night".to_owned()))
            .expect("the site opens");
    let mut out = String::new();
    for agent in nightshift_application::crew::agents::of(&site, "night") {
        let pid = nightshift_application::crew::agents::worker_result(&site, &agent, "pid")
            .unwrap_or_default();
        let line = format!(
            "\n{agent}: running {} (pid {pid}: {:?})",
            nightshift_application::crew::agents::running(&site, &agent),
            nightshift_application::system::process::pid_alive(&pid)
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
                let text = crate::support::read_record(&path).unwrap_or_default();
                out.push_str("\n--- ");
                out.push_str(&path.display().to_string());
                out.push('\n');
                out.push_str(&text);
            }
        }
    }
    out
}

/// Wait until `show` reports no candidate running.
fn settled(f: &Fixture) -> String {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let (out, _, _) = competition(f, &["show"]);
        if !out.contains(" running on ") || Instant::now() > deadline {
            return out;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn receipts(f: &Fixture) -> PathBuf {
    f.project.join(".nightshift/shifts/night/receipts")
}

const FOUR: &str = "- [ ] **1. Speed up the export.** <!-- id: aa11 -->\n  - Candidates: 4\n    - quick\n    - quick\n    - quick\n    - quick\n  - Judge: coordinator\n  - Verify: `true`\n- [ ] **2. Plain.** <!-- id: bb22 -->\n  - Verify: `true`\n";

#[test]
fn four_candidates_are_all_built_and_the_receipt_says_the_choice_and_its_reason() {
    let f = shift("competition-four", FOUR);
    let (out, err, code) = competition(&f, &["start"]);
    assert_eq!(code, 0, "{out}{err}");
    for number in 1..=4 {
        assert!(
            out.contains(&format!("ok candidate {number} started on quick")),
            "{out}"
        );
    }
    assert_eq!(
        agents(&f),
        [
            "builder1-aa11",
            "builder2-aa11",
            "builder3-aa11",
            "builder4-aa11"
        ]
    );
    let shown = settled(&f);
    assert!(
        shown.starts_with("plan 4 candidates, all at once, judge coordinator\n"),
        "{shown}"
    );
    for number in 1..=4 {
        assert!(shown.contains(&format!("candidate {number} ")), "{shown}");
        assert!(
            shown.contains(&format!("agent night-builder{number}-aa11")),
            "{shown}"
        );
    }
    // Each candidate works on a branch and in a worktree of its own.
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
    // Starting again starts no candidate twice.
    let (again, _, code) = competition(&f, &["start"]);
    assert_eq!(code, 0, "{again}");
    assert!(
        again.contains("ok competition 0 of 4 candidates started now"),
        "{again}"
    );
    assert!(
        again.contains("every candidate's Builder has ended"),
        "{again}"
    );
    assert_eq!(agents(&f).len(), 4);
    the_verdict_lands_in_the_receipt(&f);
}

/// Candidate 2 writes its own account, the coordinator takes it, and the receipt says so.
fn the_verdict_lands_in_the_receipt(f: &Fixture) {
    // Candidate 2 writes its own account where the command says; the coordinator's receipt exists.
    let (account, _, code) = competition(f, &["account", "--candidate", "2"]);
    assert_eq!(code, 0);
    let account = PathBuf::from(account.trim());
    assert!(
        account.ends_with("candidates/candidate-2.md"),
        "{}",
        account.display()
    );
    crate::support::write_record(&account, "# Candidate 2\n\nBuilt it the short way.\n")
        .expect("the account");
    let base = account
        .parent()
        .and_then(Path::parent)
        .and_then(Path::file_name)
        .expect("the receipt's folder")
        .to_string_lossy()
        .into_owned();
    let receipt = receipts(f).join(format!("{base}.md"));
    crate::support::write_record(&receipt, "# 1. Speed up the export.\n\n## Progress\n\nFour candidates made.\n\n<!-- item: 1. Speed up the export. -->\n").expect("the receipt");

    let (_, err, code) = competition(f, &["judge", "--candidate", "2"]);
    assert_eq!(code, 1, "a verdict needs its reason: {err}");
    let (_, _, code) = competition(f, &["judge", "--candidate", "7", "--why", "x"]);
    assert_eq!(code, 2, "no candidate 7");
    let (section, err, code) = competition(
        f,
        &[
            "judge",
            "--candidate",
            "2",
            "--why",
            "The only one that passes the bench.",
        ],
    );
    assert_eq!(code, 0, "{section}{err}");
    assert!(
        section.starts_with("## Competition\n\nCandidate 2 was taken, by the coordinator, "),
        "{section}"
    );
    let text = crate::support::read_record(&receipt).expect("the receipt");
    assert!(text.contains("## Progress\n\nFour candidates made.\n\n## Competition\n\nCandidate 2 was taken, by the coordinator, "), "{text}");
    assert!(
        text.contains("The only one that passes the bench."),
        "{text}"
    );
    for number in 1..=4 {
        assert!(text.contains(&format!("| {number} | quick | `")), "{text}");
    }
    assert!(
        text.contains(&format!(
            "[candidate 2](./{base}/candidates/candidate-2.md)"
        )),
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
    let record = crate::support::read_record(receipts(f).join(&base).join("competition.md"))
        .expect("the record");
    assert!(
        record.contains("- take: 2\n- with: \n- by: the coordinator\n- standing: chosen\n"),
        "{record}"
    );
}

#[test]
fn a_person_chooses_after_a_recommendation_and_parts_of_others_can_be_combined() {
    let f = shift(
        "competition-person",
        &FOUR
            .replace("Judge: coordinator", "Judge: person after coordinator")
            .replace("Candidates: 4", "Candidates: 3")
            .replacen("    - quick\n", "", 1),
    );
    let (out, err, code) = competition(&f, &["start"]);
    assert_eq!(code, 0, "{out}{err}");
    let shown = settled(&f);
    assert!(
        shown.starts_with("plan 3 candidates, all at once, judge person after coordinator\n"),
        "{shown}"
    );
    let (again, _, _) = competition(&f, &["start"]);
    assert!(again.contains("the person chooses in the app"), "{again}");

    let (first, err, code) = competition(
        &f,
        &[
            "judge",
            "--recommend",
            "--candidate",
            "1",
            "--why",
            "Smallest change.",
        ],
    );
    assert_eq!(code, 0, "{first}{err}");
    assert!(
        first.contains("Candidate 1 is recommended, by the coordinator, "),
        "{first}"
    );
    let (chosen, err, code) = competition(
        &f,
        &[
            "judge",
            "--candidate",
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
        chosen.starts_with(
            "## Competition\n\nCandidate 3 with parts of 1, 2 was taken, by the person, "
        ),
        "{chosen}"
    );
    assert!(chosen.contains("Other verdicts, in the order given:\n\n- Candidate 1 is recommended, by the coordinator, "), "{chosen}");
    let (shown, _, _) = competition(&f, &["show"]);
    assert!(
        shown.contains("verdict recommended Candidate 1 is recommended"),
        "{shown}"
    );
    assert!(
        shown.contains("verdict chosen Candidate 3 with parts of 1, 2 was taken, by the person"),
        "{shown}"
    );
    let (_, err, code) = competition(
        &f,
        &["judge", "--candidate", "2", "--with", "2", "--why", "x"],
    );
    assert_eq!(code, 1, "{err}");
    // The shift is told the person's choice once, with what to do about it.
    let site =
        nightshift_application::project::site::Site::open(&f.project, Some("night".to_owned()))
            .expect("the site opens");
    let told = nightshift_application::crew::competition::notice(&site);
    assert!(
        told.starts_with("competition: Candidate 3 with parts of 1, 2 was taken, by the person, "),
        "{told}"
    );
    assert!(told.contains("merge that candidate's branch"), "{told}");
    assert_eq!(nightshift_application::crew::competition::notice(&site), "");
}

#[test]
fn one_after_the_other_starts_the_next_only_when_one_has_ended() {
    let f = shift(
        "competition-turn",
        "- [ ] **1. Speed up the export.** <!-- id: aa11 -->\n  - Attempts: one after the other\n    - slow\n    - quick\n    - quick\n  - Verify: `true`\n",
    );
    let started = Instant::now();
    let (out, err, code) = competition(&f, &["start"]);
    let took = started.elapsed();
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("ok candidate 1 started on slow"), "{out}");
    assert!(
        out.contains("ok competition 1 of 3 candidates started now, 1 running, 0 ended, 2 waiting their turn (one after the other)"),
        "{out}{err}\nthe start took {took:?}{}",
        worker_records(&f)
    );
    assert_eq!(agents(&f), ["builder1-aa11"]);
    // While the first still works, nothing else starts.
    let again = Instant::now();
    let (held, held_err, _) = competition(&f, &["start"]);
    assert!(
        held.contains("ok competition 0 of 3 candidates started now, 1 running"),
        "{held}{held_err}\nthe first start took {took:?}, this one {:?}{}",
        again.elapsed(),
        worker_records(&f)
    );
    assert_eq!(agents(&f), ["builder1-aa11"]);
    // Once it is stopped, the next one takes its turn, and then the last.
    let (_, _, code) = ns(&f, &["stop-shift", "--shift", "night-builder1-aa11"]);
    assert_eq!(code, 0);
    settled(&f);
    let (next, _, _) = competition(&f, &["start"]);
    assert!(next.contains("ok candidate 2 started on quick"), "{next}");
    assert!(!next.contains("candidate 3 started"), "{next}");
    settled(&f);
    let (last, _, _) = competition(&f, &["start"]);
    assert!(last.contains("ok candidate 3 started on quick"), "{last}");
    assert_eq!(
        agents(&f),
        ["builder1-aa11", "builder2-aa11", "builder3-aa11"]
    );
    // The last candidate finishes before its folder is cleaned up, so nothing writes into it then.
    settled(&f);
}

#[test]
fn an_item_with_no_competition_is_built_once() {
    let f = shift("competition-once", FOUR);
    let (out, _, code) = ns(&f, &["competition", "start", "--item", "bb22"]);
    assert_eq!(code, 2, "{out}");
    assert!(
        out.contains("refuse item bb22 names no competition, so it is built once"),
        "{out}"
    );
    let (shown, _, code) = ns(&f, &["competition", "show", "--item", "bb22"]);
    assert_eq!(code, 0);
    assert_eq!(
        shown,
        "plan no competition: the item is built once\nverdict none yet\n"
    );
    assert_eq!(agents(&f), Vec::<String>::new());
    // The usual single agent still works such an item, under its usual name.
    let (agent, err, code) = ns(&f, &["start-agent", "--item", "bb22", "--custom", "quick"]);
    assert_eq!(code, 0, "{agent}{err}");
    assert_eq!(agents(&f), ["builder-bb22"]);
    ended(&f, "builder-bb22");
}

/// Wait until `helper`'s worker has recorded its exit, so nothing it runs still holds the shift's
/// files when the test removes them.
fn ended(f: &Fixture, agent: &str) {
    let deadline = Instant::now() + Duration::from_secs(30);
    let root = f
        .project
        .join(".nightshift/shifts/night/agents")
        .join(agent);
    loop {
        let mut found = false;
        let mut seen = vec![root.clone()];
        while let Some(dir) = seen.pop() {
            for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    seen.push(path);
                } else if entry.file_name() == "worker-result" {
                    found |= crate::support::read_record(&path)
                        .is_ok_and(|text| text.lines().any(|l| l.starts_with("exit=")));
                }
            }
        }
        if found {
            return;
        }
        assert!(Instant::now() < deadline, "{agent} recorded no exit");
        std::thread::sleep(Duration::from_millis(200));
    }
}
