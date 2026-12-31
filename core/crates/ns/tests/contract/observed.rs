//! The commands a host reports, end to end: the post-tool hook records each shell command once,
//! for the item in hand, with nothing secret and no output; the receipt's foot shows them grouped;
//! and a command's output is read from the session it ran in, or is unavailable.

use std::path::Path;
use std::process::Command;
use std::time::{Duration, SystemTime};

use nightshift_application::project::site::Site;
use nightshift_domain::shift_choices::gate_runs;

use crate::support::{execute, set_modified, Fixture};

const PUNCH: &str = "# Punch List — night\n\n## Items\n\n- [x] **1. Done one.** <!-- id: aa11 -->\n- [ ] **2. Open two.** <!-- id: bb22 -->\n";
const LABEL: &str = "2. Open two.";
const TWO_FAIL: &str = "test a::one ... FAILED\\ntest a::two ... FAILED\\n\\ntest result: FAILED. 1 passed; 2 failed; 0 ignored\\n";
const OTHER_TWO_FAIL: &str = "test a::two ... FAILED\\ntest c::new ... FAILED\\n\\ntest result: FAILED. 1 passed; 2 failed; 0 ignored\\n";
const ALL_PASS: &str = "test a::one ... ok\\n\\ntest result: ok. 3 passed; 0 failed; 0 ignored\\n";

/// A key-shaped value the log must leave out, made at run time: written out, it reads as a real
/// key to a scan.
fn made_up_key() -> String {
    format!("sk-{}", "abcdefghijklmnopqrstuvwxyz012345")
}

fn armed(f: &Fixture) {
    f.file("state-version", "5\n");
    f.file("shifts/night/punch-list.md", PUNCH);
    f.file("shifts/night/runtime/.shift-armed", "");
    f.file("shifts/night/runtime/.shift-session", "s1\n\n\n\nclaude\n");
    f.file(
        "shifts/night/runtime/usage/marks.tsv",
        "1700000000\t\t\tarm\t\n1700000060\t1. Done one.\t\ttick\t\n",
    );
}

fn pulse(f: &Fixture, payload: &str) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .args(["hook", "claude", "pulse"])
        .current_dir(&f.project)
        .env("HOME", &f.project)
        .env("XDG_CONFIG_HOME", f.project.join(".config"))
        .env("CLAUDE_PROJECT_DIR", &f.project)
        .env(
            "NIGHTSHIFT_PLUGIN_ROOT",
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift"),
        )
        .env_remove("NIGHTSHIFT_SHIFT")
        .env_remove("NIGHTSHIFT_REVIVAL")
        .env_remove("CODEX_PROJECT_DIR")
        .env_remove("CURSOR_PROJECT_DIR");
    let (out, err, code) = execute(command, Some(payload.as_bytes()));
    assert_eq!(code, 0, "{out}{err}");
}

fn failed(session: &str, call: &str, command: &str, cwd: &Path, output: &str) -> String {
    format!(
        r#"{{"session_id":"{session}","hook_event_name":"PostToolUseFailure","tool_name":"Bash","tool_input":{{"command":"{command}"}},"cwd":"{}","tool_use_id":"{call}","error":"Exit code 101\n{output}","is_interrupt":false}}"#,
        crate::support::json_path(cwd)
    )
}

fn passed(
    session: &str,
    call: &str,
    tool: &str,
    command: &str,
    cwd: &Path,
    output: &str,
) -> String {
    format!(
        r#"{{"session_id":"{session}","hook_event_name":"PostToolUse","tool_name":"{tool}","tool_input":{{"command":"{command}"}},"cwd":"{}","tool_use_id":"{call}","tool_response":{{"stdout":"{output}","stderr":"","interrupted":false}}}}"#,
        crate::support::json_path(cwd)
    )
}

fn events(f: &Fixture) -> String {
    let dir = f.project.join(".nightshift/shifts/night/runtime/events");
    let mut text = String::new();
    for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        text.push_str(&crate::support::read_record(entry.path()).expect("a stream reads"));
    }
    text
}

