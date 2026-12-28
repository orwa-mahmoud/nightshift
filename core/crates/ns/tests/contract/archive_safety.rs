//! What a filing must never do to a shift's records: take them from under an agent, lose a line
//! written meanwhile, cut an item short, hold two copies of one record, or call itself finished.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use nightshift_application::planning::drafts;
use nightshift_application::project::site::Site;

use crate::archive_whole::{
    all, archive, filed_once, git, links_open, night, ns, read, repair, state, there, INCOMPLETE,
    LIST,
};
use crate::support::{sleeper, Fixture};

/// The shift's list with every item ticked.
fn done() -> String {
    LIST.replace("- [ ]", "- [x]").replace("- [-]", "- [x]")
}

/// An agent of the shift, with what its start recorded.
fn agent(f: &Fixture, name: &str, item: &str, result: &str) {
    let at = format!("shifts/night/agents/{name}/runtime");
    f.file(
        &format!("{at}/agent"),
        &format!("parent=night\nitem={item}\n"),
    );
    f.file(
        &format!("{at}/worker-result"),
        &format!("started=2026-12-12 01:00:00 (UTC+04:00)\n{result}"),
    );
}

/// A repository with one commit, and a worktree of it on a branch that is merged already, which
/// the record at `rel` names.
fn worktree(f: &Fixture, rel: &str, branch: &str) -> std::path::PathBuf {
    let repo = f.project.join("code");
    if !repo.is_dir() {
        fs::create_dir_all(&repo).expect("the repository");
        git(&repo, &["init", "-q", "-b", "main"]);
        git(
            &repo,
            &[
                "-c",
                "user.name=a",
                "-c",
                "user.email=a@b.c",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "one",
            ],
        );
    }
    let tree = f.project.join(format!("tree-{branch}"));
    let shown = tree.display().to_string();
    git(&repo, &["worktree", "add", "-q", "-b", branch, &shown]);
    f.file(
        rel,
        &format!(
            "path={shown}\nbranch={branch}\ncheckout={}\nshift=abcdef0123456789\n",
            repo.display()
        ),
    );
    tree
}

#[test]
fn nothing_is_filed_and_no_worktree_is_touched_while_any_agent_works() {
    for kind in ["custom", "subagent", "leased", "starting", "beside"] {
        let f = night(&format!("safety-busy-{kind}"));
        let mut worker = sleeper();
        let pid = worker.id();
        let start = nightshift_application::system::process::start_time(&pid.to_string());
        let own = worktree(&f, "shifts/night/runtime/shift-worktree", "shift");
        match kind {
            "custom" => agent(
                &f,
                "review-bb22",
                "bb22",
                &format!("host=mine\nworker=mine\npid={pid}\n"),
            ),
            "subagent" => agent(&f, "review-bb22", "bb22", "host=claude\nsubagent=a1\n"),
            "leased" => {
                agent(&f, "review-bb22", "bb22", "host=claude\n");
                f.file(
                    "shifts/night/agents/review-bb22/runtime/.shift-lease",
                    &format!("s1\nclaude\n1\nn1\n{pid}\n\n"),
                );
            }
            "starting" => {
                // As ns start-agent leaves it until its worker runs.
                agent(&f, "review-bb22", "bb22", "");
                f.file(
                    "shifts/night/agents/review-bb22/runtime/agent",
                    &format!("parent=night\nitem=bb22\nstarter={pid}\nstarterStart={start}\n"),
                );
            }
            _ => {
                f.file(
                    "shifts/night-review-bb22/runtime/agent",
                    "parent=night\nrole=review\nitem=bb22\n",
                );
                f.file(
                    "shifts/night-review-bb22/runtime/worker-result",
                    &format!("host=mine\npid={pid}\n"),
                );
            }
        }
        let record = if kind == "beside" {
            "shifts/night-review-bb22/runtime"
        } else {
            "shifts/night/agents/review-bb22/runtime"
        };
        let reading = worktree(&f, &format!("{record}/shift-worktree"), "review");
        for (list, args) in [
            (done(), &["archive-receipts", "--shift", "night"][..]),
            (
                LIST.to_owned(),
                &["archive-receipts", "--shift", "night", "--carry-forward"][..],
            ),
        ] {
            f.file("shifts/night/punch-list.md", &list);
            let before = all(&f);
            let (out, code) = ns(&f, args);
            assert_eq!(code, INCOMPLETE, "{kind}: {out}");
            assert!(out.contains("nothing was changed"), "{kind}: {out}");
            assert_eq!(all(&f), before, "{kind}: {out}");
            assert!(own.is_dir() && reading.is_dir(), "{kind}: {out}");
        }
        worker.kill().expect("the worker ends");
        worker.wait().expect("the worker ended");
        f.file(&format!("{record}/.ended"), "shiftId=x\n");
        let (out, code) = archive(&f);
        assert_eq!(code, 0, "{kind}: {out}");
        assert!(!own.is_dir() && !reading.is_dir(), "{kind}: {out}");
        filed_once(&f);
    }
}

