//! `ns decide` answers as `runtime/decide.sh` does: every answer kind, a follow-up that starts a
//! plan and one that adds to it, an id nothing matches, a notice, a project-inbox decision, and the
//! usage errors. Answer times and new item ids are compared as placeholders.

use std::path::{Path, PathBuf};
use std::process::Command;

use nightshift_application::filing::filed_shift;
use nightshift_application::project::site::Site;
use nightshift_domain::decision::{standing, State};
use nightshift_domain::record;
use regex::Regex;

use crate::support::{native, Fixture};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn site(f: &Fixture) {
    f.file("state-version", "5\n");
    f.file(
        "shifts/night/punch-list.md",
        "# Punch List — night\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n",
    );
    for (name, title) in [
        ("which-db-qq11", "Which database?"),
        ("ship-it-rr22", "Ship it?"),
        ("rename-ss33", "Rename the flag?"),
        ("later-tt44", "Do it later?"),
        ("again-uu55", "Another later?"),
    ] {
        f.file(&format!("shifts/night/inbox/decisions/{name}.md"), &format!("---\nkind: decision\nrun: night\nstatus: open\ncreated: 2026-12-10 09:00 (UTC+04:00)\n---\n# {title}\n\nSome context.\n"));
    }
    f.file("shifts/night/inbox/decisions/notice-vv66.md", "---\nkind: notice\nstatus: open\ncreated: 2026-12-10 09:00 (UTC+04:00)\n---\n# [notice] revived the shift\n");
    f.file("inbox/decisions/carried-ww77.md", "---\nkind: decision\nstatus: open\ncreated: 2026-12-02 10:00 (UTC+04:00)\n---\n# A carried choice\n");
}

fn normal(text: &str) -> String {
    let time = Regex::new(
        r"[0-9]{4}-[0-9]{2}-[0-9]{2} [0-9]{2}:[0-9]{2}(:[0-9]{2})? \(UTC[+-][0-9]{2}:[0-9]{2}\)",
    )
    .expect("compiles");
    let id = Regex::new(r"<!-- id: [a-z0-9]{4} -->").expect("compiles");
    let linked = Regex::new(r"\.md#[a-z0-9]{4}\)").expect("compiles");
    let text = linked.replace_all(text, ".md#<id>)");
    let of_item =
        Regex::new(r"((?:items/|\()[0-9]+-[a-z0-9-]+-)[a-z0-9]{4}\.md").expect("compiles");
    let text = of_item.replace_all(&text, "${1}<id>.md");
    id.replace_all(&time.replace_all(&text, "<time>"), "<!-- id: <id> -->")
        .into_owned()
}

fn tree(root: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d)
            .expect("the folder reads")
            .filter_map(Result::ok)
        {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if !path.to_string_lossy().contains(".lock") {
                let rel = crate::support::fixture_path(path.strip_prefix(root).expect("inside"));
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                let text = if rel.ends_with(".plan-id") {
                    crate::support::plan_identity_read_as_one(&text)
                } else {
                    text
                };
                out.push((normal(&rel), normal(&crate::support::dated(&text))));
            }
        }
    }
    out.sort();
    out
}

fn call(command: &mut Command, project: &Path) -> (String, String, i32) {
    command
        .env("NIGHTSHIFT_PLUGIN_ROOT", repo().join("plugins/nightshift"))
        .env_remove("NIGHTSHIFT_SHIFT")
        .current_dir(project);
    let run = std::mem::replace(command, Command::new("true"));
    let (out, err, code) = crate::support::execute(run, None);
    let p = project.display().to_string();
    let scrub = |t: &str| normal(t).replace(&p, "<project>");
    (scrub(&out), scrub(&err), code)
}