fn commands(f: &Fixture) -> Vec<serde_json::Value> {
    events(f)
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter(|e| e["kind"] == "command")
        .collect()
}

/// Seven attempts of a suite and its narrower rerun, as a host reports them: repeated failures, a
/// different failing test under the same counts, a passing subset, a final pass. Then the last
/// event again, another conversation's command, and a tool that runs no command.
/// The owner's rules that ask for a page of what ran.
const LISTED: &str = "{\"receipts\": {\"evidence\": {\"commands\": \"on\"}}}\n";

fn worked(name: &str) -> Fixture {
    let f = Fixture::new(name);
    armed(&f);
    let core = f.project.join("core");
    std::fs::create_dir_all(&core).expect("a folder");
    pulse(
        &f,
        &failed(
            "s1",
            "t1",
            "API_TOKEN=hunter2secret cargo test",
            &core,
            TWO_FAIL,
        ),
    );
    pulse(
        &f,
        &failed(
            "s1",
            "t2",
            "API_TOKEN=hunter2secret cargo test",
            &core,
            TWO_FAIL,
        ),
    );
    pulse(
        &f,
        &failed(
            "s1",
            "t3",
            "API_TOKEN=hunter2secret cargo test",
            &core,
            OTHER_TWO_FAIL,
        ),
    );
    pulse(
        &f,
        &passed("s1", "t4", "Bash", "cargo test a::one", &core, ALL_PASS),
    );
    pulse(
        &f,
        &failed(
            "s1",
            "t5",
            "API_TOKEN=hunter2secret cargo test",
            &core,
            &format!("the key is {}\\nerror: linking failed", made_up_key()),
        ),
    );
    pulse(
        &f,
        &failed(
            "s1",
            "t6",
            "API_TOKEN=hunter2secret cargo test",
            &core,
            OTHER_TWO_FAIL,
        ),
    );
    pulse(
        &f,
        &passed(
            "s1",
            "t7",
            "Bash",
            "API_TOKEN=hunter2secret cargo test",
            &core,
            ALL_PASS,
        ),
    );
    // The same event again, another conversation's command, and a tool that runs no command.
    pulse(
        &f,
        &passed(
            "s1",
            "t7",
            "Bash",
            "API_TOKEN=hunter2secret cargo test",
            &core,
            ALL_PASS,
        ),
    );
    pulse(
        &f,
        &passed("s2", "t8", "Bash", "rm -rf build", &core, "done"),
    );
    pulse(
        &f,
        &passed("s1", "t9", "Edit", "not a command", &core, "edited"),
    );

    f
}

#[test]
fn each_command_is_recorded_once_for_its_item_with_nothing_secret() {
    let f = worked("observed");
    let seen = commands(&f);
    assert_eq!(seen.len(), 7, "{seen:#?}");
    assert!(seen
        .iter()
        .all(|e| e["item"] == LABEL && e["worker"] == "s1"));
    assert_eq!(seen[0]["data"]["shown"], "API_TOKEN=… cargo test");
    assert_eq!(seen[0]["data"]["scope"], "core");
    assert_eq!(
        (&seen[0]["data"]["outcome"], &seen[0]["data"]["exit"]),
        (&"failed".into(), &101.into())
    );
    assert_eq!(seen[3]["data"]["outcome"], "passed");
    let text = events(&f);
    for secret in ["hunter2secret", &made_up_key(), "test a::one ... FAILED"] {
        assert!(!text.contains(secret), "the event log holds {secret}");
    }
}

