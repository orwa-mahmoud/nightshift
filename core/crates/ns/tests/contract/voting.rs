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
    fs::write(f.project.join("choices"), choices).expect("the choices");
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
fn said(f: &Fixture) -> String {
    let agents = f.project.join(".nightshift/shifts/night/agents");
    let mut out = String::new();
    for agent in fs::read_dir(agents).into_iter().flatten().flatten() {
        let runtime = agent.path().join("runtime");
        for name in ["worker-output.log", "worker-output", "worker-result"] {
            let text = fs::read_to_string(runtime.join(name)).unwrap_or_default();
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
    fs::read_to_string(file).expect("the record")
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
        .map(|e| (e.path(), fs::read_to_string(e.path()).unwrap_or_default()))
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
    let list = fs::read_to_string(f.project.join(".nightshift/shifts/night/punch-list.md"));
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
    let told = nightshift_infra::competition::notice(
        &nightshift_infra::site::Site::open(&f.project, Some("night".into())).expect("a site"),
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
    fs::write(f.project.join("choices"), "1 3\n2 3\n3 2\n").expect("the choices");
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
    let site = nightshift_infra::site::Site::open(&f.project, Some("night".into()));
    let ended = nightshift_infra::shift_end::end(&site.expect("a site"), "the test is done");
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
        code == 0 && out.starts_with("ok ballot of Judge 1 for candidate 1 recorded\n"),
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
    fs::write(f.project.join("choices"), "1 1\n2 1\n3 2\n").expect("the choices");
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
    let name = asked[0].0.file_stem().expect("a name").to_string_lossy();
    let id = name.rsplit('-').next().expect("an id").to_owned();
    let (out, err, code) = ns_with(
        &f,
        &["decide", &id, "approve", "--by", "Sam", "--note", "Go on"],
        &[],
    );
    assert_eq!(code, 0, "{out}{err}");
    // The shift is told of the answer once, and counting says the same.
    let site = nightshift_infra::site::Site::open(&f.project, Some("night".into()));
    let site = site.expect("a site");
    let told = nightshift_infra::competition::notice(&site);
    assert!(told.contains("the owner answered"), "{told}");
    assert_eq!(nightshift_infra::competition::notice(&site), "");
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
    // The earlier way for a Judge to give its word is taken as before.
    let (out, code) = competition(
        &f,
        &[
            "judge",
            "--recommend",
            "--candidate",
            "1",
            "--with",
            "2",
            "--by",
            "judge 2",
            "--why",
            "x",
        ],
    );
    assert_eq!(code, 0, "{out}");
    let (out, code) = competition(
        &f,
        &["judge", "--candidate", "1", "--why", "Against both Judges."],
    );
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("Candidate 1 was taken, by the coordinator"),
        "{out}"
    );
}

#[test]
fn a_plans_item_keeps_the_strategy_it_is_given_beside_its_judges() {
    let f = shift_with("voting-plan", "- [ ] **1. One.** <!-- id: aa11 -->\n", &[]);
    f.file(
        "plans/next/punch-list.md",
        "# Punch List — next\n\n## Items\n\n- [ ] **1. Speed up the export.** <!-- id: bb22 -->\n  - Candidates: 2\n    - codex\n    - claude\n  - Verify: `true`\n- [ ] **2. Plain.** <!-- id: cc33 -->\n",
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
    let (out, code) = run("bb22", &["set", "--judge", "nobody at all; codex"]);
    assert!(code == 2 && out.contains("nobody at all"), "{out}");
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
        "plan 2 candidates, all at once, judge claude; codex; claude\njudging ranked voting\n"
    );
    let text = fs::read_to_string(f.project.join(".nightshift/plans/next/punch-list.md"))
        .expect("the plan");
    assert!(text.contains("    - claude\n  - Judge: claude; codex; claude\n  - Judging: ranked voting\n  - Verify: `true`\n- [ ] **2."), "{text}");
    let (out, code) = run("cc33", &["set", "--judging", "majority"]);
    assert!(code == 2 && out.contains("no competition"), "{out}");
}
