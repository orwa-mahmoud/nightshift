//! The pulse answers as the shell's does: the liveness pulse, the item-start, tick and progress
//! notices, the owner's messages, unanswered phone questions, a budget just spent, a standing
//! stop-work order, the usage reading on each host, and silence for a conversation that does not
//! own the shift.

use std::path::Path;

use nightshift_application::project::site::Site;
use regex::Regex;

use crate::support::{
    agent_at_work, compare_hook, native_hook, profile_of_missing_entries, Fixture, HookCall,
};

fn normal(t: &str) -> String {
    let t = Regex::new(r"[0-9]{4}-[0-9]{2}-[0-9]{2} [0-9:]{5,8}( \(UTC[+-][0-9:]+\))?")
        .expect("compiles")
        .replace_all(t, "<time>");
    let t = Regex::new(r"\b1[0-9]{9}\b")
        .expect("compiles")
        .replace_all(&t, "<epoch>");
    // A timeline drawn up to this second; its drawing is the receipts index contract's to check.
    let t = Regex::new(r"(?s)<svg .*</svg>")
        .expect("compiles")
        .replace_all(&t, "<svg/>");
    // A session measured up to now: two runs seconds apart record their own elapsed seconds, and
    // may fall either side of a minute.
    let t = Regex::new(r"(?m)^- <epoch> <epoch> [0-9]+ ")
        .expect("compiles")
        .replace_all(&t, "- <epoch> <epoch> <seconds> ");
    let t = Regex::new(r"[0-9]+h [0-9]+m")
        .expect("compiles")
        .replace_all(&t, "<duration>");
    Regex::new(r"ns-pulse\.[A-Za-z0-9.]+")
        .expect("compiles")
        .replace_all(&t, "ns-pulse")
        .into_owned()
}

fn claude(project: &Path) -> Vec<(String, String)> {
    vec![("CLAUDE_PROJECT_DIR".into(), project.display().to_string())]
}

fn codex(project: &Path) -> Vec<(String, String)> {
    vec![("CODEX_PROJECT_DIR".into(), project.display().to_string())]
}

const PUNCH: &str = "# Punch List — night\n\nUse one helper at a time.\n\n## Items\n\n- [x] **1. Done one.** <!-- id: aa11 -->\n- [ ] **2. Open two.** <!-- id: bb22 -->\n  - After items 1 and 3.\n  - Evidence: a screenshot\n- [ ] **3. Open three.** <!-- id: cc33 -->\n";

/// An armed run owned by conversation `s1`, whose ticked item is already marked, so each pulse
/// works from the same record whatever second it runs in.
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

fn payload(session: &str) -> String {
    format!(r#"{{"session_id":"{session}","tool_name":"Bash","tool_input":{{"command":"ls"}}}}"#)
}

#[test]
fn calls_made_at_the_same_moment_start_an_item_once() {
    let f = Fixture::new("pulse-at-once");
    armed(&f);
    let p = payload("s1");
    let pulse = || {
        let call = HookCall {
            host: "claude",
            hook: "pulse",
            payload: &p,
            env: &claude,
        };
        native_hook(&f, &call)
    };
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(pulse);
        }
    });
    let log = f
        .project
        .join(".nightshift/shifts/night/runtime/shift-log.md");
    let log = std::fs::read_to_string(log).expect("the shift log");
    assert_eq!(log.matches("item 2 started").count(), 1, "{log}");
}

#[test]
fn the_pulse_starts_and_ticks_items() {
    let env = claude;
    let p = payload("s1");
    compare_hook(
        "pulse-first",
        armed,
        &HookCall {
            host: "claude",
            hook: "pulse",
            payload: &p,
            env: &env,
        },
        &normal,
    );
    let seen = |f: &Fixture| {
        armed(f);
        f.file(
            "shifts/night/runtime/usage/previous-pulse",
            "active\t2. Open two.\nticked\t0\n",
        );
        f.file("shifts/night/runtime/usage/previous-ticked", "");
    };
    compare_hook(
        "pulse-ticked",
        seen,
        &HookCall {
            host: "claude",
            hook: "pulse",
            payload: &p,
            env: &env,
        },
        &normal,
    );
    let other = payload("s2");
    compare_hook(
        "pulse-not-owner",
        armed,
        &HookCall {
            host: "claude",
            hook: "pulse",
            payload: &other,
            env: &env,
        },
        &normal,
    );
}