/// The receipt a command writes names the checks and runs none of them. One that the same command
/// starts beside it is recorded as run.
#[test]
fn a_check_the_receipt_names_is_not_recorded_as_run() {
    const PLAIN: &str = "npm test";
    const QUOTED: &str = r#"npm run e2e -- "log in""#;
    const WORD: &str = "pytest";
    let gates = format!("## Gates\n\n- `{PLAIN}`\n- `{QUOTED}`\n- `{WORD}`\n\n## Items");
    let receipt = format!("# Two\n\nNo check ran: `{PLAIN}` and `{QUOTED}` wait.\n{WORD} is red.");
    for (at, (tool, command, ran)) in [
        (
            "Bash",
            format!(
                "git commit -m 'feat: two' && cat > 02.md <<'EOF' && ns tick 2\n{receipt}\nEOF"
            ),
            &[][..],
        ),
        (
            "PowerShell",
            format!(
                "git add a; if ($?) {{ @'\r\n{receipt}\r\n'@ | Set-Content 02.md; ns tick 2 }}"
            ),
            &[],
        ),
        (
            "PowerShell",
            format!("$receipt = @\"\n{receipt}\n\"@\nSet-Content 02.md $receipt"),
            &[],
        ),
        (
            "Bash",
            format!("cd app\n{QUOTED} && cat > 02.md <<'EOF' && ns tick 2\n{receipt}\nEOF"),
            &[QUOTED],
        ),
        (
            "Bash",
            format!("cat > 02.md <<'EOF'\n{receipt}\nEOF\nbash -c '{QUOTED}' && {WORD} -q"),
            &[QUOTED, WORD],
        ),
        (
            "Bash",
            format!("cd app\nbash <<'EOF'\n{PLAIN}\nEOF"),
            &[PLAIN],
        ),
        (
            "Bash",
            format!("python3 - <<'EOF'\nopen('02.md','w').write('''{receipt}''')\nEOF"),
            &[],
        ),
        (
            "Bash",
            format!("python3 -c \"open('02.md','w').write('{PLAIN}')\""),
            &[],
        ),
        (
            "PowerShell",
            format!("cd app\n@'\n{receipt}\n'@ | Set-Content 02.md\n{PLAIN}"),
            &[PLAIN],
        ),
        ("PowerShell", format!("git show 'HEAD@'\n{PLAIN}"), &[PLAIN]),
    ]
    .into_iter()
    .enumerate()
    {
        let f = Fixture::new(&format!("observed-check-{at}"));
        armed(&f);
        f.file(
            "shifts/night/punch-list.md",
            &PUNCH.replace("## Items", &gates),
        );
        let typed = serde_json::Value::from(command.as_str()).to_string();
        pulse(
            &f,
            &passed(
                "s1",
                "t1",
                tool,
                &typed[1..typed.len() - 1],
                &f.project,
                "ok",
            ),
        );
        let site = Site::open(&f.project, Some("night".into())).expect("the site opens");
        let seen = nightshift_application::shift::events::read(&site).events;
        let listed = [PLAIN, QUOTED, WORD].map(str::to_owned);
        let said: Vec<String> = gate_runs(&seen, &listed)
            .into_iter()
            .map(|r| r.gate)
            .collect();
        assert_eq!(commands(&f).len(), 1, "{command}");
        assert_eq!(said, ran, "{command}");
    }
}