/// Add `line` to the record at `path` as a shell's `>>` does, making no folder. Whether it was
/// written.
fn add(path: &Path, line: &str) -> bool {
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .is_ok_and(|mut file| file.write_all(line.as_bytes()).is_ok())
}

/// Every file under the state folder whose text holds `words`, once for each time it does.
fn places(f: &Fixture, words: &str) -> Vec<String> {
    all(f)
        .into_iter()
        .flat_map(|(path, text)| vec![path; text.matches(words).count()])
        .collect()
}

/// The records of the shift, and of the project, that are written to while the shift is filed.
struct Records {
    snags: PathBuf,
    log: PathBuf,
    own: PathBuf,
    decisions: PathBuf,
}

impl Records {
    fn of(f: &Fixture) -> Self {
        Self {
            snags: state(f).join("shifts/night/inbox/snag-log.md"),
            log: state(f).join("shifts/night/runtime/shift-log.md"),
            own: state(f).join("inbox/snag-log.md"),
            decisions: state(f).join("shifts/night/inbox/decisions"),
        }
    }

    /// Write to each record every `pause` milliseconds until `done`. Answers what was written.
    fn write_until(&self, done: &AtomicBool, pause: u64) -> Vec<String> {
        let mut written = Vec::new();
        // Enough to go on past the move, and no more: a failed check must not leave it writing.
        for n in 0..200 {
            if done.load(Ordering::Relaxed) {
                break;
            }
            for (path, line) in [
                (&self.snags, format!("- late {n}. · seen\n")),
                (&self.log, format!("- 02:00 line {n}.\n")),
                (&self.own, format!("- mine {n}. · seen\n")),
            ] {
                if add(path, &line) {
                    written.push(line);
                }
            }
            let asked = format!("# Question {n}?\n");
            let decision = format!("---\nkind: decision\nstatus: open\n---\n{asked}");
            if n % 20 == 0
                && crate::support::write_record(
                    self.decisions.join(format!("asked-{n}q.md")),
                    decision,
                )
                .is_ok()
            {
                written.push(asked);
            }
            std::thread::sleep(Duration::from_millis(pause));
        }
        written
    }
}

/// File the shift, and go on with the filing while what is written meanwhile cuts it short.
/// Answers how many tries it took.
fn file_until_whole(f: &Fixture) -> usize {
    let mut tries = 0;
    while tries < 20 {
        tries += 1;
        let (out, code) = if tries == 1 { archive(f) } else { repair(f) };
        if code == 0 {
            break;
        }
        assert_eq!(code, INCOMPLETE, "{out}");
    }
    tries
}

/// `line` is in one record, the one it belongs to, with the project's snag log being `project`.
fn kept_once(f: &Fixture, line: &str, project: &str) {
    assert_eq!(places(f, line).len(), 1, "{line}: {:?}", places(f, line));
    if line.contains("· seen") {
        assert!(project.contains(line), "{line}");
    }
    if line.starts_with("# Question") {
        assert!(places(f, line)[0].contains("inbox/decisions/"));
        assert!(!places(f, line)[0].contains("archive/"), "{line}");
    }
}

