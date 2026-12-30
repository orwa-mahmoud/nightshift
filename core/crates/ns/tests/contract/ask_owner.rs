//! A decision put to the owner live: the settings a project and one run keep, the card a parked
//! decision carries, what the shift is told when it opens and when its time runs out, and an
//! answer that takes effect once whoever sends it, however often.

use std::path::Path;
use std::process::Command;

use nightshift_application::project::site::Site;
use nightshift_domain::ask::{self, Card, CardState, OnTimeout};
use nightshift_domain::record;

use crate::support::{execute, Fixture};

const PUNCH: &str = "# Punch List — night\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n";

fn site_with(f: &Fixture, ask_owner: &str) -> Site {
    f.file("state-version", "5\n");
    f.file("shifts/night/punch-list.md", PUNCH);
    f.file("shifts/night/runtime/.shift-armed", "");
    f.file("rules.json", &format!("{{\"askOwner\": {ask_owner}}}\n"));
    Site::open(&f.project, Some("night".into())).expect("the site opens")
}

fn ns(f: &Fixture, args: &[&str]) -> (String, String, i32) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .arg(args[0])
        .arg("--project")
        .arg(&f.project)
        .args(&args[1..])
        .current_dir(&f.project)
        .env("HOME", &f.project)
        .env("XDG_CONFIG_HOME", f.project.join(".config"))
        .env_remove("NIGHTSHIFT_SHIFT")
        .env_remove("NIGHTSHIFT_ASK_OWNER")
        .env_remove("NIGHTSHIFT_ASK_OWNER_WAIT");
    execute(command, None)
}

/// Park one decision and return its file and id.
fn parked(f: &Fixture, site: &Site, title: &str) -> (std::path::PathBuf, String) {
    nightshift_application::record::decisions::park(
        site,
        &format!("- {title} · Default: the first one. · Either would do."),
    )
    .expect("the decision parks");
    let dir = f.project.join(".nightshift/shifts/night/inbox/decisions");
    let file = std::fs::read_dir(&dir)
        .expect("the decisions folder reads")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| {
            crate::support::read_record(p)
                .is_ok_and(|t| nightshift_domain::decision::title(&t).contains(title))
        })
        .expect("the decision has a file");
    let name = file
        .file_name()
        .expect("a name")
        .to_string_lossy()
        .into_owned();
    let id = nightshift_domain::decision::file_id(&name).expect("the file carries an id");
    (file, id)
}

fn read(file: &Path) -> String {
    crate::support::read_record(file).expect("the decision reads")
}

/// Move a card's deadline, as time passing would.
fn until(file: &Path, at: i64) {
    let text = record::set(&read(file), ask::UNTIL, &at.to_string()).expect("the header takes it");
    crate::support::write_record(file, text).expect("the decision is written");
}

fn owner_messages(f: &Fixture) -> Vec<String> {
    crate::support::read_record(f.project.join(".nightshift/shifts/night/inbox/messages.md"))
        .unwrap_or_default()
        .split("\n## Owner")
        .skip(1)
        .map(str::to_owned)
        .collect()
}

fn tick(site: &Site) -> String {
    nightshift_application::host::pulse::notices_for(site, "s1", "claude")
}