/// One command that commits, writes the receipt, ticks the item and reads the next one is that
/// item's: the page beside its receipt lists it, whether another item follows or none. What runs
/// after it is the next item's.
#[test]
fn the_command_that_closes_an_item_stands_under_that_item() {
    let close = "git commit -m 'feat: open two' && ns tick 2 && ns punch-list next";
    let next = "- [ ] **3. Open three.** <!-- id: cc33 -->\n";
    for (name, following, then) in [
        ("observed-close", next, "3. Open three."),
        ("observed-close-last", "", ""),
    ] {
        let f = Fixture::new(name);
        armed(&f);
        f.file("rules.json", LISTED);
        let list = format!("{PUNCH}{following}");
        f.file("shifts/night/punch-list.md", &list);
        let run = |call: &str, command: &str| {
            pulse(&f, &passed("s1", call, "Bash", command, &f.project, "ok"));
        };
        run("t1", "cargo test");

        let site = Site::open(&f.project, Some("night".into())).expect("the site opens");
        let receipt = nightshift_application::receipt::receipts::path(&site, LABEL, None);
        std::fs::create_dir_all(receipt.parent().expect("a folder")).expect("the receipts folder");
        let body = format!("# {LABEL}\n\nDone.\n\n<!-- item: {LABEL} -->\n");
        crate::support::write_record(&receipt, body).expect("the receipt is written");
        f.file(
            "shifts/night/punch-list.md",
            &list.replace("- [ ] **2.", "- [x] **2."),
        );
        run("t2", close);
        run("t3", "git status");

        let items: Vec<_> = commands(&f)
            .iter()
            .map(|e| e["item"].as_str().unwrap_or_default().to_owned())
            .collect();
        assert_eq!(items, [LABEL, LABEL, then], "{name}");
        let page = receipt.with_extension("").join("commands.md");
        let drawn = crate::support::read_record(&page).expect("the page reads");
        assert!(drawn.contains("| `cargo test` |"), "{name}: {drawn}");
        assert!(drawn.contains("| `git commit -m "), "{name}: {drawn}");
        assert!(!drawn.contains("git status"), "{name}: {drawn}");
    }
}

/// A worker takes up another open item by writing its receipt. The command that does so is that
/// item's, and the item left open keeps only what ran for it.
#[test]
fn the_command_that_takes_up_another_open_item_stands_under_that_one() {
    let f = Fixture::new("observed-switch");
    armed(&f);
    f.file(
        "shifts/night/punch-list.md",
        &format!("{PUNCH}- [ ] **3. Open three.** <!-- id: cc33 -->\n"),
    );
    let run = |call: &str, command: &str| {
        pulse(&f, &passed("s1", call, "Bash", command, &f.project, "ok"));
    };
    run("t1", "cargo test");

    let site = Site::open(&f.project, Some("night".into())).expect("the site opens");
    let receipt = nightshift_application::receipt::receipts::path(&site, "3. Open three.", None);
    std::fs::create_dir_all(receipt.parent().expect("a folder")).expect("the receipts folder");
    crate::support::write_record(&receipt, "# 3. Open three.\n\nStarted.\n")
        .expect("the receipt is written");
    // Plainly after the item in hand began, whatever the file system's clock can tell apart.
    set_modified(&receipt, SystemTime::now() + Duration::from_secs(1));
    run("t2", "cp draft.md receipt.md");
    run("t3", "cargo build");

    let items: Vec<_> = commands(&f)
        .iter()
        .map(|e| e["item"].as_str().unwrap_or_default().to_owned())
        .collect();
    assert_eq!(items, [LABEL, "3. Open three.", "3. Open three."]);
}