#[test]
fn the_pulse_passes_on_messages_stops_and_questions() {
    let env = claude;
    let p = payload("s1");
    let messages = |f: &Fixture| {
        armed(f);
        f.file(
            "shifts/night/runtime/usage/previous-pulse",
            "active\t2. Open two.\nticked\t1\n",
        );
        f.file("shifts/night/runtime/messages.md", "# Messages\n\n## Owner · 2026-12-12 10:00:00 (UTC+04:00)\n\nPlease look at the login page.\n\n## Worker · 2026-12-12 10:01:00 (UTC+04:00)\n\nOn it.\n\n## Owner · 2026-12-12 10:05:00 (UTC+04:00)\n\nAnd the footer.\n");
    };
    compare_hook(
        "pulse-messages",
        messages,
        &HookCall {
            host: "claude",
            hook: "pulse",
            payload: &p,
            env: &env,
        },
        &normal,
    );
    let stopped = |f: &Fixture| {
        armed(f);
        f.file("shifts/night/STOP", "owner\n");
    };
    compare_hook(
        "pulse-stop",
        stopped,
        &HookCall {
            host: "claude",
            hook: "pulse",
            payload: &p,
            env: &env,
        },
        &normal,
    );
    let asked = |f: &Fixture| {
        armed(f);
        f.file(
            "rules.json",
            "{\"askOwner\":{\"enabled\":true,\"waitMinutes\":1}}\n",
        );
        f.file(
            "shifts/night/inbox/parking-lot.md",
            "# Parking lot\n\n---\n\n- Which colour? · waiting for owner\n",
        );
        f.file(
            "shifts/night/runtime/.ask-owner-seen",
            "1700000000\twaiting\tWhich colour?\n",
        );
    };
    compare_hook(
        "pulse-ask-owner",
        asked,
        &HookCall {
            host: "claude",
            hook: "pulse",
            payload: &p,
            env: &env,
        },
        &normal,
    );
}

#[test]
fn the_pulse_reports_a_budget_and_a_progress_update() {
    let env = claude;
    let p = payload("s1");
    let budget = |f: &Fixture| {
        armed(f);
        f.file("shifts/night/punch-list.md", "# Punch List — night\n\n## Items\n\n- [ ] **1. Open one.** <!-- id: aa11 -->\n  - Budget: soft 1s, hard 2h\n");
        f.file(
            "shifts/night/runtime/usage/previous-pulse",
            "active\t1. Open one.\nticked\t0\n",
        );
        f.file(
            "shifts/night/runtime/usage/marks.tsv",
            "1700000000\t\t\tarm\t\n",
        );
        f.file("shifts/night/runtime/usage/active", "1. Open one.\n");
    };
    compare_hook(
        "pulse-budget",
        budget,
        &HookCall {
            host: "claude",
            hook: "pulse",
            payload: &p,
            env: &env,
        },
        &normal,
    );
    let due = |f: &Fixture| {
        armed(f);
        f.file(
            "shifts/night/runtime/usage/previous-pulse",
            "active\t2. Open two.\nticked\t1\n",
        );
        f.file(
            "shifts/night/runtime/usage/marks.tsv",
            "1700000000\tarm\t\n",
        );
        f.file(
            "shifts/night/receipts/02-open-two-bb22.md",
            "# 2. Open two.\n\nApproach.\n",
        );
    };
    compare_hook(
        "pulse-progress-due",
        due,
        &HookCall {
            host: "claude",
            hook: "pulse",
            payload: &p,
            env: &env,
        },
        &normal,
    );
}

#[test]
fn the_pulse_reads_usage_on_each_host() {
    let transcript = |f: &Fixture| {
        armed(f);
        f.file(
            "t.jsonl",
            "{\"type\":\"user\"}\n{\"type\":\"assistant\",\"timestamp\":\"2026-12-12T10:01:00.000Z\",\"requestId\":\"r1\",\"message\":{\"model\":\"opus\",\"usage\":{\"input_tokens\":10,\"output_tokens\":2}}}\n",
        );
    };
    let env = claude;
    let p = r#"{"session_id":"s1","tool_name":"Bash","transcript_path":"<project>/.nightshift/t.jsonl"}"#;
    compare_hook(
        "pulse-claude-usage",
        transcript,
        &HookCall {
            host: "claude",
            hook: "pulse",
            payload: p,
            env: &env,
        },
        &normal,
    );
    let codex_site = |f: &Fixture| {
        armed(f);
        f.file("shifts/night/runtime/.shift-session", "s1\n\n\n\ncodex\n");
    };
    let p = payload("s1");
    let x = codex;
    compare_hook(
        "pulse-codex",
        codex_site,
        &HookCall {
            host: "codex",
            hook: "pulse",
            payload: &p,
            env: &x,
        },
        &normal,
    );
}

