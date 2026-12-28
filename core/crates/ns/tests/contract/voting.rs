//! Judging a competition by vote. Stand-in Judges run the very command their prompt gives them, so
//! a vote is cast the way an agent casts one. The winner of a vote binds, what a vote leaves open is
//! the Coordinator's with a reason, a reserved choice is the person's, and nothing is merged.

use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use crate::competition::{ns_with, shift_with};
use crate::support::Fixture;

/// Commits one change in its worktree.
const BUILDS: &str = "cd \"$2\" && echo \"$2\" > made.txt && git add made.txt && git -c user.name=B -c user.email=b@example.invalid commit -q -m made\n";
/// Votes with the command its prompt gives, choosing what `choices` says of its number. With no
/// line of its own there it ends without a vote.
pub const VOTES: &str = r#"cmd=$(printf '%s' "$1" | grep -o 'ns competition vote[^`]*' | head -1)
n=$(printf '%s' "$cmd" | sed 's/.*--judge \([0-9]*\).*/\1/')
said=$(sed -n "s/^$n //p" "$(dirname "$0")/choices")
[ -n "$said" ] || exit 0
cmd=$(printf '%s' "$cmd" | sed -e 's/ \[--with <n,n>\]//' -e "s/<n>\(,<n>\)*/$said/" -e "s/<your reasons>/Judge $n read the tests./" -e 's/^ns //')
eval "\"$NS_BIN\" $cmd"
"#;

fn night(name: &str, candidates: usize, judge: &str, judging: &str, choices: &str) -> Fixture {
    let seats = "    - builds\n".repeat(candidates);
    let items = format!("- [ ] **1. Speed up the export.** <!-- id: aa11 -->\n  - Candidates: {candidates}\n{seats}  - Judge: {judge}\n{judging}  - Verify: `true`\n");
    let votes = VOTES.replace("$NS_BIN", &env!("CARGO_BIN_EXE_ns").replace('\\', "/"));
    let f = shift_with(name, &items, &[("builds", BUILDS), ("votes", &votes)]);
    crate::support::write_record(f.project.join("choices"), choices).expect("the choices");
    let (out, code) = competition(&f, &["start"]);
    assert_eq!(code, 0, "{out}");
    // Each Builder has ended, and each candidate holds a commit to judge.
    let last = format!("{candidates}=");
    wait_for(&f, |shown| {
        let offered = shown.lines().find_map(|l| l.strip_prefix("examined "));
        !shown.contains(" running on ") && offered.is_some_and(|l| l.contains(&last))
    });
    f
}

fn competition(f: &Fixture, rest: &[&str]) -> (String, i32) {
    competition_as(f, rest, "night")
}

fn competition_as(f: &Fixture, rest: &[&str], shift: &str) -> (String, i32) {
    let mut args = vec!["competition", rest[0], "--item", "aa11"];
    args.extend(&rest[1..]);
    let (out, err, code) = ns_with(f, &args, &[("NIGHTSHIFT_SHIFT", shift.to_owned())]);
    (format!("{out}{err}"), code)
}

fn wait_for(f: &Fixture, ready: impl Fn(&str) -> bool) -> String {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let (shown, _) = competition(f, &["show"]);
        if ready(&shown) {
            return shown;
        }
        assert!(Instant::now() < deadline, "still: {shown}{}", said(f));
        std::thread::sleep(Duration::from_millis(150));
    }
}

/// What the stand-in agents printed, for a failure to show.
pub fn said(f: &Fixture) -> String {
    let agents = f.project.join(".nightshift/shifts/night/agents");
    let mut out = String::new();
    for agent in fs::read_dir(agents).into_iter().flatten().flatten() {
        let runtime = agent.path().join("runtime");
        for name in ["worker-output.log", "worker-output", "worker-result"] {
            let text = crate::support::read_record(runtime.join(name)).unwrap_or_default();
            if !text.is_empty() {
                write!(out, "\n--- {} {name}\n{text}", agent.path().display())
                    .expect("a String takes any text");
            }
        }
    }
    out
}

/// Asks the Judges and waits until each has ended and the ballots can be counted.
fn judged(f: &Fixture) -> String {
    let (out, code) = competition(f, &["start", "--judges"]);
    assert_eq!(code, 0, "{out}");
    wait_for(f, |shown| {
        !shown.contains(" running on ") && !shown.contains("count waits for")
    })
}

/// What `printed` gives to run, as the shift's own session runs it: the command between the
/// backticks that opens with `starts`, word for word, with `fill` in place of what it leaves open.
fn as_printed(f: &Fixture, printed: &str, starts: &str, fill: &str) -> (String, i32) {
    let from = printed
        .find(&format!("`{starts}"))
        .unwrap_or_else(|| panic!("no {starts} in {printed}"));
    let line = printed[from + 1..].split('`').next().expect("a command");
    let line = line
        .replace("<what failed>", fill)
        .replace("<reason>", fill);
    assert!(!line.contains('<'), "{line}");
    let mut command = Command::new("sh");
    command
        .args([
            "-c",
            &format!("ns() {{ \"$NS_BIN\" dispatch \"$@\"; }}; {line}"),
        ])
        .current_dir(&f.project)
        .env("NS_BIN", env!("CARGO_BIN_EXE_ns"))
        .env("HOME", f.project.join(".home"))
        .env("NIGHTSHIFT_PLUGIN_ROOT", crate::support::plugin_root())
        .env("NIGHTSHIFT_SHIFT", "night");
    for name in nightshift_application::host::hosts::conversation_bindings() {
        if name != "NIGHTSHIFT_SHIFT" && name != "NIGHTSHIFT_PLUGIN_ROOT" {
            command.env_remove(name);
        }
    }
    crate::support::without_worker_marks(&mut command);
    let ran = command.output().expect("a shell");
    let text = [ran.stdout, ran.stderr].concat();
    let text = String::from_utf8_lossy(&text).into_owned();
    (text, ran.status.code().unwrap_or(-1))
}