#[test]
fn decisions_are_answered_as_the_shell_answers_them() {
    let (theirs, ours) = (Fixture::new("decide-shell"), Fixture::new("decide-native"));
    site(&theirs);
    site(&ours);
    // An answer is timed to the minute and the newest sorts first; the recorded run gave every
    // answer one minute, so the calls start where they fit in one.
    let second = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("the clock is past 1970")
        .as_secs()
        % 60;
    if second > 30 {
        std::thread::sleep(std::time::Duration::from_secs(60 - second));
    }
    let calls: [&[&str]; 12] = [
        &["qq11", "approve", "--by", "Ana"],
        &["rr22", "reject", "--by", "Ana", "--note", "Not this week."],
        &["ss33", "ignore", "--by", "Bo"],
        &["tt44", "follow-up", "--by", "Ana", "--plan", "Later work"],
        &[
            "uu55",
            "follow-up",
            "--by",
            "Ana",
            "--plan",
            "Later work",
            "--note",
            "Same plan.",
        ],
        &["qq11", "reject", "--by", "Bo"],
        &["zz00", "approve", "--by", "Ana"],
        &["vv66", "approve", "--by", "Ana"],
        &["ww77", "approve", "--by", "Ana"],
        &["qq11", "maybe"],
        &["qq11", "follow-up", "--by", "Ana"],
        &["qq11", "approve", "--by", "A · B"],
    ];
    for args in calls {
        let mut shell = Command::new("bash");
        shell
            .arg(repo().join("plugins/nightshift/runtime/decide.sh"))
            .arg("--project")
            .arg(&theirs.project)
            .args(args);
        let mut native = Command::new(env!("CARGO_BIN_EXE_ns"));
        native
            .arg("decide")
            .arg("--project")
            .arg(&ours.project)
            .args(args);
        // The core takes more answers than the shell did, and names them all when it knows none.
        let (out, err, code) = call(&mut shell, &theirs.project);
        let err = err.replace(
            "approve, reject, follow-up or ignore",
            "approve, reject, answer, follow-up, later, ignore, wait or label",
        );
        assert_eq!(
            call(&mut native, &ours.project),
            (out, err, code),
            "{args:?}"
        );
        assert_eq!(
            tree(&ours.project),
            tree(&theirs.project),
            "the files after {args:?}"
        );
    }
    for args in [&[][..], &["--by"][..], &["--bogus"][..]] {
        let mut shell = Command::new("bash");
        shell
            .arg(repo().join("plugins/nightshift/runtime/decide.sh"))
            .args(args);
        let mut native = Command::new(env!("CARGO_BIN_EXE_ns"));
        native.arg("decide").args(args);
        assert_eq!(
            call(&mut native, &ours.project),
            call(&mut shell, &theirs.project),
            "{args:?}"
        );
    }
    let plan = crate::support::read_record(
        theirs
            .project
            .join(".nightshift/plans/later-work/punch-list.md"),
    )
    .unwrap_or_default();
    assert!(
        plan.contains("Do it later?") && plan.contains("Another later?"),
        "the shell's plan: {plan}"
    );
}

#[test]
fn the_app_tells_a_refusal_whole() {
    let f = Fixture::new("refusals");
    site(&f);
    let told = |args: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
        command
            .args(args)
            .arg("--project")
            .arg(&f.project)
            .current_dir(&f.project)
            .env("HOME", f.project.join(".home"))
            .env("NIGHTSHIFT_PLUGIN_ROOT", crate::support::plugin_root());
        let (out, err, code) = crate::support::execute(command, None);
        assert_eq!(code, 1, "{args:?}: {out}{err}");
        nightshift_application::app::verbs::reason(&out).unwrap_or_default()
    };
    for (args, opens) in [
        (
            &["draft", "new", "--title", "Faster start", "--tags", "zz"][..],
            "There is no tag named zz; tags: ",
        ),
        (
            &["draft", "show", "zz00"],
            "There is no draft named zz00: there are no drafts yet",
        ),
        (
            &["decide", "qq11", "label", "--tags", "zz"],
            "There is no tag named zz; tags: ",
        ),
        (
            &["decide", "zz00", "approve", "--by", "Ana"],
            "There is no decision named zz00; open decisions: ",
        ),
        (
            &["snag", "draft", "zz00"],
            "There is no open finding named zz00",
        ),
    ] {
        let said = told(args);
        assert!(said.starts_with(opens), "{args:?}: {said}");
    }
}

