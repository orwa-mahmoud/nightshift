//! The parking-lot page and the project's decisions index come out as the shell builds them: the
//! bullets below the rule become decision files, a bullet that cannot be stored stays, and other
//! text below the rule is kept. Decision ids and times are compared as placeholders, and each page
//! line by line, since decisions parked in the same second may sort either way.

use std::path::Path;
use std::process::Command;

use crate::support::{plugin_root, run, Fixture};
use nightshift_application::project::site::Site;
use nightshift_application::record::decision_pages::build;
use nightshift_domain::record;
use regex::Regex;

const HOST_ENV: [&str; 9] = [
    "CURSOR_AGENT",
    "CURSOR_PROJECT_DIR",
    "CURSOR_PLUGIN_ROOT",
    "CURSOR_VERSION",
    "CURSOR_TRACE_ID",
    "CLAUDECODE",
    "CLAUDE_PLUGIN_ROOT",
    "CLAUDE_CONFIG_DIR",
    "CLAUDE_CODE_SESSION_ID",
];

const CLAUDE_OPUS: &str = r#"{"isSidechain":false,"message":{"model":"claude-opus-5-6","role":"assistant","content":[{"type":"text","text":"Postgres."}],"usage":{"input_tokens":3,"cache_creation_input_tokens":0,"cache_read_input_tokens":0,"output_tokens":4}},"requestId":"req_01","type":"assistant"}"#;

fn pages_as(f: &Fixture, named: &[(&str, &str)]) -> (String, String, i32) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .arg("pages")
        .env("NIGHTSHIFT_PLUGIN_ROOT", plugin_root());
    for key in HOST_ENV {
        command.env_remove(key);
    }
    for (key, value) in named {
        command.env(key, value);
    }
    run(command, f, Some("night"))
}

fn one_decision(f: &Fixture) -> String {
    let dir = f.project.join(".nightshift/shifts/night/inbox/decisions");
    let file = std::fs::read_dir(&dir)
        .expect("the decisions folder")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|e| e == "md"))
        .expect("one decision");
    crate::support::read_record(&file).expect("the decision reads")
}

const LIST: &str =
    "# Punch List — night\n\n## Items\n\n- [ ] **1. First item.** <!-- id: aa11 -->\n";

const LOT: &str = "# Parking lot\n\nAn old header the page replaces.\n\n---\n\n\
- Which database? · default Postgres · why it matters\n  - Default: Postgres\n\
- Ship it? · Default: yes\n\n(empty)\n\nA note someone left.\n\n\n---\n\
- [notice] 2026-12-12 revived the shift after a crash\n\
-  · no title\n";

fn normal(text: &str) -> Vec<String> {
    let id = Regex::new(r"-[a-z][a-z0-9]{3}\.md").expect("compiles");
    let time = Regex::new(r"^(created|answered): .*").expect("compiles");
    let mut lines: Vec<String> = text
        .split('\n')
        .filter(|l| !l.starts_with("recorded-by:"))
        .map(|l| {
            time.replace(&id.replace_all(l, "-<id>.md"), "$1: <time>")
                .into_owned()
        })
        .collect();
    lines.sort();
    lines
}

fn tree(site: &Fixture) -> Vec<(String, Vec<String>)> {
    let ns = site.project.join(".nightshift");
    let mut out = Vec::new();
    let mut stack = vec![ns.clone()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir)
            .expect("the folder reads")
            .filter_map(Result::ok)
        {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let rel = path
                .strip_prefix(&ns)
                .expect("under the site")
                .to_string_lossy()
                .into_owned();
            if path.extension().is_some_and(|e| e == "lock") || rel.contains("/.lock") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            out.push((
                normal(&crate::support::dated(&rel)).join(""),
                normal(&crate::support::dated(&text)),
            ));
        }
    }
    out.sort();
    out
}

#[test]
fn decision_pages_match_the_shell() {
    let shell_site = Fixture::new("pages-shell");
    let native_site = Fixture::new("pages-native");
    for site in [&shell_site, &native_site] {
        site.file("state-version", "5\n");
        site.file("shifts/night/punch-list.md", LIST);
        site.file("shifts/night/inbox/parking-lot.md", LOT);
        site.file(
            "shifts/night/receipts/01-first-item-aa11.md",
            "# 1. First item\n",
        );
        site.file("archive/2026-12-01/inbox/decisions/old-choice-zz99.md",
            "---\nstatus: approved\nby: owner\ncreated: 2026-12-01 09:00:00 +0400\n---\n\n# An old choice\n");
    }
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift/lib/lib.sh");
    let out = {
        let mut command = Command::new("bash");
        command
            .arg("-c")
            .arg(format!(". '{}'; ns_decisions_build \"$1\"", lib.display()))
            .arg("bash")
            .arg(shell_site.project.join(".nightshift"))
            .env("NIGHTSHIFT_SHIFT", "night");
        crate::recorded::shell(&mut command)
    };
    std::env::set_var("NIGHTSHIFT_SHIFT", "night");
    let native =
        Site::open(&native_site.project, Some("night".to_owned())).expect("the site opens");
    let ours = build(&native);
    assert_eq!(
        ours.is_ok(),
        out.status.success(),
        "the outcome: {ours:?} / {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let lot = std::fs::read_to_string(
        shell_site
            .project
            .join(".nightshift/shifts/night/inbox/parking-lot.md"),
    )
    .unwrap_or_default();
    let index = std::fs::read_to_string(shell_site.project.join(".nightshift/decisions.md"))
        .unwrap_or_default();
    assert!(
        lot.contains("| Decision |")
            && lot.contains("## Information")
            && lot.contains("A note someone left."),
        "the shell page: {lot}"
    );
    assert!(index.contains("An old choice"), "the shell index: {index}");
    assert_eq!(tree(&native_site), tree(&shell_site));
}