/// What the shift is told of its competitions now.
fn told(f: &Fixture) -> String {
    nightshift_application::crew::competition::notice(
        &nightshift_application::project::site::Site::open(&f.project, Some("night".into()))
            .expect("a site"),
    )
}

/// Judge `judge` ends without having voted.
fn end_judge(f: &Fixture, judge: usize) {
    let agent = format!("night-judge{judge}-aa11");
    let (out, err, code) = ns_with(f, &["stop-shift", "--shift", &agent], &[]);
    assert_eq!(code, 0, "{out}{err}");
    let site = nightshift_application::project::site::Site::open(&f.project, Some("night".into()));
    let site = site.expect("a site");
    let deadline = Instant::now() + Duration::from_secs(30);
    while !nightshift_application::crew::agents::surely_ended(&site, &agent) {
        assert!(Instant::now() < deadline, "{agent} goes on");
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn git(f: &Fixture, dir: &str, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(f.project.join(dir))
        .output()
        .expect("git");
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// The branch a candidate is built on.
fn branch(f: &Fixture, candidate: usize) -> String {
    let all = git(f, ".", &["for-each-ref", "--format=%(refname:short)"]);
    let own = format!("-builder{candidate}-aa11");
    let name = all.lines().find(|name| name.ends_with(&own));
    name.expect("the candidate's branch").to_owned()
}

/// The candidate gets another commit on its branch.
fn revise(f: &Fixture, candidate: usize) {
    let branch = format!("refs/heads/{}", branch(f, candidate));
    let tip = git(f, ".", &["rev-parse", &branch]);
    let id = ["-c", "user.name=B", "-c", "user.email=b@example.invalid"];
    let tree = git(f, ".", &["rev-parse", &format!("{branch}^{{tree}}")]);
    let mut commit = id.to_vec();
    commit.extend(["commit-tree", &tree, "-p", &tip, "-m", "again"]);
    let next = git(f, ".", &commit);
    git(f, ".", &["update-ref", &branch, &next]);
}

fn examined(f: &Fixture) -> String {
    let (shown, _) = competition(f, &["show"]);
    let line = shown.lines().find_map(|l| l.strip_prefix("examined "));
    line.expect("what there is to examine").to_owned()
}

fn record(f: &Fixture) -> String {
    let receipts = f.project.join(".nightshift/shifts/night/receipts");
    let file = fs::read_dir(receipts)
        .expect("the receipts")
        .filter_map(Result::ok)
        .map(|e| e.path().join("competition.md"))
        .find(|p| p.is_file())
        .expect("the record");
    crate::support::read_record(file).expect("the record")
}

/// The kinds of the steps the timeline is given, in order.
fn steps(f: &Fixture) -> Vec<String> {
    let t =
        nightshift_application::app::timeline::counted(&f.project, "night").expect("a timeline");
    t.steps
        .iter()
        .map(|s| match s.data.get("step") {
            Some(step) => step["kind"].as_str().unwrap_or("?").to_owned(),
            None => s.data["kind"].as_str().unwrap_or("?").to_owned(),
        })
        .collect()
}

fn decisions(f: &Fixture) -> Vec<(PathBuf, String)> {
    let dir = f.project.join(".nightshift/shifts/night/inbox/decisions");
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|e| {
            (
                e.path(),
                crate::support::read_record(e.path()).unwrap_or_default(),
            )
        })
        .filter(|(_, text)| text.contains("# Which candidate of item aa11 to take"))
        .collect()
}

#[test]
fn two_of_three_judges_bind_the_coordinator_and_merge_nothing() {
    let f = night(
        "voting-binds",
        3,
        "votes; votes; votes",
        "  - Judging: majority vote\n",
        "1 2\n2 1\n3 2\n",
    );
    let shown = judged(&f);
    assert!(
        shown.contains("judge votes; votes; votes\njudging majority vote\n"),
        "{shown}"
    );
    assert!(
        shown.contains("verdict chosen Candidate 2 was taken, by a majority vote"),
        "{shown}"
    );
    let (out, code) = competition(&f, &["judge", "--candidate", "1", "--why", "I prefer it."]);
    assert_eq!(code, 2, "{out}");
    assert!(
        out.contains("the competition is decided: candidate 2 was taken"),
        "{out}"
    );
    // The checks still decide whether it goes in: the winner stands, its branch is not merged.
    let winner = branch(&f, 2);
    assert!(
        out.contains("-builder2-aa11 merged, and keep the merge and tick only when they pass"),
        "{out}"
    );
    assert!(!git(&f, ".", &["branch", "--merged", "HEAD"]).contains(&winner));
    let list =
        crate::support::read_record(f.project.join(".nightshift/shifts/night/punch-list.md"));
    assert!(list.expect("the list").contains("- [ ] **1. Speed up"));
    let late = examined(&f);
    let (out, code) = competition(
        &f,
        &[
            "vote",
            "--judge",
            "1",
            "--candidate",
            "1",
            "--examined",
            &late,
            "--why",
            "x",
        ],
    );
    assert_eq!(code, 2, "{out}");

    let told = steps(&f);
    assert_eq!(
        told[..4],
        ["competition", "presented", "presented", "presented"]
    );
    assert_eq!(
        told[4..],
        ["ballot", "ballot", "ballot", "counted", "verdict"]
    );
    // A count after a restart says the same and records nothing more.
    let before = record(&f);
    let (again, code) = competition(&f, &["count"]);
    assert_eq!(code, 0, "{again}");
    assert!(again.contains("count Candidate 2 won the vote."), "{again}");
    assert_eq!(record(&f), before);
    assert_eq!(steps(&f), told);
    let told = nightshift_application::crew::competition::notice(
        &nightshift_application::project::site::Site::open(&f.project, Some("night".into()))
            .expect("a site"),
    );
    assert!(
        told.starts_with("competition: Candidate 2 was taken, by a majority vote"),
        "{told}"
    );

    the_winner_is_revised(&f);
}

/// A fix to the winner after a failed check asks every Judge again, and their new word replaces it.
fn the_winner_is_revised(f: &Fixture) {
    revise(f, 2);
    let (shown, _) = competition(f, &["show"]);
    assert!(
        shown.contains("candidate 2 has new commits since it was taken"),
        "{shown}"
    );
    // Nobody is told to merge what no ballot is about, whichever way they ask.
    let (count, code) = competition(f, &["count"]);
    assert_eq!(code, 0, "{count}");
    let (judge, code) = competition(f, &["judge", "--candidate", "2", "--why", "x"]);
    assert_eq!(code, 2, "{judge}");
    for said in [&shown, &count, &judge] {
        assert!(
            said.contains("merge nothing yet; ask the Judges again with `ns competition start --item aa11 --judges`"),
            "{said}"
        );
        assert!(!said.contains("keep the merge"), "{said}");
    }
    crate::support::write_record(f.project.join("choices"), "1 3\n2 3\n3 2\n")
        .expect("the choices");
    let shown = judged(f);
    assert!(
        shown.contains("verdict chosen Candidate 3 was taken, by a majority vote"),
        "{shown}"
    );
    let text = record(f);
    assert!(
        text.contains("### Verdict 1") && text.contains("### Verdict 2"),
        "{text}"
    );
    assert!(text.contains("Judge 1 for candidate 2"), "{text}");
    assert!(text.contains("candidate 2 changed after it"), "{text}");
    let told = steps(f);
    assert!(told.contains(&"revised".to_owned()), "{told:?}");

    // Filed, the same ballots come to the same outcome.
    let read = |id: &str| {
        let (run, _) = nightshift_application::app::shifts::one(&f.project, id).expect("the shift");
        let all =
            nightshift_application::app::shifts::competitions(&f.project, &run).expect("attempts");
        all.into_iter()
            .next()
            .and_then(|a| a.judging)
            .expect("the judging")
    };
    let live = read("night");
    let site = nightshift_application::project::site::Site::open(&f.project, Some("night".into()));
    let ended =
        nightshift_application::shift::shift_end::end(&site.expect("a site"), "the test is done");
    assert!(ended, "the shift ends");
    let (out, err, code) = ns_with(
        f,
        &["archive-receipts", "--shift", "night", "--carry-forward"],
        &[],
    );
    assert_eq!(code, 0, "{out}{err}");
    let runs = nightshift_application::app::shifts::all(&f.project).expect("the shifts");
    let filed = runs
        .iter()
        .find(|r| r.archive.is_some() && r.parent_id.is_none());
    let filed = read(&filed.unwrap_or_else(|| panic!("nothing filed: {out}")).id);
    assert_eq!(filed.count(), live.count());
    assert_eq!(filed, live);
}

#[test]
fn a_split_vote_is_the_coordinators_with_a_reason_and_each_missing_judge_is_named() {
    let f = night(
        "voting-split",
        3,
        "votes; votes; votes; votes",
        "  - Judging: majority vote\n",
        "1 1\n2 2\n3 3\n",
    );
    let (out, code) = competition(&f, &["count"]);
    assert_eq!(code, 2, "nobody was asked: {out}");
    assert!(
        out.contains("ns competition start --item aa11 --judges"),
        "{out}"
    );
    let shown = judged(&f);
    assert!(
        shown.contains("ballot Judge 4 on votes: no vote\n"),
        "{shown}"
    );
    let (out, code) = competition(&f, &["count"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("count No candidate has more than half of the Judges.\ncount No vote from Judge 4.\nnext the Coordinator decides"), "{out}");
    assert!(steps(&f).ends_with(&["counted".into()]));
    assert!(told(&f).contains("every Judge of item aa11 has voted or ended"));
    let (_, code) = competition(&f, &["judge", "--candidate", "3"]);
    assert_eq!(code, 1, "the choice needs its reason");
    let (section, code) = competition(
        &f,
        &[
            "judge",
            "--candidate",
            "3",
            "--why",
            "Only 3 covers the failure path.",
        ],
    );
    assert_eq!(code, 0, "{section}");
    assert!(
        section.contains("Candidate 3 was taken, by the coordinator, "),
        "{section}"
    );
    assert!(
        section.contains("Only 3 covers the failure path."),
        "{section}"
    );
    assert!(section.contains("| 4 | votes | no vote | — |"), "{section}");
    assert!(
        section.contains(
            "Round 1: candidate 1 has 1 vote, candidate 2 has 1 vote, candidate 3 has 1 vote."
        ),
        "{section}"
    );
    assert!(
        section.contains("Decided by the Coordinator: candidate 3."),
        "{section}"
    );
    assert!(steps(&f).ends_with(&["counted".into(), "verdict".into()]));
}

#[test]
fn a_ballot_that_cannot_count_is_refused_with_what_mends_it() {
    // The Judges end without a vote, so each one votes by hand and the vote stays open.
    let f = night(
        "voting-refused",
        2,
        "votes; votes; votes",
        "  - Judging: majority vote\n",
        "",
    );
    judged(&f);
    let first = examined(&f);
    let vote = |judge: &str, more: &[&str]| {
        let mut args = vec!["vote", "--judge", judge, "--why", "It passes."];
        args.extend(more);
        competition(&f, &args)
    };
    let (out, code) = vote("7", &["--candidate", "1", "--examined", &first]);
    assert!(code == 2 && out.contains("refuse ballot no Judge of this number is assigned\nrepair item aa11 has Judge 1, 2, 3"), "{out}");
    let (out, code) = vote("1", &["--candidate", "9", "--examined", &first]);
    assert!(
        code == 2 && out.contains("9 is not an eligible candidate"),
        "{out}"
    );
    let (out, code) = vote("1", &["--ranking", "1,2", "--examined", &first]);
    assert!(
        code == 2 && out.contains("name one candidate, not a ranking"),
        "{out}"
    );
    let (out, code) = vote("1", &["--candidate", "1"]);
    assert!(
        code == 2 && out.contains("ns competition show --item aa11"),
        "{out}"
    );
    // A Judge votes under its own number only, and a candidate's Builder not at all.
    let own = |shift: &str| {
        competition_as(
            &f,
            &[
                "vote",
                "--judge",
                "1",
                "--candidate",
                "1",
                "--examined",
                &first,
                "--why",
                "x",
            ],
            shift,
        )
    };
    let (out, code) = own("night-judge2-aa11");
    assert!(
        code == 2 && out.contains("you are Judge 2, not Judge 1"),
        "{out}"
    );
    let (out, code) = own("night-builder1-aa11");
    assert!(code == 2 && out.contains("only a Judge votes"), "{out}");

    let (out, code) = vote("1", &["--candidate", "1", "--examined", &first]);
    assert!(
        code == 0
            && out.starts_with(
                "ok ballot of Judge 1 for candidate 1 recorded by the Coordinator, for a Judge that has ended\n"
            ),
        "{out}"
    );
    let (out, code) = vote("1", &["--candidate", "1", "--examined", &first]);
    assert!(code == 0 && out.contains("was already recorded"), "{out}");
    // A Judge that resumes replaces its ballot; it never has two.
    let (out, code) = vote("1", &["--candidate", "2", "--examined", &first]);
    assert!(
        code == 0 && out.contains("recorded in place of its earlier one"),
        "{out}"
    );
    assert!(
        out.contains("candidate 1 has 0 votes, candidate 2 has 1 vote"),
        "{out}"
    );

    revise(&f, 1);
    let (out, code) = vote("2", &["--candidate", "2", "--examined", &first]);
    assert_eq!(code, 2, "{out}");
    assert!(
        out.contains("changed since it was examined: candidate 1"),
        "{out}"
    );
    let now = examined(&f);
    assert_ne!(now, first);
    assert!(
        out.contains(&format!("--examined {now} ")),
        "the repair names them: {out}"
    );
    // Judge 1's ballot was about the candidates as they were, so it is asked again too.
    let (out, code) = competition(&f, &["count"]);
    assert_eq!(code, 2, "{out}");
    assert!(
        out.contains("no vote on the current candidates from Judge 1, 2, 3"),
        "{out}"
    );
    crate::support::write_record(f.project.join("choices"), "1 1\n2 1\n3 2\n")
        .expect("the choices");
    let shown = judged(&f);
    assert!(
        shown.contains("verdict chosen Candidate 1 was taken, by a majority vote"),
        "{shown}"
    );
}

#[test]
fn a_ranked_vote_transfers_until_a_candidate_wins() {
    let f = night(
        "voting-ranked",
        3,
        "votes; votes; votes; votes; votes",
        "  - Judging: ranked voting\n",
        "1 1,2,3\n2 1,3,2\n3 2,3,1\n4 2,1,3\n",
    );
    judged(&f);
    let now = examined(&f);
    let vote = |order: &str| {
        competition(
            &f,
            &[
                "vote",
                "--judge",
                "5",
                "--ranking",
                order,
                "--examined",
                &now,
                "--why",
                "x",
            ],
        )
    };
    let (out, code) = vote("3,2");
    assert!(
        code == 2
            && out.contains("candidate 1 is not ranked")
            && out.contains("--ranking <n>,<n>,<n>"),
        "{out}"
    );
    let (out, code) = vote("3,2,2");
    assert!(
        code == 2 && out.contains("candidate 2 is ranked more than once"),
        "{out}"
    );
    let (out, code) = vote("3,2,1");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("count Round 1: candidate 1 has 2 votes, candidate 2 has 2 votes, candidate 3 has 1 vote. Candidate 3 leaves. Judge 5's vote goes to candidate 2.\ncount Round 2: candidate 1 has 2 votes, candidate 2 has 3 votes.\ncount Candidate 2 won the vote.\n"), "{out}");
    let text = record(&f);
    assert!(
        text.contains("- by: a ranked vote\n- standing: chosen"),
        "{text}"
    );
    assert!(
        text.contains("3 votes in round 2, with 3 needed, from 5 Judges."),
        "{text}"
    );
}

#[test]
fn a_reserved_choice_goes_to_the_person_as_a_decision_with_the_votes_winner_recommended() {
    let f = night(
        "voting-reserved",
        2,
        "person after votes; votes; votes",
        "  - Judging: majority vote\n",
        "1 2\n2 2\n3 1\n",
    );
    let shown = judged(&f);
    assert!(
        shown.contains("verdict recommended Candidate 2 is recommended, by a majority vote"),
        "{shown}"
    );
    assert!(!shown.contains("verdict chosen"), "{shown}");
    let (out, code) = competition(&f, &["judge", "--candidate", "1", "--why", "Mine."]);
    assert!(
        code == 2 && out.contains("the person has the final say"),
        "{out}"
    );
    // Counting again leaves one question.
    let (out, code) = competition(&f, &["count"]);
    assert!(
        code == 0 && out.contains("next the person decides"),
        "{out}"
    );
    let asked = decisions(&f);
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(asked[0].1.contains("status: open\n"), "{}", asked[0].1);
    assert!(
        asked[0].1.contains("item: Item 1 — Speed up the export"),
        "{}",
        asked[0].1
    );
    assert!(
        asked[0].1.contains("Default: take candidate 2."),
        "{}",
        asked[0].1
    );

    let (out, code) = competition(
        &f,
        &[
            "judge",
            "--candidate",
            "1",
            "--by",
            "the person",
            "--why",
            "Easier to undo.",
        ],
    );
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("Candidate 1 was taken, by the person"),
        "{out}"
    );
    assert!(
        out.contains("Candidate 2 won the vote.")
            && out.contains("Decided by the person: candidate 1."),
        "{out}"
    );
    let asked = decisions(&f);
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(asked[0].1.contains("status: approved\n"), "{}", asked[0].1);
    let told = steps(&f);
    assert_eq!(
        told[told.len() - 3..],
        ["counted", "recommended", "verdict"],
        "{told:?}"
    );
}

#[test]
fn a_tie_reserved_to_the_person_takes_the_coordinators_recommendation_and_their_answer() {
    let f = night(
        "voting-tie",
        2,
        "person after votes; votes",
        "  - Judging: majority vote\n",
        "1 1\n2 2\n",
    );
    judged(&f);
    let (out, code) = competition(&f, &["count"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("next the person decides and the vote names nobody"),
        "{out}"
    );
    assert_eq!(
        decisions(&f),
        [],
        "nobody is asked before there is something to recommend"
    );
    let why = ["--why", "Less to keep working."];
    let (out, code) = competition(
        &f,
        &[&["judge", "--candidate", "1", "--recommend"], &why[..]].concat(),
    );
    assert_eq!(code, 0, "{out}");
    let asked = decisions(&f);
    assert!(asked[0].1.contains("Less to keep working."), "{asked:?}");
    // The default is the Coordinator's recommendation here, and gone once the person answered.
    let default = |candidate: &str| {
        let by = "the default, no choice from the person";
        let args = ["judge", "--candidate", candidate, "--by", by, "--why", "x"];
        competition(&f, &args)
    };
    let (out, code) = default("2");
    assert!(
        code == 2 && out.contains("the default is candidate 1"),
        "{out}"
    );
    let name = asked[0].0.file_stem().expect("a name").to_string_lossy();
    let id = name.rsplit('-').next().expect("an id").to_owned();
    let (out, err, code) = ns_with(
        &f,
        &["decide", &id, "approve", "--by", "Sam", "--note", "Go on"],
        &[],
    );
    assert_eq!(code, 0, "{out}{err}");
    let (out, code) = default("1");
    assert!(code == 2 && out.contains("the person answered"), "{out}");
    // The shift is told of the answer once, and counting says the same.
    let site = nightshift_application::project::site::Site::open(&f.project, Some("night".into()));
    let site = site.expect("a site");
    let told = nightshift_application::crew::competition::notice(&site);
    assert!(told.contains("the owner answered"), "{told}");
    assert_eq!(nightshift_application::crew::competition::notice(&site), "");
    let (out, code) = competition(&f, &["count"]);
    assert!(
        code == 0 && out.contains("next the person answered (approved"),
        "{out}"
    );
    let (out, code) = competition(
        &f,
        &[
            "judge",
            "--candidate",
            "1",
            "--by",
            "the person",
            "--why",
            "Go on",
        ],
    );
    assert!(
        code == 0 && out.contains("Decided by the person: candidate 1."),
        "{out}"
    );
    assert_eq!(decisions(&f).len(), 1);
}

#[test]
fn an_answer_written_into_the_question_stands_over_the_default() {
    let f = night(
        "voting-in-words",
        2,
        "person after votes; votes",
        "  - Judging: majority vote\n",
        "1 1\n2 2\n",
    );
    judged(&f);
    let recommend = [
        "judge",
        "--candidate",
        "1",
        "--recommend",
        "--why",
        "Smaller.",
    ];
    let (out, code) = competition(&f, &recommend);
    assert_eq!(code, 0, "{out}");
    let (file, text) = decisions(&f).remove(0);
    crate::support::write_record(
        &file,
        format!("{text}\n· answered by Sam: take candidate 2\n"),
    )
    .expect("the answer is written");
    let by = "the default, no choice from the person";
    let default = ["judge", "--candidate", "1", "--by", by, "--why", "x"];
    let (out, code) = competition(&f, &default);
    assert!(
        code == 2 && out.contains("the person answered (approved, take candidate 2)"),
        "{out}"
    );
}

#[test]
fn judges_of_an_older_plan_recommend_and_the_coordinator_decides() {
    let f = night("voting-older", 2, "votes; votes", "", "1 2\n2 2\n");
    let shown = judged(&f);
    assert!(shown.contains("\njudging coordinator decides\n"), "{shown}");
    assert!(
        shown.contains("verdict recommended Candidate 2 is recommended, by judge 1"),
        "{shown}{}",
        said(&f)
    );
    assert!(
        shown.contains("count The Judges only recommend."),
        "{shown}"
    );
    let (counted, code) = competition(&f, &["count"]);
    assert_eq!(code, 0, "{counted}");
    assert!(
        counted.starts_with("count Judge 1 recommends candidate 2.\ncount Judge 2 recommends candidate 2.\ncount The Judges only recommend.\nnext the Coordinator decides"),
        "{counted}"
    );
    // The earlier way for a Judge to give its word is taken from that Judge, under its own number.
    let (out, code) = competition_as(
        &f,
        &[
            "judge",
            "--recommend",
            "--candidate",
            "1",
            "--with",
            "2",
            "--by",
            "judge 1",
            "--why",
            "x",
        ],
        "night-judge2-aa11",
    );
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("is recommended, by judge 2, "), "{out}");
    let (out, code) = competition_as(
        &f,
        &["judge", "--candidate", "1", "--why", "x"],
        "night-judge2-aa11",
    );
    assert!(code == 2 && out.contains("does not decide"), "{out}");
    let (out, code) = competition(
        &f,
        &[
            "judge",
            "--recommend",
            "--candidate",
            "1",
            "--by",
            "judge 1",
            "--why",
            "x",
        ],
    );
    assert!(
        code == 2 && out.contains("Judge 1 has voted itself"),
        "{out}"
    );
    let (out, code) = competition(
        &f,
        &["judge", "--candidate", "1", "--why", "Against both Judges."],
    );
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("Candidate 1 was taken, by the coordinator"),
        "{out}"
    );
    assert!(
        out.contains("| Judge | On | Recommendation | Why |"),
        "{out}"
    );
    // Nothing was put to a vote, so no round of one is told.
    for told in [&shown, &counted, &out] {
        assert!(!told.contains("Round 1"), "{told}");
    }
}