/// The answer box and a shell both take an answer on several lines; its words stay apart.
#[test]
fn an_answer_on_several_lines_keeps_its_words() {
    let f = Fixture::new("decide-lines");
    site(&f);
    let words = "Not this week.\nThe export comes first.\n";
    let answer = ["qq11", "answer", "--by", "Ana", "--note", words];
    let (out, err, code) = native(&f, "decide", &answer);
    assert_eq!(code, 0, "{out}{err}");
    let text = crate::support::read_record(
        f.project
            .join(".nightshift/shifts/night/inbox/decisions/which-db-qq11.md"),
    )
    .expect("the decision reads");
    assert!(
        text.ends_with("\nNot this week. The export comes first.\n"),
        "{text}"
    );
}

/// A decision a person made in a conversation, with no shift asking, is in the project's own decisions
/// with its reason, who made it and how to open the conversation; told twice it is there once, and a
/// change of mind answers it again.
#[test]
fn a_decision_made_in_a_conversation_joins_the_projects_own() {
    let f = Fixture::new("decide-record");
    f.file("state-version", "5\n");
    let conversation = "0f9c2b7a-1111-4222-8333-444455556666";
    let made = [
        "record",
        "--by",
        "Ana",
        "--title",
        "Where sessions are kept",
        "--decision",
        "Keep them in Postgres.",
        "--why",
        "One store to back up.",
        "--rejected",
        "Redis, since it is one more service.",
        "--conversation",
        conversation,
    ];
    let (out, err, code) = native(&f, "decide", &made);
    assert_eq!(code, 0, "{out}{err}");
    let id = out
        .split_whitespace()
        .nth(2)
        .expect("the id is told")
        .to_owned();
    let folder = f.project.join(".nightshift/inbox/decisions");
    let files = || -> Vec<PathBuf> {
        std::fs::read_dir(&folder)
            .expect("the project's decisions")
            .filter_map(Result::ok)
            .map(|e| e.path())
            .collect()
    };
    let [file] = files().try_into().expect("one decision");
    let text = crate::support::read_record(&file).expect("the decision reads");
    assert_eq!(standing(&text), State::Answered);
    assert_eq!(record::get(&text, "by"), "Ana");
    assert_eq!(
        nightshift_domain::decision::said_in(&text),
        "Keep them in Postgres."
    );
    for told in [
        "One store to back up.",
        "Redis, since it is one more service.",
        "`ns conversation 0f9c2b7a`",
    ] {
        assert!(text.contains(told), "{told} is not in {text}");
    }
    let index = std::fs::read_to_string(f.project.join(".nightshift/decisions.md"))
        .expect("the project's list of decisions");
    assert!(index.contains("Where sessions are kept"), "{index}");

    let (out, err, code) = native(&f, "decide", &made);
    assert_eq!((code, out.contains(&id)), (0, true), "{out}{err}");
    assert_eq!(files().len(), 1, "told twice, kept once");

    let changed = [
        &id,
        "answer",
        "--by",
        "Ana",
        "--note",
        "Use Redis after all.",
    ];
    let (out, err, code) = native(&f, "decide", &changed);
    assert_eq!(code, 0, "{out}{err}");
    let text = crate::support::read_record(&file).expect("the decision reads");
    assert_eq!(
        nightshift_domain::decision::said_in(&text),
        "Use Redis after all."
    );
    assert!(text.contains("Keep them in Postgres."), "{text}");

    let (_, _, code) = native(&f, "decide", &["record", "--by", "Ana", "--title", "Half"]);
    assert_eq!(code, 2, "a decision without its words is refused");
    assert_eq!(files().len(), 1);
}