#[test]
fn a_decision_answered_after_a_blank_line_or_under_its_own_heading_is_one_answered_row() {
    let f = Fixture::new("pages-answered-below");
    f.file("state-version", "5\n");
    f.file("shifts/night/punch-list.md", LIST);
    f.file(
        "shifts/night/inbox/parking-lot.md",
        "# Parking lot\n\n---\n\n- Keep the old name?\n\n· answered by Ada: yes\n\n### Which folder holds the logs?\n\n- the shift's own\n- one for all\n\n· answered: the shift's own\n",
    );
    let site = Site::open(&f.project, Some("night".to_owned())).expect("the site opens");
    build(&site).expect("the pages build");
    let records: Vec<String> = f
        .project
        .join(".nightshift/shifts/night/inbox/decisions")
        .read_dir()
        .expect("the bullets became records")
        .filter_map(Result::ok)
        .map(|e| std::fs::read_to_string(e.path()).expect("a record reads"))
        .collect();
    assert_eq!(records.len(), 2, "{records:?}");
    for record in &records {
        assert!(record.contains("status: approved"), "{record}");
    }
}

#[test]
fn notices_of_a_restart_are_one_row_of_information_and_never_a_decision() {
    let f = Fixture::new("pages-restarts");
    f.file("state-version", "5\n");
    f.file("shifts/night/punch-list.md", LIST);
    for (at, said) in ["revived it", "started a fresh session", "revived it"]
        .iter()
        .enumerate()
    {
        f.file(
            &format!("shifts/night/inbox/decisions/notice-the-shift-n{at}b{at}.md"),
            &format!("---\nkind: decision\nid: n{at}b{at}\nstatus: open\ncreated: 2026-12-0{} 10:00\n---\n# [notice] 2026-12-0{} 10:00 — the shift session died and the watchman {said}\n", at + 1, at + 1),
        );
    }
    let site = Site::open(&f.project, Some("night".to_owned())).expect("the site opens");
    build(&site).expect("the pages build");
    let page = std::fs::read_to_string(
        f.project
            .join(".nightshift/shifts/night/inbox/parking-lot.md"),
    )
    .expect("the page reads");
    assert!(!page.contains("| open |"), "{page}");
    assert_eq!(page.matches("notice-the-shift-").count(), 1, "{page}");
    assert!(page.contains("brought the session back 3 times"), "{page}");
}

/// A bullet an earlier layout left in the parking lot is imported with nobody named.
#[test]
fn an_imported_bullet_from_an_earlier_layout_names_nobody() {
    let f = Fixture::new("pages-import-earlier");
    f.file("state-version", "5\n");
    f.file("shifts/night/punch-list.md", LIST);
    f.file("shifts/night/runtime/.shift-armed", "");
    f.file(
        "shifts/night/inbox/parking-lot.md",
        "# Parking lot\n\n---\n\n- Which database? · Default: Postgres\n",
    );
    let (out, err, code) = pages_as(&f, &[("CLAUDECODE", "1")]);
    assert_eq!(code, 0, "{out}{err}");
    let text = one_decision(&f);
    assert_eq!(record::get(&text, "decided-by"), "", "{text}");
    assert_eq!(record::get(&text, "recorded-by"), "", "{text}");
}

/// A bullet the shift's own session parks on a page this version already drew names the agent.
#[test]
fn a_bullet_the_shift_session_parks_names_the_agent() {
    let f = Fixture::new("pages-park-session");
    f.file("state-version", "5\n");
    f.file("shifts/night/punch-list.md", LIST);
    f.file("shifts/night/runtime/.shift-armed", "");
    let conversation = "0f9c2b7a-1111-4222-8333-444455556666";
    f.file(
        "shifts/night/runtime/.shift-session",
        &format!("{conversation}\n\n\n\nclaude\n"),
    );
    f.file(
        "shifts/night/inbox/parking-lot.md",
        "# Parking lot\n\nAnswer a decision in its own file, or with `ns decide`. A bullet below the line becomes a decision.\n\n---\n\n- Which database? · Default: Postgres\n",
    );
    let transcript = f
        .project
        .join(".home/.claude/projects/p")
        .join(format!("{conversation}.jsonl"));
    std::fs::create_dir_all(transcript.parent().expect("a folder")).expect("the transcript folder");
    std::fs::write(&transcript, format!("{CLAUDE_OPUS}\n")).expect("the transcript");
    let (out, err, code) = pages_as(
        &f,
        &[
            ("CLAUDECODE", "1"),
            ("CLAUDE_CODE_SESSION_ID", conversation),
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let text = one_decision(&f);
    assert_eq!(record::get(&text, "decided-by"), "agent", "{text}");
    assert_eq!(record::get(&text, "how"), "nobody-asked", "{text}");
    assert_eq!(
        record::get(&text, "recorded-by"),
        "Claude Code (Opus 5.6)",
        "{text}"
    );
}