#[test]
fn a_plans_item_keeps_the_strategy_it_is_given_beside_its_judges() {
    let f = shift_with("voting-plan", "- [ ] **1. One.** <!-- id: aa11 -->\n", &[]);
    f.file(
        "plans/next/punch-list.md",
        "# Punch List — next\n\n## Items\n\n- [ ] **1. Speed up the export.** <!-- id: bb22 -->\n  - Candidates: 2\n    - codex\n    - claude\n  - Verify: `true`\n\n- [ ] **2. Plain.** <!-- id: cc33 -->\n",
    );
    let run = |item: &str, rest: &[&str]| {
        let mut args = vec!["competition", rest[0], "--item", item, "--plan", "next"];
        args.extend(&rest[1..]);
        let (out, err, code) = ns_with(&f, &args, &[]);
        (format!("{out}{err}"), code)
    };
    let (out, code) = run("bb22", &["set", "--judging", "majority"]);
    assert!(
        code == 2 && out.contains("majority vote needs Judges"),
        "{out}"
    );
    let (out, code) = run("bb22", &["set", "--judge", "nobody; codex"]);
    assert!(
        code == 2 && out.contains("there is no agent named nobody; agents: "),
        "{out}"
    );
    let (out, code) = run("bb22", &["set", "--judging", "coin toss"]);
    assert!(code == 1 && out.contains("coin toss"), "{out}");
    let (out, code) = run(
        "bb22",
        &[
            "set",
            "--judge",
            "claude; codex; claude",
            "--judging",
            "ranked",
        ],
    );
    assert_eq!(code, 0, "{out}");
    let (shown, code) = run("bb22", &["show"]);
    assert_eq!(code, 0);
    assert_eq!(
        shown,
        "plan 2 candidates, all at once, judge claude; codex; claude\njudging ranked voting\ncandidate 1 by codex\ncandidate 2 by claude\n"
    );
    let text = crate::support::read_record(f.project.join(".nightshift/plans/next/punch-list.md"))
        .expect("the plan");
    assert!(text.contains("    - claude\n  - Judge: claude; codex; claude\n  - Judging: ranked voting\n  - Verify: `true`\n\n- [ ] **2."), "{text}");
    let (out, code) = run("cc33", &["set", "--judging", "majority"]);
    assert!(code == 2 && out.contains("no competition"), "{out}");
}