/// What a person decides in the conversation that works a shift is kept with that shift's decisions, once,
/// and the agent that takes the shift over is sent to them. Any other conversation's is the project's.
#[test]
fn a_decision_made_in_a_shifts_conversation_joins_the_shifts() {
    let f = Fixture::new("decide-shift");
    f.file("state-version", "5\n");
    f.file(
        "shifts/night/punch-list.md",
        "# Punch List — night\n\n## Items\n\n- [ ] **1. Paint.** <!-- id: aa11 -->\n",
    );
    f.file("shifts/night/runtime/.shift-armed", "");
    f.file("shifts/night/runtime/.shift-session", "s-night\n");
    let decide = |title: &str, conversation: &str| {
        let made = [
            "record",
            "--by",
            "Ana",
            "--title",
            title,
            "--decision",
            "Blue, not green.",
            "--conversation",
            conversation,
        ];
        let (out, err, code) = native(&f, "decide", &made);
        assert_eq!(code, 0, "{out}{err}");
    };
    let kept = |inbox: &str| -> Vec<String> {
        std::fs::read_dir(f.project.join(".nightshift").join(inbox).join("decisions"))
            .into_iter()
            .flatten()
            .map(|e| crate::support::read_record(e.expect("an entry").path()).expect("it reads"))
            .collect()
    };
    decide("Colour of the button", "s-night");
    decide("Colour of the button", "s-night");
    let [ours] = kept("shifts/night/inbox")
        .try_into()
        .expect("kept once, with the shift");
    assert_eq!(record::get(&ours, "shift"), "night");
    assert_eq!(standing(&ours), State::Answered);
    assert_eq!(kept("inbox").len(), 0);

    decide("Name of the product", "s-other");
    assert_eq!(kept("shifts/night/inbox").len(), 1);
    assert_eq!(kept("inbox").len(), 1);

    let index = std::fs::read_to_string(f.project.join(".nightshift/decisions.md"))
        .expect("the project's list of decisions");
    for title in ["Colour of the button", "Name of the product"] {
        assert!(index.contains(title), "{title} is not in {index}");
    }
    let shift = Site::open(&f.project, Some("night".to_owned())).expect("the shift opens");
    let brief = nightshift_application::shift::handoff::brief(&shift);
    assert!(
        brief.contains(".nightshift/shifts/night/inbox/decisions"),
        "{brief}"
    );
}