#[test]
fn a_project_and_one_run_each_keep_their_own_way_of_asking() {
    let f = Fixture::new("ask-settings");
    f.file("state-version", "5\n");
    f.file("shifts/night/punch-list.md", PUNCH);
    f.file("rules.json", "{\"shift\": {\"isolation\": \"none\"}}\n");
    assert_eq!(
        ns(&f, &["ask-owner"]).0,
        "mode default built-in\nwaitMinutes 10 built-in\nonTimeout default built-in\n"
    );
    let (out, err, code) = ns(&f, &["ask-owner", "--mode", "ask", "--wait", "5"]);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(
        out,
        "mode ask rules\nwaitMinutes 5 rules\nonTimeout default built-in\n"
    );
    // The run changes one thing for itself and keeps the project's answer for the rest.
    let (out, _, code) = ns(
        &f,
        &["ask-owner", "--shift", "night", "--on-timeout", "wait"],
    );
    assert_eq!(code, 0);
    assert_eq!(
        out,
        "mode ask rules\nwaitMinutes 5 rules\nonTimeout wait shift\n"
    );
    assert_eq!(
        ns(&f, &["ask-owner"]).0,
        "mode ask rules\nwaitMinutes 5 rules\nonTimeout default built-in\n",
        "the project is as it was"
    );
    let rules =
        crate::support::read_record(f.project.join(".nightshift/rules.json")).expect("rules");
    assert!(
        rules.contains("\"isolation\": \"none\""),
        "the rest of the rules is kept: {rules}"
    );
    let (out, _, _) = ns(
        &f,
        &["ask-owner", "--shift", "night", "--unset", "onTimeout"],
    );
    assert_eq!(
        out,
        "mode ask rules\nwaitMinutes 5 rules\nonTimeout default built-in\n"
    );
    for bad in [
        &["--mode", "loud"][..],
        &["--wait", "0"],
        &["--on-timeout", "never"],
        &["--unset", "enabled"],
    ] {
        let mut args = vec!["ask-owner"];
        args.extend(bad);
        assert_eq!(ns(&f, &args).2, 1, "{bad:?}");
    }
}

#[test]
fn in_default_mode_a_parked_decision_is_as_it_always_was() {
    let f = Fixture::new("ask-default");
    let site = site_with(&f, "{\"mode\": \"default\"}");
    let (file, _) = parked(&f, &site, "Which store?");
    assert_eq!(Card::of(&read(&file)), None);
    f.file("shifts/night/runtime/.shift-session", "s1\n\n\n\nclaude\n");
    assert!(!tick(&site).contains("Which store?"));
}

/// A shift that goes on with its defaults hears each answer while it works, once, and is told to
/// rework what the default touched, also for a reject; a default that was approved asks for nothing.
#[test]
fn in_default_mode_an_answer_reaches_the_working_shift_as_a_follow_up() {
    let f = Fixture::new("ask-default-answer");
    let site = site_with(&f, "{\"mode\": \"default\"}");
    f.file("shifts/night/runtime/.shift-session", "s1\n\n\n\nclaude\n");
    let answers = [
        (
            "Which store?",
            "answer",
            "Use the second one.",
            "Rework what the default touched",
        ),
        (
            "Which font?",
            "reject",
            "Too thin.",
            "Rework what the default touched",
        ),
        ("Which colour?", "approve", "", "Your default stands"),
    ];
    for (title, answer, note, then) in answers {
        let (_, id) = parked(&f, &site, title);
        tick(&site);
        let mut call = vec!["decide", id.as_str(), answer, "--by", "Ana"];
        if !note.is_empty() {
            call.extend(["--note", note]);
        }
        assert_eq!(ns(&f, &call).2, 0, "{title}");
        let told = tick(&site);
        for part in [title, note, then] {
            assert!(told.contains(part), "{title}: {told}");
        }
        assert!(!tick(&site).contains(title), "{title} is told once");
    }
    assert_eq!(owner_messages(&f).len(), 3);
}