#[test]
fn a_judge_that_never_started_is_owed_its_vote_until_the_coordinator_goes_on_without_it() {
    let f = night(
        "voting-owed",
        3,
        "votes; late; late",
        "  - Judging: ranked voting\n",
        "1 3,1,2\n2 3,2,1\n",
    );
    let (out, code) = competition(&f, &["start", "--judges"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("never started on these candidates: Judge 2, 3"),
        "{out}"
    );
    let shown = wait_for(&f, |shown| {
        !shown.contains(" running on ") && shown.contains("ballot Judge 1 on votes: candidates 3")
    });
    assert!(
        shown.contains("count waits for Judge 2, 3: ") && shown.contains("verdict none yet"),
        "{shown}"
    );
    let (out, code) = competition(&f, &["count"]);
    assert_eq!(code, 2, "one ballot of three does not bind: {out}");
    let (again, code) = as_printed(&f, &out, "ns competition start", "");
    assert!(
        code == 1 && again.contains("Judge 2, 3"),
        "they can be asked again: {again}"
    );
    let news = told(&f);
    assert!(
        news.contains("the count of item aa11 waits") && news.contains("--without 2,3"),
        "{news}"
    );
    assert_eq!(told(&f), "", "said once");
    // It has no word the Coordinator could record.
    let now = examined(&f);
    let for_two = ["vote", "--judge", "2", "--ranking", "1,2,3", "--examined"];
    let (out, code) = competition(&f, &[&for_two[..], &[&now, "--why", "x"]].concat());
    assert!(code == 2 && out.contains("Judge 2 never started"), "{out}");

    let without = |who: &str, why: &str, shift: &str| {
        competition_as(&f, &["count", "--without", who, "--why", why], shift)
    };
    assert_eq!(without("3", "", "night").1, 1, "it needs a reason");
    let (out, code) = without("1", "x", "night");
    assert!(code == 2 && out.contains("Judge 1 has voted"), "{out}");
    let (out, code) = without("3", "x", "night-judge1-aa11");
    assert!(code == 2 && out.contains("only the Coordinator"), "{out}");
    let (out, code) = without("3", "Its agent is signed out.", "night");
    assert!(
        code == 0 && out.contains("never started on these candidates: Judge 2;"),
        "{out}"
    );
    assert!(steps(&f).ends_with(&["withoutJudge".into()]));

    // Judge 2's agent is there now; the one the Coordinator went on without stays out.
    let rules = [
        ".nightshift/rules.json",
        ".nightshift/shifts/night/rules.json",
    ];
    for file in rules.map(|r| f.project.join(r)) {
        let Ok(text) = crate::support::read_record(&file) else {
            continue;
        };
        let votes = text.find("\"votes\": ").expect("the stand-in");
        let end = votes + text[votes..].find("\"}").expect("its end") + 2;
        let late = text[votes..end].replacen("votes", "late", 1);
        crate::support::write_record(
            &file,
            format!("{}{late}, {}", &text[..votes], &text[votes..]),
        )
        .expect("rules");
    }
    let shown = judged(&f);
    assert!(
        shown.contains("verdict chosen Candidate 3 was taken, by a ranked vote"),
        "{shown}{}",
        said(&f)
    );
    assert!(
        shown.contains(
            "ballot Judge 3 on late: no vote, the Coordinator went on without it: Its agent is signed out."
        ),
        "{shown}"
    );
    let text = record(&f);
    assert!(
        text.contains(
            "| 3 | late | no vote, the Coordinator went on without it | Its agent is signed out. |"
        ),
        "{text}"
    );
}

#[test]
fn a_ballot_is_its_own_judges_and_the_coordinator_records_one_only_for_a_judge_that_ended() {
    let f = night(
        "voting-own",
        2,
        "votes; slow; slow",
        "  - Judging: majority vote\n",
        "1 2\n",
    );
    let (out, code) = competition(&f, &["start", "--judges"]);
    assert_eq!(code, 0, "{out}");
    wait_for(&f, |shown| {
        shown.contains("ballot Judge 1 on votes: candidate 2\n")
            && shown.contains("judge 1 ended") | shown.contains("judge 1 stopped")
    });
    let now = examined(&f);
    let vote = |item: &str, judge: &str, shift: &str, more: &[&str]| {
        let mut args = vec![
            "competition",
            "vote",
            "--item",
            item,
            "--judge",
            judge,
            "--candidate",
            "1",
            "--examined",
            &now,
            "--why",
            "x",
        ];
        args.extend(more);
        let (out, err, code) = ns_with(&f, &args, &[("NIGHTSHIFT_SHIFT", shift.to_owned())]);
        (format!("{out}{err}"), code)
    };
    let before = record(&f);
    let (out, code) = vote("aa11", "2", "night", &[]);
    assert!(code == 2 && out.contains("Judge 2 is at work"), "{out}");
    let (out, code) = vote("aa11", "2", "night", &["--shift", "night-judge2-aa11"]);
    assert!(
        code == 2 && out.contains("Judge 2 is at work"),
        "naming a Judge's shift does not make the caller that Judge: {out}"
    );
    let (out, code) = vote("aa11", "1", "night", &[]);
    assert!(
        code == 2 && out.contains("Judge 1 has voted itself"),
        "{out}"
    );

    // Another item with a Judge 1 of its own.
    let list = f.project.join(".nightshift/shifts/night/punch-list.md");
    let text = crate::support::read_record(&list).expect("the list");
    let second = "- [ ] **2. Import.** <!-- id: bb22 -->\n  - Candidates: 2\n  - Judge: votes; votes\n  - Judging: majority vote\n";
    crate::support::write_record(&list, format!("{text}{second}")).expect("the list");
    for more in [&[][..], &["--shift", "night"]] {
        let (out, code) = vote("bb22", "1", "night-judge1-aa11", more);
        assert!(
            code == 2 && out.contains("you are Judge 1 of item aa11"),
            "{out}"
        );
    }
    assert_eq!(record(&f), before);

    end_judge(&f, 2);
    let (out, code) = vote("aa11", "2", "night", &[]);
    assert_eq!(code, 0, "{out}");
    let (shown, _) = competition(&f, &["show"]);
    assert!(
        shown.contains("ballot Judge 1 on votes: candidate 2\n")
            && shown.contains("ballot Judge 2 on slow: candidate 1, recorded by the Coordinator after the Judge ended\n"),
        "{shown}"
    );
    end_judge(&f, 3);
}

#[test]
fn without_an_answer_the_person_gets_the_recommended_candidate_and_no_other() {
    let f = night(
        "voting-default",
        2,
        "person after votes",
        "  - Judging: majority vote\n",
        "1 2\n",
    );
    judged(&f);
    let by = "the default, no choice from the person";
    let (out, code) = competition(&f, &["judge", "--candidate", "1", "--by", by, "--why", "x"]);
    assert!(
        code == 2 && out.contains("the default is candidate 2, the recommended one"),
        "{out}"
    );
    let (out, code) = competition(
        &f,
        &[
            "judge",
            "--candidate",
            "2",
            "--with",
            "1",
            "--by",
            by,
            "--why",
            "x",
        ],
    );
    assert_eq!(code, 2, "{out}");
    let (count, code) = competition(&f, &["count"]);
    assert_eq!(code, 0, "{count}");
    let (out, code) = as_printed(
        &f,
        &count,
        "ns competition judge --item aa11 --candidate 2",
        "x",
    );
    assert!(
        code == 0 && out.contains("Candidate 2 was taken, by the default"),
        "{out}"
    );
}

#[test]
fn the_command_that_has_a_custom_builder_fix_the_winner_runs_as_printed() {
    let f = night(
        "voting-fix",
        2,
        "votes",
        "  - Judging: majority vote\n",
        "1 2\n",
    );
    judged(&f);
    let (count, code) = competition(&f, &["count"]);
    assert_eq!(code, 0, "{count}");
    let (out, code) = as_printed(&f, &count, "ns start-agent", "The import test fails.");
    assert!(
        code == 0 && out.contains("resumed Builder 2 of item aa11 in its worktree"),
        "{out}"
    );
}

#[test]
fn the_person_choosing_a_candidate_that_moved_on_is_not_told_to_merge_it() {
    let f = night(
        "voting-person-moved",
        2,
        "person after votes",
        "  - Judging: majority vote\n",
        "1 2\n",
    );
    judged(&f);
    revise(&f, 2);
    let by = ["--by", "the person", "--why", "Mine."];
    let (out, code) = competition(&f, &[&["judge", "--candidate", "2"], &by[..]].concat());
    assert_eq!(code, 0, "their word is recorded: {out}");
    let (count, code) = competition(&f, &["count"]);
    assert!(code == 0 && count.contains("merge nothing yet"), "{count}");
    let news = told(&f);
    assert!(news.contains("merge nothing yet"), "{news}");
    assert!(!news.contains("merge that candidate's branch"), "{news}");
    let (out, code) = as_printed(&f, &count, "ns competition start", "");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("judge 1 started"), "{out}");
}