/// A decision whose file holds a byte that is no text is named with what to do, never as one that
/// is not there, and never written again without that byte.
#[test]
fn a_decision_with_a_damaged_byte_is_found_and_kept() {
    let f = Fixture::new("decide-damaged");
    site(&f);
    let file = f
        .project
        .join(".nightshift/shifts/night/inbox/decisions/which-db-qq11.md");
    let mut damaged = std::fs::read(&file).expect("the decision reads");
    damaged.extend_from_slice(b"caf\xe9\n");
    crate::support::write_record(&file, &damaged).expect("written");
    let (out, err, code) = native(&f, "decide", &["qq11", "approve", "--by", "Ana"]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(out.contains("save it again as UTF-8 text"), "{out}{err}");
    assert_eq!(std::fs::read(&file).expect("it reads"), damaged);
    let (out, err, _) = native(&f, "decide", &["zz99", "approve", "--by", "Ana"]);
    assert!(out.contains("Which database?"), "{out}{err}");
}

/// A decision filed with its shift is answered as any other. One that its list still holds as an
/// entry says how to give it a file, and keeps its id when it gets one.
#[test]
fn an_old_decision_takes_an_answer_once_it_has_a_file() {
    let f = Fixture::new("decide-filed");
    f.file("state-version", "5\n");
    let place = "archive/2026-01-08-night";
    f.file(
        &format!("{place}/inbox/parking-lot.md"),
        "# Parking lot\n\n---\n\n- Which colour? · Default: blue\n",
    );
    let shift = f.project.join(".nightshift").join(place);
    let list = shift.join("inbox/parking-lot.md");
    let project = Site::open(&f.project, None).expect("the project opens");
    let entries = filed_shift::listed(&project, &shift, &list).expect("the list reads");
    let id = record::get(&entries[0], "id");
    let answer = [id.as_str(), "approve", "--by", "Ana"];

    let (out, err, code) = native(&f, "decide", &answer);
    assert_eq!(code, 1, "{out}{err}");
    let said = nightshift_application::app::verbs::reason(&out).unwrap_or_default();
    assert!(
        said.starts_with("\"Which colour?\" is an entry of an old list"),
        "{said}"
    );

    let (out, err, code) = native(&f, "migrate-state", &["--apply"]);
    assert_eq!(code, 0, "{out}{err}");
    let (out, err, code) = native(&f, "decide", &answer);
    assert_eq!(code, 0, "{out}{err}");
    let texts: Vec<String> = std::fs::read_dir(shift.join("inbox/decisions"))
        .expect("the decisions list")
        .map(|e| crate::support::read_record(e.expect("an entry").path()).expect("it reads"))
        .collect();
    let [text] = texts.as_slice() else {
        panic!("one decision, one file: {texts:?}");
    };
    assert_eq!(standing(text), State::Approved, "{text}");
    assert_eq!(record::get(text, "by"), "Ana", "{text}");
    let page = crate::support::read_record(&list).expect("the page reads");
    assert!(page.contains("| Ana |"), "the page has the answer: {page}");
}

fn decision_file(f: &Fixture, name: &str) -> String {
    crate::support::read_record(
        f.project
            .join(".nightshift/shifts/night/inbox/decisions")
            .join(name),
    )
    .unwrap_or_default()
}

fn drafts_of(f: &Fixture) -> Vec<(String, String)> {
    let dir = f.project.join(".nightshift/staging/drafts");
    std::fs::read_dir(&dir).map_or_else(
        |_| Vec::new(),
        |entries| {
            entries
                .filter_map(Result::ok)
                .filter(|e| e.path().extension().is_some_and(|ext| ext == "md"))
                .map(|e| {
                    (
                        e.file_name().to_string_lossy().into_owned(),
                        crate::support::read_record(e.path()).unwrap_or_default(),
                    )
                })
                .collect()
        },
    )
}

/// Later and a follow-up put the person's note into the draft or the plan item.
#[test]
fn later_and_a_follow_up_carry_the_note() {
    let f = Fixture::new("decide-notes");
    site(&f);
    let (out, err, code) = native(
        &f,
        "decide",
        &[
            "tt44",
            "later",
            "--by",
            "Ana",
            "--note",
            "Keep the old flag.",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let drafts = drafts_of(&f);
    assert_eq!(drafts.len(), 1, "{drafts:?}");
    assert!(
        drafts[0].1.contains("**Note:** Keep the old flag."),
        "{}",
        drafts[0].1
    );
    let (out, err, code) = native(
        &f,
        "decide",
        &[
            "tt44",
            "later",
            "--by",
            "Ana",
            "--note",
            "And the export first.",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let drafts = drafts_of(&f);
    assert_eq!(drafts.len(), 1, "{drafts:?}");
    assert!(
        drafts[0].1.contains("**Note:** Keep the old flag.")
            && drafts[0].1.contains("**Note:** And the export first."),
        "{}",
        drafts[0].1
    );

    let (out, err, code) = native(
        &f,
        "decide",
        &[
            "uu55",
            "follow-up",
            "--by",
            "Ana",
            "--plan",
            "Later work",
            "--note",
            "Same plan.",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let plan =
        crate::support::read_record(f.project.join(".nightshift/plans/later-work/punch-list.md"))
            .unwrap_or_default();
    assert!(plan.contains("**Note:** Same plan."), "{plan}");
    assert!(plan.contains("Decision: [uu55]"), "{plan}");
}

/// Ends the shift of [`site`]: its one item ticked, its session clocked out.
fn end(f: &Fixture) {
    f.file(
        "shifts/night/punch-list.md",
        "# Punch List — night\n\n## Items\n\n- [x] **1. One.** <!-- id: aa11 -->\n",
    );
    f.file("shifts/night/runtime/.ended", "done\n");
}

/// Rejecting a decision of a finished shift without a destination records the reject and asks
/// where the correction goes. With a destination, the plan or the draft holds the note and the
/// two link to each other.
#[test]
fn reject_of_a_finished_shift_asks_where_the_correction_goes() {
    let f = Fixture::new("decide-reject-finished");
    site(&f);
    end(&f);
    let (out, err, code) = native(
        &f,
        "decide",
        &["rr22", "reject", "--by", "Ana", "--note", "Not this week."],
    );
    assert_eq!(code, 0, "{out}{err}");
    assert!(
        out.contains("ask where the correction goes")
            && out.contains("ns decide rr22 reject --plan")
            && out.contains("ns decide rr22 reject --draft"),
        "{out}"
    );
    let answered = decision_file(&f, "ship-it-rr22.md");
    assert_eq!(standing(&answered), State::Rejected, "{answered}");
    assert_eq!(drafts_of(&f).len(), 0);

    let (out, err, code) = native(
        &f,
        "decide",
        &[
            "rr22",
            "reject",
            "--by",
            "Ana",
            "--plan",
            "Later work",
            "--note",
            "Not this week.",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    assert!(!out.contains("ask where the correction goes"), "{out}");
    let plan =
        crate::support::read_record(f.project.join(".nightshift/plans/later-work/punch-list.md"))
            .unwrap_or_default();
    assert!(plan.contains("The default was rejected."), "{plan}");
    assert!(plan.contains("**Note:** Not this week."), "{plan}");
    assert!(plan.contains("Decision: [rr22]"), "{plan}");
    let answered = decision_file(&f, "ship-it-rr22.md");
    assert!(answered.contains("later-work"), "{answered}");

    let g = Fixture::new("decide-reject-draft");
    site(&g);
    end(&g);
    let (out, err, code) = native(
        &g,
        "decide",
        &[
            "ss33",
            "reject",
            "--by",
            "Bo",
            "--draft",
            "--note",
            "Leave the flag.",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let drafts = drafts_of(&g);
    assert_eq!(drafts.len(), 1, "{drafts:?}");
    assert!(
        drafts[0].1.contains("The default was rejected.")
            && drafts[0].1.contains("**Note:** Leave the flag.")
            && drafts[0].1.contains("rename-ss33.md"),
        "{}",
        drafts[0].1
    );
    let answered = decision_file(&g, "rename-ss33.md");
    assert_eq!(standing(&answered), State::Rejected, "{answered}");
    assert!(answered.contains(&drafts[0].0), "{answered}");
}

/// Rejecting a decision of a running shift asks nothing and reaches the shift.
#[test]
fn reject_of_a_running_shift_asks_nothing() {
    let f = Fixture::new("decide-reject-running");
    site(&f);
    f.file("shifts/night/runtime/.shift-armed", "1\n");
    f.file(
        "shifts/night/inbox/decisions/ship-it-rr22.md",
        "---\nkind: decision\nrun: night\nstatus: open\ncreated: 2026-12-10 09:00 (UTC+04:00)\nask-until: 9999999999\non-timeout: default\nask-state: shown\n---\n# Ship it?\n\nSome context.\n",
    );
    let (out, err, code) = native(
        &f,
        "decide",
        &["rr22", "reject", "--by", "Ana", "--note", "Not this week."],
    );
    assert_eq!(code, 0, "{out}{err}");
    assert!(!out.contains("ask where the correction goes"), "{out}");
    let told =
        crate::support::read_record(f.project.join(".nightshift/shifts/night/inbox/messages.md"))
            .unwrap_or_default();
    assert!(told.contains("rr22") && told.contains("rejected"), "{told}");
    assert_eq!(drafts_of(&f).len(), 0);
    let answered = decision_file(&f, "ship-it-rr22.md");
    assert_eq!(standing(&answered), State::Rejected, "{answered}");
}