#[test]
fn an_item_is_told_when_the_profile_names_a_receipt_template_no_catalog_holds() {
    let env = claude;
    let p = payload("s1");
    let started = |name: &str, item: &str| {
        let f = Fixture::new(name);
        armed(&f);
        profile_of_missing_entries(&f);
        f.file(
            "shifts/night/punch-list.md",
            &format!("# Punch List — night\n\n## Items\n\n- [ ] **1. Open one.** <!-- id: aa11 -->\n{item}"),
        );
        let (reply, _, _) = native_hook(
            &f,
            &HookCall {
                host: "claude",
                hook: "pulse",
                payload: &p,
                env: &env,
            },
        );
        reply
    };
    let alone = started("pulse-profile-gone", "  - Do it.\n");
    assert!(
        alone.contains("the profile names the receipt template gone-receipt, which the receipts catalog does not hold, so sections: "),
        "{alone}"
    );
    let both = started("pulse-both-gone", "  - Receipt: gone-too\n");
    assert!(
        both.contains("the item names the receipt template gone-too and the profile names the receipt template gone-receipt, which the receipts catalog does not hold, so sections: "),
        "{both}"
    );
}

#[test]
fn an_item_is_told_the_file_its_evidence_kind_wants() {
    std::env::set_var("NIGHTSHIFT_PLUGIN_ROOT", crate::support::plugin_root());
    let f = Fixture::new("pulse-evidence-kind");
    f.file("state-version", "5\n");
    f.file(
        "shifts/night/punch-list.md",
        "# Punch List — night\n\n## Items\n\n- [x] **1. Done one.** <!-- id: aa11 -->\n- [ ] **2. Export a month.** <!-- id: bb22 -->\n  - Evidence: the export run and what it printed `export-run.txt` kind: code/cli-or-tooling/command check: block\n",
    );
    f.file("shifts/night/runtime/.shift-armed", "");
    f.file("shifts/night/runtime/.shift-session", "s1\n\n\n\nclaude\n");
    f.file(
        "shifts/night/runtime/usage/marks.tsv",
        "1700000000\t\t\tarm\t\n1700000060\t1. Done one.\t\ttick\t\n",
    );
    let site = Site::open(&f.project, Some("night".into())).expect("the site opens");
    let told = nightshift_application::host::pulse::notices_for(&site, "s1", "claude");
    assert!(
        told.contains("receipts: item 2. Export a month. started"),
        "{told}"
    );
    assert!(
        told.contains("code/cli-or-tooling/command needs command.txt"),
        "{told}"
    );
}

#[test]
fn an_item_is_logged_as_started_only_once_it_is_taken_up() {
    let f = Fixture::new("pulse-taken-up");
    armed(&f);
    // An agent holds item 2, so the first one its Coordinator may take is item 3.
    let mut sleeper = agent_at_work(&f);
    let started = || {
        let (out, err, code) = native_hook(
            &f,
            &HookCall {
                host: "claude",
                hook: "pulse",
                payload: &payload("s1"),
                env: &claude,
            },
        );
        assert_eq!(code, 0, "{out}{err}");
        std::fs::read_to_string(
            f.project
                .join(".nightshift/shifts/night/runtime/shift-log.md"),
        )
        .unwrap_or_default()
        .matches("item 3 started")
        .count()
    };
    assert_eq!((started(), started()), (0, 0), "nobody took it up");
    let site = Site::open(&f.project, Some("night".to_owned())).expect("the site opens");
    let receipt = nightshift_application::receipt::receipts::path(&site, "3. Open three.", None);
    std::fs::create_dir_all(receipt.parent().expect("a folder")).expect("the receipts folder");
    std::fs::write(&receipt, "# 3. Open three.\n\nThe page is read first.\n")
        .expect("the receipt is written");
    assert_eq!((started(), started()), (1, 1), "told once");
    sleeper.kill().expect("the sleeper is stopped");
    sleeper.wait().expect("the sleeper is reaped");
}

#[test]
fn a_builder_is_told_of_its_own_item_and_of_no_tick_its_coordinator_makes() {
    let f = Fixture::new("pulse-builder-ticks");
    armed(&f);
    let builder = "shifts/night/agents/builder-bb22/runtime";
    f.file(&format!("{builder}/agent"), "parent=night\nitem=bb22\n");
    f.file(&format!("{builder}/.shift-armed"), "");
    f.file(&format!("{builder}/.shift-session"), "s2\n\n\n\nclaude\n");
    let site = Site::open(&f.project, Some("night".to_owned())).expect("the site opens");
    let agent = nightshift_application::crew::agents::of(&site, "night").remove(0);
    let told =
        nightshift_application::host::pulse::notices_for(&site.for_shift(&agent), "s2", "claude");
    assert!(told.contains("item 2. Open two. started"), "{told}");
    assert!(!told.contains("is ticked"), "{told}");
}