#[test]
fn a_card_opens_once_and_its_time_runs_out_once_each_rule_its_own_way() {
    for (rule, state, said) in [
        ("default", CardState::DefaultApplied, "Apply your default."),
        ("defer", CardState::Deferred, "It stays undecided"),
        ("wait", CardState::Waiting, "This shift waits for it"),
    ] {
        let f = Fixture::new(&format!("ask-card-{rule}"));
        let site = site_with(
            &f,
            &format!("{{\"mode\": \"ask\", \"waitMinutes\": 7, \"onTimeout\": \"{rule}\"}}"),
        );
        f.file("shifts/night/runtime/.shift-session", "s1\n\n\n\nclaude\n");
        let before = nightshift_application::system::clock::epoch_now();
        let (file, id) = parked(&f, &site, "Which store?");
        let card = Card::of(&read(&file)).expect("the decision carries its card");
        let now = nightshift_application::system::clock::epoch_now();
        assert!(
            (before + 7 * 60..=now + 7 * 60).contains(&card.until),
            "{rule}: {}",
            card.until
        );
        assert_eq!(
            (card.on_timeout, card.state),
            (OnTimeout::parse(rule).expect("a rule"), CardState::New)
        );

        let first = tick(&site);
        assert!(
            first.contains(&format!(
                "The decision 'Which store?' ({id}) is on the owner's screen until"
            )),
            "{rule}: {first}"
        );
        assert!(!tick(&site).contains("owner's screen"), "{rule}: said once");

        // A restart across the deadline: the file is all there is, and it still says when.
        until(&file, now - 1);
        let site = Site::open(&f.project, Some("night".into())).expect("the site opens again");
        let expired = tick(&site);
        assert!(
            expired.contains(said) && expired.contains("after 7 minutes"),
            "{rule}: {expired}"
        );
        assert_eq!(Card::of(&read(&file)).expect("a card").state, state);
        assert_eq!(
            record::get(&read(&file), "status"),
            "open",
            "{rule}: recorded as an open decision"
        );
        assert!(
            !tick(&site).contains("after 7 minutes"),
            "{rule}: said once"
        );
    }
}

#[test]
fn the_first_answer_takes_effect_once_and_a_retry_changes_nothing() {
    let f = Fixture::new("ask-answer");
    let site = site_with(&f, "{\"mode\": \"ask\", \"waitMinutes\": 7}");
    let (file, id) = parked(&f, &site, "Which store?");
    let approve = [
        "decide",
        id.as_str(),
        "approve",
        "--by",
        "Ana",
        "--note",
        "The first.",
        "--submission",
        "win-a-1",
    ];
    let (out, err, code) = ns(&f, &approve);
    assert_eq!(
        (code, out.as_str()),
        (0, format!("ok answer approved {id} by Ana\n").as_str()),
        "{err}"
    );
    // The acknowledgement was lost and the same window sends it again.
    assert_eq!(
        ns(&f, &approve),
        (
            format!("ok answer approved {id} by Ana\n"),
            String::new(),
            0
        )
    );
    // Another window answered at the same moment and lost.
    let (out, _, code) = ns(
        &f,
        &[
            "decide",
            id.as_str(),
            "reject",
            "--by",
            "Bo",
            "--submission",
            "win-b-1",
        ],
    );
    assert_eq!(code, 3);
    assert!(
        out.starts_with("refuse answered approved by Ana\n"),
        "{out}"
    );

    let text = read(&file);
    assert_eq!(
        (record::get(&text, "status"), record::get(&text, "by")),
        ("approved".to_owned(), "Ana".to_owned())
    );
    assert_eq!(text.matches("## Answer").count(), 1, "{text}");
    assert_eq!(
        record::get(&text, ask::FOLLOW_UP),
        "",
        "an answer in time is no follow-up"
    );
    let sent = owner_messages(&f);
    assert_eq!(sent.len(), 1, "the shift hears one answer: {sent:?}");
    assert!(
        sent[0].contains(&format!(
            "Answer to the decision 'Which store?' ({id}): approved. The first."
        )),
        "{sent:?}"
    );
    assert!(!sent[0].contains("follow-up"));
    // The shift reads it at its next step, and the answered card says nothing more.
    f.file("shifts/night/runtime/.shift-session", "s1\n\n\n\nclaude\n");
    let told = tick(&site);
    assert!(
        told.contains("Answer to the decision 'Which store?'"),
        "{told}"
    );
    assert!(!told.contains("on the owner's screen"), "{told}");
}