#[test]
fn the_page_beside_a_receipt_reads_the_attempts_and_flags_a_contradicted_claim() {
    let f = worked("observed-receipt");
    f.file("rules.json", LISTED);
    let site = Site::open(&f.project, Some("night".into())).expect("the site opens");
    let receipt = nightshift_application::receipt::receipts::path(&site, LABEL, None);
    std::fs::create_dir_all(receipt.parent().expect("a folder")).expect("the receipts folder");
    let body = format!("# {LABEL}\n\n## Verification\n\n- `cargo test a::one` passes.\n- `API_TOKEN=… cargo test` failed on the last run.\n\n<!-- item: {LABEL} -->\n");
    crate::support::write_record(&receipt, &body).expect("the receipt is written");
    let written = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_120);
    set_modified(&receipt, written);
    nightshift_application::host::observed::redraw(&site, &receipt, LABEL).expect("it is drawn");
    let modified = std::fs::metadata(&receipt).and_then(|m| m.modified());
    assert_eq!(
        modified.expect("its time"),
        written,
        "the time still says when somebody wrote in it"
    );
    let linked = crate::support::read_record(&receipt).expect("it reads");
    let page = receipt.with_extension("").join("commands.md");
    let folder = receipt.file_stem().expect("a name").to_string_lossy();
    assert_eq!(
        linked,
        body.replace(
            "<!-- item:",
            &format!("<!-- commands -->\n**What ran:** [commands.md](./{folder}/commands.md)\n<!-- /commands -->\n\n<!-- item:"),
        ),
        "the receipt holds the link and nothing of the list"
    );
    let drawn = crate::support::read_record(&page).expect("the page reads");
    // The suite leads with how it stands and its attempts; the narrower rerun is its own line and
    // clears nothing.
    assert!(drawn.contains("| `API_TOKEN=… cargo test` | core | passed after 5 failed attempts | 6 | test result: ok. 3 passed; 0 failed; 0 ignored |"), "{drawn}");
    assert!(
        drawn.contains("| `cargo test a::one` | core | passed | 1 |"),
        "{drawn}"
    );
    // Equal counts, different tests: the change is named, never assumed away.
    assert!(
        drawn.contains("appeared: `c::new`; cleared: `a::one`; still failing: `a::two`"),
        "{drawn}"
    );
    // An attempt with no whole report says only what is known.
    assert!(
        drawn.contains("failed (exit 101): error: linking failed\n"),
        "{drawn}"
    );
    // The receipt says the suite failed on its last run; it was last observed passing.
    assert!(drawn.contains("`API_TOKEN=… cargo test` was last observed as passed, and the receipt says: `API_TOKEN=… cargo test` failed on the last run."), "{drawn}");
    for secret in ["hunter2secret", "sk-abcdefghijklmnopqrstuvwxyz012345"] {
        assert!(!drawn.contains(secret), "the page holds {secret}");
    }
    nightshift_application::host::observed::redraw(&site, &receipt, LABEL)
        .expect("it is drawn again");
    assert_eq!(
        (
            crate::support::read_record(&receipt).expect("it reads"),
            crate::support::read_record(&page).expect("the page reads")
        ),
        (linked, drawn),
        "drawing again changes nothing"
    );
}

#[test]
fn a_receipt_lists_nothing_that_ran_unless_the_owner_asks() {
    let f = worked("observed-off");
    let site = Site::open(&f.project, Some("night".into())).expect("the site opens");
    let receipt = nightshift_application::receipt::receipts::path(&site, LABEL, None);
    std::fs::create_dir_all(receipt.parent().expect("a folder")).expect("the receipts folder");
    let body = format!("# {LABEL}\n\nDone.\n\n<!-- item: {LABEL} -->\n");
    // The list an earlier version wrote into the receipt goes with the next stretch of work.
    let list = "<!-- commands -->\n## What ran\n\n| Command | Stands |\n| --- | --- |\n| `make` | passed |\n<!-- /commands -->\n\n<!-- item:";
    crate::support::write_record(&receipt, body.replace("<!-- item:", list))
        .expect("the receipt is written");
    nightshift_application::host::observed::redraw(&site, &receipt, LABEL).expect("it is drawn");
    assert_eq!(
        crate::support::read_record(&receipt).expect("it reads"),
        body
    );
    assert!(!receipt.with_extension("").exists(), "no page is written");
    assert_eq!(commands(&f).len(), 7, "the record of what ran stays");
}

#[test]
fn a_host_that_reports_no_commands_leaves_the_receipt_as_it_is() {
    let f = Fixture::new("observed-none");
    armed(&f);
    let site = Site::open(&f.project, Some("night".into())).expect("the site opens");
    let receipt = nightshift_application::receipt::receipts::path(&site, LABEL, None);
    std::fs::create_dir_all(receipt.parent().expect("a folder")).expect("the receipts folder");
    let body = format!(
        "# {LABEL}\n\n## Verification\n\n- `cargo test` passes.\n\n<!-- item: {LABEL} -->\n"
    );
    crate::support::write_record(&receipt, &body).expect("the receipt is written");
    nightshift_application::host::observed::redraw(&site, &receipt, LABEL)
        .expect("nothing to draw");
    // Nothing observed is no verdict: no section, and no claim is called into question.
    assert_eq!(
        crate::support::read_record(&receipt).expect("it reads"),
        body
    );
}