/// The files a filing writes beside a record and takes away again.
fn half_moved(f: &Fixture) -> Vec<String> {
    all(f)
        .into_iter()
        .map(|(path, _)| path)
        .filter(|p| {
            let role = p.rsplit('.').next().unwrap_or_default();
            ["was", "next"].contains(&role) || role.starts_with("meanwhile")
        })
        .collect()
}

#[test]
fn what_is_written_while_a_shift_is_filed_is_kept_exactly_once() {
    for (round, pause) in [(0, 3), (1, 10), (2, 30)] {
        let f = night(&format!("safety-written-{round}"));
        let many = (0..60).fold(String::new(), |out, n| {
            out + &format!("- first {n}. · seen\n")
        });
        f.file(
            "shifts/night/inbox/snag-log.md",
            &format!("# Snag Log\n\n---\n\n{many}"),
        );
        let records = Records::of(&f);
        let done = AtomicBool::new(false);
        let (mut written, mut tries) = (Vec::new(), 0);
        std::thread::scope(|scope| {
            let writer = scope.spawn(|| records.write_until(&done, pause));
            tries = file_until_whole(&f);
            done.store(true, Ordering::Relaxed);
            written = writer.join().expect("the writer ends");
        });
        // What the last write left is told by the next look, and filed.
        let (out, code) = repair(&f);
        assert_eq!(code, 0, "after {tries} tries: {out}");
        assert!(!there(&f, "shifts/night"));
        assert!(written.len() > 3, "{written:?}");
        let project = read(&f, "inbox/snag-log.md");
        for line in written
            .into_iter()
            .chain((0..60).map(|n| format!("- first {n}. · seen\n")))
        {
            kept_once(&f, &line, &project);
        }
        assert_eq!(half_moved(&f), [] as [&str; 0]);
    }
}

#[test]
fn what_came_along_with_the_folder_is_carried_from_the_archive() {
    let f = night("safety-moved");
    // As if it had been written between the last look at the open work and the move, and the
    // filing had been cut short right after it.
    let dir = state(&f);
    fs::create_dir_all(dir.join("archive")).expect("the archive");
    fs::rename(dir.join("shifts/night"), dir.join("archive/night")).expect("the move");
    f.file("archive/night/.shift-id", "abcdef0123456789\n");
    f.file(
        "archive/night/inbox/parking-lot.md",
        "# Parking lot\n\n---\n\n- Which brush is next?\n",
    );
    f.file(
        "runtime/filing-night.journal",
        "run=night\nshift=abcdef0123456789\ndest=archive/night\ndate=2026-12-12\ncarry=true\nwhole=true\nstarted=x\n",
    );
    let (out, code) = ns(&f, &["repair", "archive", "--shift", "night", "--check"]);
    assert_eq!(code, INCOMPLETE, "{out}");
    let (out, code) = repair(&f);
    assert_eq!(code, 0, "{out}");
    assert_eq!(read(&f, "inbox/snag-log.md").matches("- a drip").count(), 3);
    assert!(there(&f, "inbox/decisions/colour-ab12.md"));
    let asked: Vec<String> = places(&f, "Which brush is next?")
        .into_iter()
        .filter(|p| p.contains("inbox/decisions/") && !p.contains("archive/"))
        .collect();
    assert_eq!(asked.len(), 1, "{asked:?}");
    let site = Site::open(&f.project, None).expect("the site opens");
    assert_eq!(drafts::open(&site).len(), 3);
    for page in ["contract.md", "items/02-paint-bb22.md", "inbox/snag-log.md"] {
        links_open(&f, &format!("archive/night/{page}"), &[]);
    }
    let after = all(&f);
    assert_eq!(repair(&f).1, 0);
    assert_eq!(all(&f), after);
}