#[test]
fn an_answer_in_a_terminal_reaches_the_shift_and_one_the_shift_records_is_not_sent_back() {
    let f = Fixture::new("ask-terminal");
    let site = site_with(&f, "{\"mode\": \"ask\"}");
    f.file("shifts/night/runtime/.shift-session", "s1\n\n\n\nclaude\n");
    let (_, asked) = parked(&f, &site, "Which store?");
    let (_, told) = parked(&f, &site, "Which font?");
    assert_eq!(ns(&f, &["decide", &asked, "approve", "--by", "Ana"]).2, 0);
    let mut own = Command::new(env!("CARGO_BIN_EXE_ns"));
    own.args(["decide", "--project"])
        .arg(&f.project)
        .args([told.as_str(), "approve", "--by", "Ana"])
        .env("HOME", &f.project)
        .env("XDG_CONFIG_HOME", f.project.join(".config"));
    for host in nightshift_application::host::hosts::names() {
        let names =
            nightshift_application::host::hosts::field(host, "SESSION_ENV").unwrap_or_default();
        for name in names.split_whitespace() {
            own.env(name, "s1");
        }
    }
    assert_eq!(execute(own, None).2, 0);
    let sent = owner_messages(&f);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert!(sent[0].contains("'Which store?'"), "{sent:?}");
}

#[test]
fn an_answer_after_the_default_shipped_is_one_follow_up() {
    let f = Fixture::new("ask-late");
    let site = site_with(&f, "{\"mode\": \"ask\", \"onTimeout\": \"default\"}");
    let (file, id) = parked(&f, &site, "Which store?");
    // The answer races the deadline and loses by a second, before the shift was even told.
    until(
        &file,
        nightshift_application::system::clock::epoch_now() - 1,
    );
    let late = [
        "decide",
        id.as_str(),
        "answer",
        "--by",
        "Ana",
        "--note",
        "Use the second one.",
        "--submission",
        "win-a-9",
    ];
    assert_eq!(ns(&f, &late).2, 0);
    assert_eq!(ns(&f, &late).2, 0, "the retry is acknowledged");
    let text = read(&file);
    assert_eq!(record::get(&text, "status"), "answered");
    assert_eq!(
        record::get(&text, ask::FOLLOW_UP),
        "after the default was applied"
    );
    let sent = owner_messages(&f);
    assert_eq!(
        sent.len(),
        1,
        "one follow-up, however often it is sent: {sent:?}"
    );
    assert!(sent[0].contains("answered. Use the second one. This answer came after the default was applied: it is a follow-up."), "{sent:?}");
}

#[test]
fn a_late_answer_to_a_deferred_or_waiting_decision_answers_it() {
    for rule in ["defer", "wait"] {
        let f = Fixture::new(&format!("ask-late-{rule}"));
        let site = site_with(
            &f,
            &format!("{{\"mode\": \"ask\", \"onTimeout\": \"{rule}\"}}"),
        );
        f.file("shifts/night/runtime/.shift-session", "s1\n\n\n\nclaude\n");
        let (file, id) = parked(&f, &site, "Which store?");
        until(
            &file,
            nightshift_application::system::clock::epoch_now() - 60,
        );
        assert!(
            !tick(&site).is_empty(),
            "{rule}: the shift is told its time ran out"
        );
        // The shift waits on it without a host timeout cutting the wait short.
        assert_eq!(
            ns(&f, &["decide", id.as_str(), "wait", "--seconds", "0"]).0,
            format!("ok waiting {id}\n")
        );
        assert_eq!(
            ns(
                &f,
                &[
                    "decide",
                    id.as_str(),
                    "reject",
                    "--by",
                    "Ana",
                    "--note",
                    "Not this way.",
                    "--submission",
                    "w1"
                ]
            )
            .2,
            0
        );
        let text = read(&file);
        assert_eq!(record::get(&text, "status"), "rejected", "{rule}");
        assert_eq!(
            record::get(&text, ask::FOLLOW_UP),
            "",
            "{rule}: it answers the decision itself"
        );
        let waited = ns(&f, &["decide", id.as_str(), "wait"]).0;
        assert!(
            waited.starts_with(&format!("ok answer rejected {id} by Ana\n"))
                && waited.contains("Not this way."),
            "{rule}: {waited}"
        );
        assert_eq!(owner_messages(&f).len(), 1, "{rule}");
    }
}