#[test]
fn a_subagent_that_judges_votes_with_the_command_its_declaration_gives() {
    let f = night(
        "voting-subagent",
        2,
        "claude; votes",
        "  - Judging: majority vote\n",
        "",
    );
    let (out, err, code) = ns_with(
        &f,
        &[
            "start-agent",
            "--item",
            "aa11",
            "--host",
            "claude",
            "--subagent",
            "abc1",
            "--judge",
            "1",
        ],
        &[],
    );
    assert_eq!(code, 0, "{out}{err}");
    let told = out.lines().find(|l| l.starts_with("ok tell subagent abc1"));
    let told = told.unwrap_or_else(|| panic!("no orders: {out}"));
    // It works in the session of the shift, so only its command says who votes.
    let told = told
        .replace("<n>", "2")
        .replace("<your reasons>", "<reason>");
    let (out, code) = as_printed(&f, &told, "ns competition vote", "It passes.");
    assert!(
        code == 0 && out.contains("ok ballot of Judge 1 for candidate 2 recorded\n"),
        "{out}"
    );
}

#[test]
fn the_candidates_there_are_go_to_the_judges_when_a_builder_cannot_start() {
    let items = "- [ ] **1. Speed up the export.** <!-- id: aa11 -->\n  - Candidates: 3, one after the other\n    - missing\n    - builds\n    - builds\n  - Judge: votes\n  - Judging: majority vote\n  - Verify: `true`\n";
    let votes = VOTES.replace("$NS_BIN", &env!("CARGO_BIN_EXE_ns").replace('\\', "/"));
    let f = shift_with(
        "voting-unbuilt",
        items,
        &[("builds", BUILDS), ("votes", &votes)],
    );
    crate::support::write_record(f.project.join("choices"), "1 2\n").expect("the choices");
    // The first cannot start, and the next one takes its turn.
    let mut last = String::new();
    for built in ["2=", "3="] {
        let (out, code) = competition(&f, &["start"]);
        assert_eq!(code, 1, "{out}");
        assert!(
            out.contains("refuse candidate 1 there is no agent named missing"),
            "{out}"
        );
        wait_for(&f, |shown| {
            let offered = shown.lines().find_map(|l| l.strip_prefix("examined "));
            !shown.contains(" running on ") && offered.is_some_and(|l| l.contains(built))
        });
        last = out;
    }

    let site = nightshift_application::project::site::Site::open(&f.project, Some("night".into()));
    let punch =
        crate::support::read_record(f.project.join(".nightshift/shifts/night/punch-list.md"));
    let left = nightshift_application::crew::competition::left(
        &site.expect("a site"),
        "night",
        "aa11",
        &punch.expect("the list"),
    );
    assert_eq!(left.unstarted, [1]);
    assert!(left.startable.is_empty(), "the last try failed: {left:?}");

    let (refused, code) = competition(&f, &["start", "--judges"]);
    assert_eq!(code, 2, "{refused}");
    assert!(
        refused.contains("no Builder of candidate 1 ever started"),
        "{refused}"
    );
    // Every message that says how the Judges are asked gives a command that asks them.
    assert!(last.contains("--judges --without 1"), "{last}");
    let (waits, code) = competition(&f, &["count"]);
    assert_eq!(code, 2, "{waits}");
    assert!(waits.contains("--judges --without 1"), "{waits}");
    let (out, code) = as_printed(
        &f,
        &refused,
        "ns competition start",
        "its agent is not installed",
    );
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("goes on without candidate 1"), "{out}");
    let shown = wait_for(&f, |shown| {
        !shown.contains(" running on ") && !shown.contains("count waits for")
    });
    assert!(shown.contains("count Candidate 2 won the vote."), "{shown}");
    assert!(
        shown.contains("its agent is not installed"),
        "the reason is on record: {shown}"
    );
    assert!(record(&f).contains("its agent is not installed"));
    assert_eq!(
        steps(&f)[..4],
        ["competition", "withdrawn", "presented", "presented"],
        "the one nobody built is out before the others are presented"
    );

    // One that is built is not gone on without.
    let (out, code) = competition(&f, &["start", "--without", "3", "--why", "x"]);
    assert_eq!(code, 2, "{out}");
}