/// The bodies of the drafts carried from the shift.
fn carried(f: &Fixture) -> Vec<String> {
    let site = Site::open(&f.project, None).expect("the site opens");
    drafts::open(&site)
        .into_iter()
        .filter(|k| !k.draft.source.is_empty())
        .map(|k| k.draft.body)
        .collect()
}

#[test]
fn a_draft_holds_the_whole_item() {
    let f = night("safety-item");
    let code =
        "```yaml\n## steps\n- tags: one\n  after item 1.\n  - [ ] not an item\n- [ ] nor this\n```";
    f.file(
        "shifts/night/punch-list.md",
        &format!(
            "# Punch List — night\n\n## Items\n\n- [ ] **1. Run.** <!-- id: aa11 -->\n  - Run:\n\n{code}\n\nAnd wait.\n\n- Verify: it runs.\n\n- [ ] **2. Paint.** <!-- id: bb22 -->\n  - Wide.\n"
        ),
    );
    let (out, status) = archive(&f);
    assert_eq!(status, 0, "{out}");
    let bodies = carried(&f);
    assert_eq!(bodies.len(), 2, "{bodies:?}");
    let run = bodies
        .iter()
        .find(|b| b.contains("- Run:"))
        .expect("the first item");
    for part in [code, "\nAnd wait.\n", "\n- Verify: it runs.\n"] {
        assert!(run.contains(part), "{part}: {run}");
    }
    let list = read(&f, "archive/night/punch-list.md");
    assert!(
        list.contains("- Verify: it runs.\n  - Carried forward: [Run]("),
        "{list}"
    );
}

#[test]
fn a_shift_archived_while_it_was_armed_is_filed_later_without_a_person() {
    let receipt = |tokens: &str, more: &str| {
        format!("# 1. One\n\n<!-- usage -->\n{tokens}\n<!-- /usage -->\n\nDone.\n{more}\n<!-- item: 1. One. -->\n")
    };
    for carry in [true, false] {
        let f = night(&format!("safety-armed-{carry}"));
        let one = "shifts/night/receipts/01-one-aa11.md";
        if !carry {
            f.file("shifts/night/punch-list.md", &done());
        }
        let ended = "shifts/night/runtime/.ended";
        let ending = read(&f, ended);
        fs::remove_file(state(&f).join(ended)).expect("it has not ended");
        f.file("shifts/night/runtime/.shift-armed", "");
        f.file(
            "shifts/night/runtime/shift-policy.json",
            "{\"schemaVersion\":1,\"shiftId\":\"abcdef0123456789\",\"createdAt\":\"2026-12-11T00:00:00Z\",\"source\":\"start-defaults\",\"deadlineEpoch\":null,\"verificationLevel\":\"final\",\"toolingPolicy\":\"existing-tools\"}\n",
        );
        // Copied twice while it works: the second copy has what was measured since.
        for tokens in ["four", "five"] {
            f.file(one, &receipt(tokens, ""));
            let (out, code) = ns(&f, &["archive-receipts", "--shift", "night"]);
            assert_eq!(code, 0, "{out}");
            let filed = read(&f, "archive/night/receipts/01-one-aa11.md");
            assert!(filed.contains(tokens), "{filed}");
        }
        fs::remove_file(state(&f).join("shifts/night/runtime/.shift-armed")).expect("it ends");
        f.file(ended, &ending);
        f.file(
            one,
            &receipt("nine", "\n<!-- commands -->\nls\n<!-- /commands -->\n"),
        );
        let (out, code) = if carry {
            archive(&f)
        } else {
            ns(&f, &["archive-receipts", "--shift", "night"])
        };
        assert_eq!(code, 0, "{out}");
        let filed = read(&f, "archive/night/receipts/01-one-aa11.md");
        assert!(
            filed.contains("nine") && filed.contains("<!-- commands -->"),
            "{filed}"
        );
        assert!(!there(&f, one));
        assert!(!there(&f, "shifts/night"));
        assert!(!there(&f, "runtime/filing-night.journal"));
    }
}

