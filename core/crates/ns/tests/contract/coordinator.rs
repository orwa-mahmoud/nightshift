//! Moving a shift's coordinator along its fallback: the entry in use is remembered by its place,
//! a failed launch is counted only on what its CLI reported, and a fresh session starts from the
//! run's records alone.

use nightshift_application::crew::coordinator::{self, Decision, Dest};
use nightshift_application::project::site::Site;

use crate::support::Fixture;

const PUNCH: &str = "# Punch List — night\n\nUse no helper.\n\n## Items\n\n- [x] **1. Done one.** <!-- id: aa11 -->\n- [ ] **2. Open two.** <!-- id: bb22 -->\n- [ ] **3. Open three.** <!-- id: cc33 -->\n";
/// Two providers on one host, then another host.
const FALLBACK: &str = r#"[{"host": "claude", "connection": "work", "model": "opus"}, {"host": "claude", "connection": "bedrock"}, {"host": "codex", "effort": "high"}]"#;

fn site(f: &Fixture, workers: &str) -> Site {
    f.file("state-version", "5\n");
    f.file("shifts/night/punch-list.md", PUNCH);
    f.file("shifts/night/runtime/.shift-armed", "");
    f.file("shifts/night/runtime/.shift-session", "s1\n\n\n\nclaude\n");
    f.file("rules.json", &format!("{{\"agents\": {workers}}}\n"));
    Site::open(&f.project, Some("night".into())).expect("the site opens")
}

fn with_fallback(extra: &str) -> String {
    format!("{{\"coordinator\": {{\"fallback\": {FALLBACK}}}{extra}}}")
}