#[test]
fn output_is_read_from_the_session_in_portions_or_is_unavailable() {
    let f = Fixture::new("observed-output");
    let transcript = f.project.join("session.jsonl");
    let long = "x".repeat(5_000);
    crate::support::write_record(
        &transcript,
        format!(
            "{}\n{}\n{}\n",
            r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"other","content":"another call"}]}}"#,
            serde_json::json!({"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":[{"type":"text","text":format!("start {long} end")}]}]}}),
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"mentions t1 in passing"}]}}"#,
        ),
    )
    .expect("a transcript");
    let first = nightshift_application::host::observed::output(&transcript, "t1", 0, 100)
        .expect("the call is there");
    assert_eq!(
        (first.text.len(), first.total, first.offset),
        (100, 5_010, 0)
    );
    assert!(first.text.starts_with("start xxx"));
    let last = nightshift_application::host::observed::output(&transcript, "t1", 5_000, 100)
        .expect("the call is there");
    assert_eq!(last.text, "xxxxxx end");
    assert_eq!(
        nightshift_application::host::observed::output(&transcript, "t9", 0, 100),
        None,
        "a call the session does not hold"
    );
    assert_eq!(
        nightshift_application::host::observed::output(&f.project.join("gone.jsonl"), "t1", 0, 100),
        None,
        "a transcript that is gone"
    );
    assert_eq!(
        nightshift_application::host::observed::output(&transcript, "", 0, 100),
        None
    );
}

#[test]
fn an_agents_commands_stand_under_the_item_it_was_given() {
    let f = worked("observed-helper");
    f.file(
        "shifts/night/agents/builder-bb22/runtime/agent",
        "parent=night\nitem=bb22\n",
    );
    // The agent names the item in its own words; its whole run is that item all the same.
    f.file(
        "shifts/night/agents/builder-bb22/runtime/events/session-h1-laptop.jsonl",
        "{\"id\":\"command-h1\",\"at\":1700000001,\"kind\":\"command\",\"worker\":\"h1\",\"item\":\"1. Its own.\",\"reason\":\"npm test\",\"data\":{\"tool\":\"Shell\",\"shown\":\"npm test\",\"scope\":\"app\",\"outcome\":\"unknown\",\"result\":\"\",\"call\":\"h1\",\"bytes\":0}}\n",
    );
    let site = Site::open(&f.project, Some("night".into())).expect("the site opens");
    let seen = nightshift_application::host::observed::of_item(&site, LABEL);
    assert_eq!(seen.len(), 8);
    // The agent ran first, and a result its host did not report stays unknown.
    assert_eq!(
        (
            seen[0].shown.as_str(),
            seen[0].session.as_str(),
            seen[0].outcome
        ),
        (
            "npm test",
            "h1",
            nightshift_domain::observed::Outcome::Unknown
        )
    );
    assert_eq!(
        nightshift_application::host::observed::of_item(&site, "1. Done one.").len(),
        0
    );
}

#[test]
fn a_large_output_leaves_one_short_line_in_the_record() {
    let f = Fixture::new("observed-large");
    armed(&f);
    let noise = "line of build output\\n".repeat(100_000);
    pulse(
        &f,
        &passed(
            "s1",
            "big",
            "Bash",
            "make all",
            &f.project,
            &format!("{noise}built 412 targets"),
        ),
    );
    let seen = commands(&f);
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0]["data"]["result"], "built 412 targets");
    assert!(seen[0]["data"]["bytes"].as_u64().expect("a size") > 2_000_000);
    assert!(events(&f).len() < 1_000, "the record keeps no output");
}