#[test]
fn an_item_an_earlier_shift_carried_is_carried_again_when_it_is_open_again() {
    let f = night("safety-again");
    let earlier = "  - Carried forward: [Paint](../../staging/drafts/other-dd44.md#carried-0123456789ab) · open when filed on 2026-12-01\n";
    f.file(
        "shifts/night/punch-list.md",
        &LIST.replace(
            "  - Verify: it dries.\n",
            &format!("  - Verify: it dries.\n{earlier}"),
        ),
    );
    // The place it is filed at is taken, so every transfer is done and the folder stays.
    let claim = "archive/night/.shift-id";
    f.file(claim, "fedcba9876543210\n");
    f.file(
        "runtime/filing-night.journal",
        "run=night\nshift=abcdef0123456789\ndest=archive/night\ndate=2026-12-12\ncarry=true\nwhole=true\nstarted=x\n",
    );
    for _ in 0..2 {
        assert_eq!(archive(&f).1, INCOMPLETE);
        assert_eq!(carried(&f).len(), 2, "each of this shift's two, once");
    }
    f.file(claim, "abcdef0123456789\n");
    let (out, code) = repair(&f);
    assert_eq!(code, 0, "{out}");
    let bodies = carried(&f);
    assert_eq!(bodies.len(), 2);
    assert!(bodies.iter().any(|b| b.contains("it dries")));
    let list = read(&f, "archive/night/punch-list.md");
    assert_eq!(
        list.matches("Carried forward: [Paint](").count(),
        3,
        "{list}"
    );
}

#[test]
fn a_snag_edited_between_its_copy_and_its_reference_stands_once_in_its_newest_words() {
    let log = "shifts/night/inbox/snag-log.md";
    let claim = "archive/night/.shift-id";
    let cut = |name: &str| {
        let f = night(name);
        let original = read(&f, log);
        f.file(claim, "fedcba9876543210\n");
        f.file(
            "runtime/filing-night.journal",
            "run=night\nshift=abcdef0123456789\ndest=archive/night\ndate=2026-12-12\ncarry=true\nwhole=true\nstarted=x\n",
        );
        assert_eq!(archive(&f).1, INCOMPLETE);
        f.file(claim, "abcdef0123456789\n");
        (f, original)
    };
    let (f, original) = cut("safety-edited");
    let edited = original.replacen(
        "- a drip · on item 2\n",
        "- a drip · on item 2, worse now\n",
        1,
    );
    f.file(log, &edited);
    let (out, code) = repair(&f);
    assert_eq!(code, 0, "{out}");
    let project = read(&f, "inbox/snag-log.md");
    // The project's own, the one left as it was, and the edited one.
    assert_eq!(
        project.matches("- a drip · on item 2\n").count(),
        2,
        "{project}"
    );
    assert_eq!(project.matches("worse now").count(), 1, "{project}");
    assert_eq!(project.matches("  From: [night").count(), 2, "{project}");
    let filed = read(&f, "archive/night/inbox/snag-log.md");
    for line in filed.lines().filter(|l| l.starts_with("Carried forward:")) {
        let (_, id) = line.split_once('#').expect("an anchor");
        let id = id.split(')').next().expect("its end");
        assert_eq!(project.matches(id).count(), 1, "{id}: {project}");
    }

    // Edited on both sides: neither is overwritten, and the filing says so.
    let (f, original) = cut("safety-edited-both");
    let ours = original.replace("- a drip · on item 2\n", "- a drip · on item 2, ours\n");
    f.file(log, &ours);
    let theirs = read(&f, "inbox/snag-log.md").replace(
        "- a drip · on item 2\n  From",
        "- a drip · on item 2, theirs\n  From",
    );
    f.file("inbox/snag-log.md", &theirs);
    let (out, code) = repair(&f);
    assert_eq!(code, INCOMPLETE, "{out}");
    assert!(out.contains("both were edited"), "{out}");
    assert_eq!(read(&f, log), ours);
    assert_eq!(read(&f, "inbox/snag-log.md"), theirs);
}