/// What a Claude Code launch prints when it ends: its result line, and anything before it.
fn output(
    f: &Fixture,
    before: &str,
    error: bool,
    turns: u64,
    tokens: Option<u64>,
    ms: u64,
) -> std::path::PathBuf {
    let usage = tokens.map_or_else(String::new, |t| {
        format!(r#","usage":{{"input_tokens":{t},"output_tokens":0}}"#)
    });
    f.file(
        "shifts/night/runtime/worker-output.log",
        &format!("{before}{{\"type\":\"result\",\"is_error\":{error},\"num_turns\":{turns},\"duration_ms\":{ms}{usage}}}\n"),
    );
    f.project
        .join(".nightshift/shifts/night/runtime/worker-output.log")
}

/// A failed launch whose words are all of `output`.
fn launch_failed(site: &Site, output: &std::path::Path) -> Option<Decision> {
    coordinator::launch_failed(site, output, 0)
}

fn moved(decision: Option<Decision>) -> Option<(Dest, &'static str)> {
    match decision {
        Some(Decision::Switch { dest, why, .. }) => Some((dest, why)),
        _ => None,
    }
}

#[test]
fn the_entry_in_use_is_kept_by_its_place_across_restarts() {
    let f = Fixture::new("coord-entries");
    let s = site(&f, &with_fallback(""));
    // The owner's own selection runs on claude; the first entry is another connection there.
    let first = coordinator::next(&s).expect("a first entry");
    assert_eq!(
        (
            first.entry,
            first.host.as_str(),
            first.connection.as_str(),
            first.model.as_str(),
            first.effort.as_str()
        ),
        (0, "claude", "work", "opus", "")
    );
    coordinator::announce(&s, "claude", &first, "later", None);
    // The watchman starts again: the same host name owns the shift, and the move goes on from
    // the entry in use, not back to the first one that names that host.
    let again = Site::open(&f.project, Some("night".into())).expect("the site opens again");
    assert_eq!(coordinator::entry_in_use(&again), Some(0));
    let second = coordinator::next(&again).expect("a second entry");
    assert_eq!(
        (
            second.entry,
            second.connection.as_str(),
            second.model.as_str()
        ),
        (1, "bedrock", "")
    );
    coordinator::announce(&again, "claude", &second, "later", None);
    let third = coordinator::next(&again).expect("a third entry");
    // An effort with no model stays an effort.
    assert_eq!(
        (
            third.entry,
            third.host.as_str(),
            third.model.as_str(),
            third.effort.as_str()
        ),
        (2, "codex", "", "high")
    );
    assert_eq!(coordinator::dest_words(&third), "codex (high)");
    assert_eq!(
        coordinator::dest_words(&first),
        "claude (connection work, opus)"
    );
    f.file("shifts/night/runtime/.shift-session", "s2\n\n\n\ncodex\n");
    coordinator::announce(&again, "claude", &third, "later", None);
    assert_eq!(coordinator::next(&again), None, "nothing after the last");
    // The session answering forgets the stall, never the entry in use.
    coordinator::clear(&again);
    assert_eq!(coordinator::entry_in_use(&again), Some(2));
    // The owner takes the shift up again in a conversation of their own: the whole list is there.
    f.file("shifts/night/runtime/.shift-session", "s3\n\n\n\nclaude\n");
    assert_eq!(coordinator::entry_in_use(&again), None);
    assert_eq!(coordinator::next(&again).map(|d| d.entry), Some(0));
}

#[test]
fn an_entry_that_only_repeats_the_owners_host_is_the_selection_itself() {
    let f = Fixture::new("coord-same");
    let s = site(
        &f,
        r#"{"coordinator": {"fallback": [{"host": "claude"}, {"host": "codex"}]}}"#,
    );
    assert_eq!(
        coordinator::next(&s).map(|d| d.host),
        Some("codex".to_owned())
    );
    let none = Fixture::new("coord-none");
    let s = site(&none, r#"{"coordinator": {"fallback": []}}"#);
    assert_eq!(coordinator::next(&s), None);
    assert_eq!(
        moved(launch_failed(
            &s,
            &output(&none, "Please run /login\n", true, 0, Some(0), 900)
        )),
        None,
        "with no destination the selection stays"
    );
}

#[test]
fn a_terminal_error_moves_at_once_with_or_without_token_figures() {
    for (name, tokens) in [("coord-terminal", Some(0)), ("coord-terminal-nofig", None)] {
        let f = Fixture::new(name);
        let s = site(&f, &with_fallback(""));
        let out = output(
            &f,
            "API Error: 401 authentication_error: Invalid API key\n",
            true,
            4,
            tokens,
            90_000,
        );
        let (dest, why) = moved(launch_failed(&s, &out)).expect("it moves");
        assert_eq!((dest.entry, why), (0, "terminal"), "{name}");
    }
}

/// Every launch writes to the one file, so an error the owner put right hours ago is still in it.
#[test]
fn a_failed_launch_is_judged_by_its_own_words_alone() {
    let f = Fixture::new("coord-old-words");
    let s = site(&f, &with_fallback(""));
    let old = "API Error: 401 authentication_error: Invalid API key\n";
    let out = output(&f, old, true, 0, None, 900);
    let from = std::fs::metadata(&out).expect("the output").len();
    assert_eq!(moved(coordinator::launch_failed(&s, &out, from)), None);
    let both = format!(
        "{}model not found\n",
        crate::support::read_record(&out).expect("it reads")
    );
    crate::support::write_record(&out, both).expect("the second launch's words");
    assert_eq!(moved(coordinator::launch_failed(&s, &out, from)), None);
    assert!(moved(coordinator::launch_failed(&s, &out, 0)).is_some());
}

#[test]
fn two_sterile_launches_move_it_and_a_productive_one_starts_the_count_again() {
    let f = Fixture::new("coord-sterile");
    let s = site(&f, &with_fallback(""));
    let sterile = |f: &Fixture| output(f, "", true, 0, Some(0), 1_200);
    assert_eq!(moved(launch_failed(&s, &sterile(&f))), None);
    // One sterile, then one that did work: nothing moves, and the count starts over.
    assert_eq!(
        moved(launch_failed(
            &s,
            &output(&f, "", true, 6, Some(5_000), 240_000)
        )),
        None
    );
    assert_eq!(moved(launch_failed(&s, &sterile(&f))), None);
    let (dest, why) = moved(launch_failed(&s, &sterile(&f))).expect("the second in a row moves it");
    assert_eq!((dest.entry, why), (0, "sterile"));

    // The destination it left is left alone for the cooldown, and the log says until when.
    let cooled = coordinator::cooled(&s);
    assert_eq!(cooled.len(), 1);
    assert_eq!(cooled[0].0, "owner:claude");
    let now = nightshift_application::system::clock::epoch_now();
    assert!(
        (now + 29 * 60..=now + 30 * 60).contains(&cooled[0].1),
        "{}",
        cooled[0].1
    );
    coordinator::announce(&s, "claude", &dest, why, Some(cooled[0].1));
    let log = crate::support::read_record(
        f.project
            .join(".nightshift/shifts/night/runtime/shift-log.md"),
    )
    .unwrap_or_default();
    assert!(log.contains("moved the coordinator from claude to claude (connection work, opus) — its launches kept failing at once, having done nothing — claude is left alone for 30 minutes"), "{log}");
}

#[test]
fn a_launch_with_no_token_figure_never_counts_as_sterile() {
    let f = Fixture::new("coord-unknown");
    let s = site(&f, &with_fallback(""));
    for _ in 0..6 {
        assert_eq!(
            moved(launch_failed(&s, &output(&f, "", true, 0, None, 800))),
            None
        );
    }
    // Nor does one that printed no result at all.
    f.file(
        "shifts/night/runtime/worker-output.log",
        "something went wrong\n",
    );
    let plain = f
        .project
        .join(".nightshift/shifts/night/runtime/worker-output.log");
    for _ in 0..6 {
        assert_eq!(moved(launch_failed(&s, &plain)), None);
    }
}

#[test]
fn the_owner_sets_the_count_or_turns_moving_for_failures_off() {
    let one = Fixture::new("coord-one");
    let s = site(
        &one,
        &with_fallback(", \"fallbackAfter\": 1, \"cooldownMinutes\": 5"),
    );
    assert_eq!(
        (
            coordinator::fallback_after(&s),
            coordinator::cooldown_minutes(&s)
        ),
        (1, 5)
    );
    let (dest, why) = moved(launch_failed(&s, &output(&one, "", true, 0, Some(0), 500)))
        .expect("the first moves it");
    assert_eq!((dest.entry, why), (0, "sterile"));

    let off = Fixture::new("coord-off");
    let s = site(&off, &with_fallback(", \"fallbackAfter\": 0"));
    for _ in 0..5 {
        assert_eq!(
            moved(launch_failed(&s, &output(&off, "", true, 0, Some(0), 500))),
            None
        );
    }
    assert_eq!(
        moved(launch_failed(
            &s,
            &output(&off, "Credit balance is too low\n", true, 0, Some(0), 500)
        )),
        None,
        "not even a terminal error"
    );
}

fn lost_network(f: &Fixture) -> std::path::PathBuf {
    output(
        f,
        "API Error: Can't reach the API server — check your internet or DNS (ENOTFOUND)\n",
        true,
        0,
        Some(0),
        800,
    )
}

fn empty_record(f: &Fixture) -> std::path::PathBuf {
    let record = f.project.join("conversation.jsonl");
    crate::support::write_record(&record, "").expect("the record is written");
    record
}

#[test]
fn network_failures_never_move_the_coordinator() {
    let f = Fixture::new("coord-network");
    let s = site(&f, &with_fallback(", \"fallbackAfter\": 2"));
    let record = empty_record(&f);
    for _ in 0..6 {
        let out = lost_network(&f);
        assert_eq!(moved(launch_failed(&s, &out)), None);
        assert_eq!(
            moved(coordinator::refuse(&s, &record, &out, 0)),
            None,
            "a lost connection is not a refused revival"
        );
    }
    // DNS, no connection, and a terminal-looking report of the same failure stay here too.
    for words in [
        "no connection\n",
        "network unreachable\n",
        "Could not resolve host: api.example\n",
    ] {
        let out = output(&f, words, true, 0, Some(0), 500);
        assert_eq!(moved(launch_failed(&s, &out)), None, "{words}");
        assert_eq!(
            moved(coordinator::refuse(&s, &record, &out, 0)),
            None,
            "{words}"
        );
    }
}

#[test]
fn two_other_failures_move_it_and_a_set_count_is_followed() {
    let two = Fixture::new("coord-two");
    let s = site(&two, &with_fallback(", \"fallbackAfter\": 2"));
    let sterile = output(&two, "", true, 0, Some(0), 500);
    assert_eq!(moved(launch_failed(&s, &sterile)), None);
    let (dest, why) = moved(launch_failed(&s, &sterile)).expect("the second moves it");
    assert_eq!((dest.entry, why), (0, "sterile"));

    let refused = Fixture::new("coord-refused");
    let s = site(&refused, &with_fallback(""));
    let record = empty_record(&refused);
    let out = output(&refused, "model not found\n", true, 0, Some(0), 500);
    assert_eq!(moved(coordinator::refuse(&s, &record, &out, 0)), None);
    let (dest, why) =
        moved(coordinator::refuse(&s, &record, &out, 0)).expect("the second refusal moves it");
    assert_eq!((dest.entry, why), (0, "refused"));

    let one = Fixture::new("coord-set-one");
    let s = site(&one, &with_fallback(", \"fallbackAfter\": 1"));
    let (dest, why) = moved(launch_failed(&s, &output(&one, "", true, 0, Some(0), 500)))
        .expect("a count of 1 moves on the first");
    assert_eq!((dest.entry, why), (0, "sterile"));
}

#[test]
fn a_network_failure_between_two_others_does_not_reset_the_count() {
    let f = Fixture::new("coord-network-between");
    let s = site(&f, &with_fallback(", \"fallbackAfter\": 2"));
    let sterile = || output(&f, "model not found\n", true, 0, Some(0), 500);
    assert_eq!(moved(launch_failed(&s, &sterile())), None);
    assert_eq!(moved(launch_failed(&s, &lost_network(&f))), None);
    let (dest, why) =
        moved(launch_failed(&s, &sterile())).expect("the network failure left the count");
    assert_eq!((dest.entry, why), (0, "sterile"));

    let refused = Fixture::new("coord-refuse-between");
    let s = site(&refused, &with_fallback(""));
    let record = empty_record(&refused);
    let other = || output(&refused, "model not found\n", true, 0, Some(0), 500);
    assert_eq!(moved(coordinator::refuse(&s, &record, &other(), 0)), None);
    let lost = lost_network(&refused);
    assert_eq!(moved(coordinator::refuse(&s, &record, &lost, 0)), None);
    let (dest, why) = moved(coordinator::refuse(&s, &record, &other(), 0))
        .expect("the network failure left the refusal count");
    assert_eq!((dest.entry, why), (0, "refused"));
}

#[test]
fn a_warning_about_a_connection_does_not_hide_the_error_that_ended_the_launch() {
    let f = Fixture::new("coord-warning");
    let s = site(&f, &with_fallback(""));
    let words = "MCP server failed to connect: connection refused\nCredit balance is too low\n";
    let out = output(&f, words, true, 0, Some(0), 500);
    let said = crate::support::read_record(&out).expect("it reads");
    let (dest, why) = moved(launch_failed(&s, &out)).unwrap_or_else(|| panic!("it moves: {said}"));
    assert_eq!((dest.entry, why), (0, "terminal"));
}

#[test]
fn refused_revivals_follow_the_count_the_owner_set() {
    for (count, moves_on) in [(1, Some(1)), (3, Some(3)), (0, None)] {
        let f = Fixture::new(&format!("coord-refused-{count}"));
        let s = site(&f, &with_fallback(&format!(", \"fallbackAfter\": {count}")));
        let record = empty_record(&f);
        let out = output(&f, "model not found\n", true, 0, Some(0), 500);
        let moved_at = (1..=5).find(|_| moved(coordinator::refuse(&s, &record, &out, 0)).is_some());
        assert_eq!(moved_at, moves_on, "a count of {count}");
    }
}

#[test]
fn an_answer_the_api_gave_still_counts() {
    let f = Fixture::new("coord-api-answer");
    let s = site(&f, &with_fallback(", \"fallbackAfter\": 1"));
    for words in [
        "API Error: 500 Internal Server Error\n",
        "overloaded_error\n",
    ] {
        let site_one = Fixture::new(&format!("coord-api-{}", words.len()));
        let s = site(&site_one, &with_fallback(", \"fallbackAfter\": 1"));
        let (dest, why) = moved(launch_failed(
            &s,
            &output(&site_one, words, true, 0, Some(0), 500),
        ))
        .unwrap_or_else(|| panic!("{words} still counts"));
        assert_eq!((dest.entry, why), (0, "sterile"), "{words}");
    }
    let (dest, why) = moved(launch_failed(
        &s,
        &output(
            &f,
            "API Error: 401 authentication_error: Invalid API key\n",
            true,
            4,
            Some(0),
            90_000,
        ),
    ))
    .expect("authentication still moves at once");
    assert_eq!((dest.entry, why), (0, "terminal"));
}

#[test]
fn a_destination_that_kept_failing_is_passed_over_until_its_time_comes() {
    let f = Fixture::new("coord-cooled");
    let s = site(&f, &with_fallback(", \"fallbackAfter\": 1"));
    // The owner's selection fails: on to the first entry, which then fails too.
    let (first, why) =
        moved(launch_failed(&s, &output(&f, "", true, 0, Some(0), 500))).expect("it moves");
    coordinator::announce(&s, "claude", &first, why, None);
    let (second, why) =
        moved(launch_failed(&s, &output(&f, "", true, 0, Some(0), 500))).expect("it moves again");
    assert_eq!(second.entry, 1);
    coordinator::announce(&s, "claude", &second, why, None);
    let keys: Vec<String> = coordinator::cooled(&s)
        .into_iter()
        .map(|(key, _)| key)
        .collect();
    assert_eq!(keys, ["owner:claude", "entry:0"]);
    // A healthy connection on the same host is still a destination.
    assert_eq!(coordinator::next(&s).map(|d| d.entry), Some(2));
}

#[test]
fn a_fresh_session_starts_from_the_runs_records_and_nothing_of_the_conversation() {
    let f = Fixture::new("coord-brief");
    let s = site(&f, &with_fallback(""));
    f.file(
        "shifts/night/runtime/.shift-session",
        "s1\n/Users/someone/.claude/projects/x/s1.jsonl\n\n\nclaude\n",
    );
    // The paths in it as the fixtures spell them: Windows writes them with backslashes.
    let short = crate::support::spelled(&nightshift_application::shift::handoff::brief(&s));
    assert!(short.starts_with(nightshift_application::shift::handoff::OPENS));
    assert!(
        short.contains("- Shift: night of the project at"),
        "{short}"
    );
    assert!(
        short.contains(
            "- Item in hand: 2. Open two. Its receipt, with the progress so far and what is left:"
        ),
        "{short}"
    );
    assert!(short.contains("02-open-two-bb22.md"), "{short}");
    assert!(short.contains("shifts/night/contract.md"), "{short}");
    // Not the session, not its transcript, not a word of what was said.
    for private in ["s1.jsonl", "/Users/someone", "session s1", "--resume"] {
        assert!(!short.contains(private), "{private} in {short}");
    }
    // However long the earlier conversation was, the handoff is the same.
    f.file(
        "shifts/night/receipts/01-done-one-aa11.md",
        &"A finished receipt, long.\n".repeat(5_000),
    );
    f.file(
        "shifts/night/runtime/shift-log.md",
        &"a line of the log\n".repeat(50_000),
    );
    assert_eq!(
        crate::support::spelled(&nightshift_application::shift::handoff::brief(&s)),
        short
    );
    assert!(short.len() < 2_500, "{}", short.len());
    // The next item is named once the one in hand is ticked.
    f.file(
        "shifts/night/punch-list.md",
        &PUNCH.replace("- [ ] **2.", "- [x] **2."),
    );
    assert!(nightshift_application::shift::handoff::brief(&s)
        .contains("- Item in hand: 3. Open three."));
}

#[test]
fn a_fresh_session_leaves_the_item_a_builder_works_to_it() {
    let f = Fixture::new("coord-brief-agents");
    let s = site(&f, &with_fallback(""));
    let mut builder = crate::support::agent_at_work(&f);
    let brief = nightshift_application::shift::handoff::brief(&s);
    assert!(brief.contains("- Item in hand: 3. Open three."), "{brief}");
    assert!(
        brief.contains("- At work already: the Builder of item bb22."),
        "{brief}"
    );
    builder.kill().expect("it stops");
    builder.wait().expect("it is reaped");
    let brief = nightshift_application::shift::handoff::brief(&s);
    assert!(brief.contains("- Item in hand: 2. Open two."), "{brief}");
    assert!(
        brief.contains("- No longer at work, with the item still open: the Builder of item bb22."),
        "{brief}"
    );
}

fn recall(f: &Fixture, find: &str) -> String {
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .args(["recall", "--project"])
        .arg(&f.project)
        .args(["--shift", "night", "--find", find])
        .current_dir(&f.project)
        .env("HOME", &f.project)
        .env_remove("XDG_DATA_HOME")
        .env_remove("NIGHTSHIFT_SHIFT");
    let (out, err, code) = crate::support::execute(command, None);
    assert_eq!(code, 0, "{out}{err}");
    out
}

#[test]
fn one_excerpt_of_the_runs_own_earlier_session_is_read_only_when_asked_for() {
    let f = Fixture::new("coord-recall");
    let s = site(&f, &with_fallback(""));
    // No earlier session on this computer: said plainly, and no error.
    assert!(recall(&f, "redis").starts_with("unavailable:"));

    // This run's session, long, and another run's session that says the same words.
    let said = |text: &str| {
        format!(
            "{}\n",
            serde_json::json!({ "type": "assistant", "message": { "content": [{ "type": "text", "text": text }] } })
        )
    };
    let filler = said(&"nothing to do with it. ".repeat(40)).repeat(400);
    let ours = f.project.join("ours.jsonl");
    crate::support::write_record(
        &ours,
        format!(
            "{filler}{}{filler}",
            said(&format!(
                "{} We chose Redis for the queue because the owner asked for it. {}",
                "before ".repeat(200),
                "after ".repeat(200)
            ))
        ),
    )
    .expect("a transcript");
    let theirs = f.project.join("theirs.jsonl");
    crate::support::write_record(
        &theirs,
        said("In another run entirely: Redis was rejected, use the SECRET-OTHER-RUN store."),
    )
    .expect("a transcript");
    let sessions = f.project.join(".local/share/nightshift/sessions");
    std::fs::create_dir_all(&sessions).expect("the folder");
    crate::support::write_record(sessions.join("s1"), ours.display().to_string())
        .expect("where ours is");
    crate::support::write_record(sessions.join("other"), theirs.display().to_string())
        .expect("where theirs is");

    let before = crate::support::tree(&f.project.join(".nightshift"), &f.project);
    let found = recall(&f, "redis");
    assert!(found.starts_with("excerpt 1: "), "{found}");
    assert!(
        found.contains("We chose Redis for the queue because the owner asked for it."),
        "{found}"
    );
    assert!(
        !found.contains("SECRET-OTHER-RUN"),
        "another run's session is never read: {found}"
    );
    assert!(
        found.chars().count() < 800,
        "an excerpt, not the conversation: {}",
        found.chars().count()
    );
    assert!(recall(&f, "kafka").starts_with("nothing found:"));
    // Asking wrote nothing into the run's records, and the handoff is as it was.
    assert_eq!(
        crate::support::tree(&f.project.join(".nightshift"), &f.project),
        before
    );
    let brief = nightshift_application::shift::handoff::brief(&s);
    assert!(
        !brief.contains("Redis") && !brief.contains("ours.jsonl"),
        "{brief}"
    );
}