#[test]
fn a_filing_that_leaves_a_record_behind_says_so_until_it_is_settled() {
    let f = night("safety-left");
    f.file("shifts/night/punch-list.md", &done());
    f.file("archive/night/.shift-id", "abcdef0123456789\n");
    let filed = "archive/night/receipts/01-one-aa11.md";
    f.file(filed, "# 1. One\n\nSomething else.\n");
    for args in [
        &["archive-receipts", "--shift", "night"][..],
        &["repair", "archive", "--shift", "night", "--check"][..],
        &["repair", "archive", "--shift", "night"][..],
    ] {
        let (out, code) = ns(&f, args);
        assert_eq!(code, INCOMPLETE, "{args:?}: {out}");
        assert!(out.contains("01-one-aa11.md"), "{args:?}: {out}");
        assert!(read(&f, filed).contains("Something else."));
        assert!(there(&f, "shifts/night/receipts/01-one-aa11.md"));
    }
    fs::remove_file(state(&f).join(filed)).expect("the person keeps the live one");
    let (out, code) = repair(&f);
    assert_eq!(code, 0, "{out}");
    assert!(read(&f, filed).contains("Done."));
    let (out, code) = ns(&f, &["repair", "archive", "--shift", "night", "--check"]);
    assert_eq!(code, 0, "{out}");
}

#[test]
fn a_workspace_that_keeps_one_shift_files_hidden_evidence_too() {
    let f = Fixture::new("safety-one-shift");
    f.file("state-version", "2\n");
    f.file("punch-list.md", &done());
    f.file("receipts/01-one-aa11.md", "# 1. One\n\nDone.\n");
    f.file("receipts/01-one-aa11/shot.txt", "shot\n");
    f.file("receipts/01-one-aa11/.raw", "raw\n");
    f.file("receipts/01-one-aa11/.trace/log.txt", "trace\n");
    f.file("run/.ended", "shiftId=abcdef0123456789\nshiftName=night\n");
    let (out, code) = ns(&f, &["archive-receipts"]);
    assert_eq!(code, 0, "{out}");
    assert!(!there(&f, "receipts/01-one-aa11"), "{out}");
    for (name, text) in [(".raw", "raw\n"), (".trace/log.txt", "trace\n")] {
        let at = format!("archive/night/receipts/01-one-aa11/{name}");
        assert_eq!(read(&f, &at), text, "{out}");
    }
}

#[test]
fn a_filed_shift_still_shows_who_approved_and_started_it() {
    let f = night("safety-verify");
    f.file(
        "shifts/night/plan-record.md",
        "# Record — night\n\n- approved · Ali · 2026-12-01 10:00 · revision 1.2.3\n- started · Mina · 2026-12-01 11:00 · revision 1.2.3 · shift night\n",
    );
    let lines = || {
        let (out, code) = ns(&f, &["verify", "--json"]);
        assert_eq!(code, 0, "{out}");
        let report: serde_json::Value = serde_json::from_str(out.trim()).expect("JSON");
        let of = |a: &serde_json::Value| {
            let p = &a["payload"];
            [&p["actionId"], &p["action"], &p["actor"], &p["targets"]].map(ToString::to_string)
        };
        let actions = report["actions"].as_array().expect("actions");
        (
            actions.iter().map(of).collect::<Vec<_>>(),
            report["missingHistory"].to_string(),
        )
    };
    let before = lines();
    assert_eq!(before.0.len(), 2, "{before:?}");
    let (out, code) = archive(&f);
    assert_eq!(code, 0, "{out}");
    assert_eq!(lines(), before);
    // The next shift of the same name has lines of its own.
    f.file("shifts/night/punch-list.md", LIST);
    f.file(
        "shifts/night/plan-record.md",
        "# Record — night\n\n- started · Omar · 2026-12-09 11:00 · revision 4.5.6 · shift night\n",
    );
    let (now, _) = lines();
    let mut ids: Vec<&String> = now.iter().map(|line| &line[0]).collect();
    ids.sort();
    ids.dedup();
    assert_eq!((now.len(), ids.len()), (3, 3), "{now:?}");
}
