//! The gate's item accounting runs as the shell's: arming with a transcript baseline, Start's
//! baseline and first item, a reading, a tick closing its span into the receipt, a switch to
//! another item, and a flush at the end. Clock values are compared as placeholders, since the two
//! runs read the clock seconds apart.

use std::process::Command;

use nightshift_application::host::usage;
use nightshift_application::project::site::Site;
use nightshift_application::shift::gate_usage;
use nightshift_domain::usage::Reading;
use regex::Regex;

use crate::support::{plugin_root, Fixture};

fn shell(f: &Fixture, call: &str, args: &[&str]) {
    let out = {
        let mut command = Command::new("bash");
        command
            .arg("-c")
            .arg(format!(
                ". '{}'; . '{}'; {call}",
                plugin_root().join("lib/lib.sh").display(),
                plugin_root().join("hooks/shared/gate-core.sh").display()
            ))
            .arg("bash")
            .arg(f.project.join(".nightshift"))
            .arg(&f.project)
            .arg(f.project.join(".nightshift/shifts/night/punch-list.md"))
            .args(args)
            .env("NIGHTSHIFT_SHIFT", "night")
            .env("PROJECT_DIR", &f.project);
        crate::recorded::shell(&mut command)
    };
    assert!(
        out.status.success(),
        "{call}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

const LIST: &str = "# Punch List — night\n\nDate: 2026-12-10\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n- [ ] **2. Two.** <!-- id: bb22 -->\n- [ ] **3. Three.** <!-- id: cc33 -->\n";

fn site(f: &Fixture) {
    f.file("state-version", "5\n");
    f.file("shifts/night/punch-list.md", LIST);
    f.file("shifts/night/runtime/.shift-armed", "");
    f.file(
        "shifts/night/receipts/01-one-aa11.md",
        "# 1. One\n\nWorking on it.\n",
    );
    f.file(
        "shifts/night/inbox/parking-lot.md",
        "# Parking lot\n\n---\n",
    );
    f.file("transcript.jsonl", "{\"type\":\"user\"}\n");
}

fn normal(text: &str) -> String {
    let rules: [(&str, &str); 8] = [
        (r"\b[0-9a-f]{16}\b", "<gen>"),
        (r"\b1[0-9]{9}\b", "<t>"),
        (
            r"[0-9]{4}-[0-9]{2}-[0-9]{2} [0-9]{2}:[0-9]{2}(:[0-9]{2})? \(UTC[+-][0-9:]+\)",
            "<time>",
        ),
        (
            r"\b[0-9]+h [0-9]+m\b|\b[0-9]+m [0-9]+s\b|\b[0-9]+s\b",
            "<dur>",
        ),
        (r"(<t> <t>) [0-9]+ ", "$1 <w> "),
        (r"paused=[0-9]+", "paused=<p>"),
        // The tick ends at the moment it runs, so the timeline's clock labels and the gridline
        // they draw follow the minute each run reached; the drawing has its own exact contract.
        (r"\b[0-9]{2}:[0-9]{2}\b", "<hh:mm>"),
        (r"<line [^>]*/><text [^>]*><hh:mm></text>\n", ""),
    ];
    rules.iter().fold(text.to_owned(), |t, (re, to)| {
        Regex::new(re)
            .expect("compiles")
            .replace_all(&t, *to)
            .into_owned()
    })
}

fn tree(f: &Fixture) -> Vec<(String, String)> {
    let root = f.project.join(".nightshift/shifts/night");
    let mut out = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d)
            .expect("the folder reads")
            .filter_map(Result::ok)
        {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if !p.to_string_lossy().contains(".lock")
                && !crate::support::native_only(&p)
                && !crate::support::of_a_list(&p)
            {
                out.push((
                    p.strip_prefix(&root).expect("inside").display().to_string(),
                    normal(&std::fs::read_to_string(&p).unwrap_or_default()),
                ));
            }
        }
    }
    out.sort();
    out
}

fn same(ours: &Fixture, theirs: &Fixture, step: &str) {
    // Paths read in the fixtures' spelling: on Windows a path the test joined is written with
    // either separator.
    let spelled = crate::support::spelled;
    let p = |f: &Fixture| spelled(&f.project.display().to_string());
    let a: Vec<(String, String)> = tree(ours)
        .into_iter()
        .map(|(k, v)| (k, spelled(&v).replace(&p(ours), "<p>")))
        .collect();
    let b: Vec<(String, String)> = tree(theirs)
        .into_iter()
        .map(|(k, v)| (k, spelled(&v).replace(&p(theirs), "<p>")))
        .collect();
    for (x, y) in a.iter().zip(&b) {
        assert_eq!(x, y, "after {step}");
    }
    assert_eq!(
        a.len(),
        b.len(),
        "after {step}: {:?} / {:?}",
        a.iter().map(|x| &x.0).collect::<Vec<_>>(),
        b.iter().map(|x| &x.0).collect::<Vec<_>>()
    );
}

#[test]
fn item_accounting_runs_as_the_shell_runs_it() {
    std::env::set_var("NIGHTSHIFT_SHIFT", "night");
    let (theirs, ours) = (Fixture::new("gate-shell"), Fixture::new("gate-native"));
    site(&theirs);
    site(&ours);
    let native = Site::open(&ours.project, Some("night".to_owned())).expect("the site opens");
    let transcript = |f: &Fixture| f.project.join(".nightshift/transcript.jsonl");
    shell(
        &theirs,
        "ns_gate_usage_sync \"$1\" \"$2\" \"$3\" 0 \"$4\"",
        &[&transcript(&theirs).display().to_string()],
    );
    gate_usage::sync(&native, &[&transcript(&ours)]).expect("the shift arms");
    same(&ours, &theirs, "arming");
    shell(&theirs, "ns_gate_usage_start \"$1\" \"$2\" \"$3\"", &[]);
    gate_usage::start(&native, None).expect("the start is recorded");
    same(&ours, &theirs, "start");
    for f in [&theirs, &ours] {
        let s = Site::open(&f.project, Some("night".to_owned())).expect("the site opens");
        usage::record(
            &s,
            &Reading {
                host: "codex",
                model: "gpt-5",
                source: "rollout",
                id: "r.jsonl",
                offset: "",
                fields: "input=100,output=10",
                carry: "",
            },
        )
        .expect("a reading");
        usage::record(
            &s,
            &Reading {
                host: "codex",
                model: "gpt-5",
                source: "rollout",
                id: "r.jsonl",
                offset: "",
                fields: "input=300,output=40",
                carry: "",
            },
        )
        .expect("a reading");
        f.file(
            "shifts/night/punch-list.md",
            &LIST.replace("- [ ] **1. One.**", "- [x] **1. One.**"),
        );
    }
    // Both spans then last at least a second, so neither reads as no time at all.
    std::thread::sleep(std::time::Duration::from_secs(2));
    shell(&theirs, "ns_gate_usage_sync \"$1\" \"$2\" \"$3\" 1", &[]);
    gate_usage::sync(&native, &[]).expect("the tick is recorded");
    same(&ours, &theirs, "the tick");
    // An item somebody took up keeps its time when another follows it.
    for f in [&theirs, &ours] {
        f.file(
            "shifts/night/receipts/02-two-bb22.md",
            "# 2. Two\n\nWorking on it.\n",
        );
    }
    shell(&theirs, "ns_gate_usage_switch \"$1\" \"$2\" '2. Two.'", &[]);
    gate_usage::switch(&native, "2. Two.");
    shell(
        &theirs,
        "ns_gate_usage_switch \"$1\" \"$2\" '3. Three.'",
        &[],
    );
    gate_usage::switch(&native, "3. Three.");
    same(&ours, &theirs, "the switches");
    shell(&theirs, "ns_gate_usage_flush \"$1\" \"$2\"", &[]);
    gate_usage::flush(&native, None).expect("the flush is recorded");
    same(&ours, &theirs, "the flush");
    let receipt = std::fs::read_to_string(
        theirs
            .project
            .join(".nightshift/shifts/night/receipts/01-one-aa11.md"),
    )
    .unwrap_or_default();
    assert!(
        receipt.contains("**Sessions**") && receipt.contains("ticked"),
        "the shell recorded the tick: {receipt}"
    );
}

fn count(iso: &str, input: u32, output: u32) -> String {
    format!(
        "{{\"timestamp\":\"{iso}.000Z\",\"type\":\"event_msg\",\"payload\":{{\"type\":\"token_count\",\"info\":{{\"total_token_usage\":{{\"input_tokens\":{input},\"cached_input_tokens\":0,\"output_tokens\":{output},\"reasoning_output_tokens\":0,\"total_tokens\":{}}}}}}}}}\n",
        input + output
    )
}

fn rollout() -> String {
    [
        "{\"timestamp\":\"2026-11-30T10:00:00.000Z\",\"type\":\"turn_context\",\"payload\":{\"model\":\"gpt-5.5\"}}\n".to_owned(),
        count("2026-11-30T10:00:00", 1000, 100),
        "{\"timestamp\":\"2026-11-30T10:10:00.000Z\",\"type\":\"response_item\",\"payload\":{\"type\":\"message\",\"content\":\"the list reads - [x] **2. Second item.**\"}}\n".to_owned(),
        "{\"timestamp\":\"2026-11-30T10:12:00.000Z\",\"type\":\"event_msg\",\"payload\":{\"type\":\"task_complete\",\"reason\":\"usage_limit_exceeded\"}}\n".to_owned(),
        count("2026-11-30T10:15:00", 2000, 200),
        "{\"timestamp\":\"2026-11-30T10:18:00.000Z\",\"type\":\"event_msg\",\"payload\":{\"type\":\"task_started\"}}\n".to_owned(),
        "{\"timestamp\":\"2026-11-30T10:20:00.000Z\",\"type\":\"response_item\",\"payload\":{\"type\":\"custom_tool_call\",\"input\":\"-- [ ] **2. Second item.**\\n+- [x] **2. Second item.**\"}}\n".to_owned(),
        count("2026-11-30T10:40:00", 5000, 500),
    ]
    .concat()
}

/// Three items, the first two ticked, and the conversation that worked them.
fn rebuild_files(f: &Fixture) {
    f.file("state-version", "5\n");
    f.file("shifts/night/punch-list.md", "# Punch List — night\n\nDate: 2026-11-30\n\n## Items\n\n- [x] **1. First item.** <!-- id: aa11 -->\n- [x] **2. Second item.** <!-- id: bb22 -->\n- [ ] **3. Third item.** <!-- id: cc33 -->\n");
    f.file("rollout.jsonl", &rollout());
    f.file(
        "shifts/night/receipts/01-first-item-aa11.md",
        "item 1 stood\n",
    );
    // A morning page already written is drawn again from the rebuilt figures.
    f.file(
        "shifts/night/receipts/morning-2026-11-30-0123456789abcdef.md",
        "# Morning receipt\nstale\n",
    );
}

fn rebuild_site(f: &Fixture) {
    rebuild_files(f);
    let r = f
        .project
        .join(".nightshift/rollout.jsonl")
        .display()
        .to_string();
    let epoch = |iso: &str| {
        nightshift_domain::usage_scan::epoch_of(iso)
            .expect("a moment")
            .to_string()
    };
    let base = "input=1000,cache_write=0,cache_read=0,output=100,reasoning=0";
    shell(
        f,
        "ns_usage_mark \"$1\" arm arm \"$4\"",
        &[&epoch("2026-11-30T09:59:00")],
    );
    shell(
        f,
        "ns_usage_record \"$1\" codex gpt-5.5 rollout \"$4\" 0 \"$5\"",
        &[&r, base],
    );
    shell(
        f,
        "ns_usage_mark \"$1\" '1. First item.' tick \"$4\" \"$5\" \"$6\"",
        &[
            &epoch("2026-11-30T10:05:00"),
            base,
            &format!("codex/gpt-5.5:{base}"),
        ],
    );
    shell(f, "ns_usage_set_active \"$1\" '3. Third item.'", &[]);
}

#[test]
fn unhooked_items_are_read_back_as_the_shell_reads_them() {
    std::env::set_var("NIGHTSHIFT_SHIFT", "night");
    let (theirs, ours) = (
        Fixture::new("rebuild-shell"),
        Fixture::new("rebuild-native"),
    );
    rebuild_site(&theirs);
    rebuild_site(&ours);
    // The conversation of a shift that ended before its next tick went on to other work.
    let over = Fixture::new("rebuild-ended");
    crate::support::copy_tree(&ours.project, &over.project, &|_| false);
    let ended = nightshift_domain::usage_scan::epoch_of("2026-11-30T10:05:00").expect("a moment");
    over.file("shifts/night/runtime/.ended", &format!("endedAt={ended}\n"));
    let site = Site::open(&over.project, Some("night".to_owned())).expect("the site opens");
    assert!(!gate_usage::rebuild_unhooked(&site).expect("the rebuild runs"));
    shell(&theirs, "ns_usage_rebuild_unhooked \"$1\" \"$2\"", &[]);
    let native = Site::open(&ours.project, Some("night".to_owned())).expect("the site opens");
    assert!(
        gate_usage::rebuild_unhooked(&native).expect("the rebuild runs"),
        "the native rebuild wrote a span"
    );
    same(&ours, &theirs, "the rebuild");
    let page = std::fs::read_to_string(
        ours.project
            .join(".nightshift/shifts/night/receipts/morning-2026-11-30-0123456789abcdef.md"),
    )
    .expect("the morning page");
    assert!(
        page.contains("## How it ended") && !page.contains("stale"),
        "the morning page is redrawn: {page}"
    );
    let marks = std::fs::read_to_string(
        theirs
            .project
            .join(".nightshift/shifts/night/runtime/usage/marks.tsv"),
    )
    .unwrap_or_default();
    assert!(
        marks.contains("2. Second item.\t") && marks.contains("\tpause\t"),
        "the shell closed both spans: {marks}"
    );
}

/// The stop-work order holds the hooks back, so an item that a command ticks while the agent wraps up
/// is closed from the transcript when the shift clocks out.
#[test]
fn an_item_ticked_after_the_stop_keeps_its_time_and_tokens() {
    std::env::set_var("NIGHTSHIFT_SHIFT", "night");
    let f = Fixture::new("gate-usage-ticked-after-stop");
    rebuild_files(&f);
    let site = Site::open(&f.project, Some("night".to_owned())).expect("the site");
    let epoch = |iso: &str| nightshift_domain::usage_scan::epoch_of(iso).expect("a moment");
    let rollout = f.project.join(".nightshift/rollout.jsonl");
    let base = "input=1000,cache_write=0,cache_read=0,output=100,reasoning=0";
    usage::mark(
        &site,
        "",
        "arm",
        Some(epoch("2026-11-30T09:59:00")),
        None,
        None,
    )
    .expect("the arm");
    usage::record(
        &site,
        &Reading {
            id: &rollout.display().to_string(),
            host: "codex",
            model: "gpt-5.5",
            source: "rollout",
            fields: base,
            offset: "0",
            carry: "",
        },
    )
    .expect("the reading");
    let hosts = format!("codex/gpt-5.5:{base}");
    let first = Some(epoch("2026-11-30T10:05:00"));
    usage::mark(
        &site,
        "1. First item.",
        "tick",
        first,
        Some(base),
        Some(&hosts),
    )
    .expect("a tick");
    usage::set_active(&site, Some("3. Third item.")).expect("the item in hand");
    gate_usage::settle_after_stop(&site, epoch("2026-11-30T10:30:00"));
    let item = "shifts/night/items/03-third-item-cc33.md";
    let text = std::fs::read_to_string(f.project.join(".nightshift").join(item)).expect("the item");
    f.file(item, &text.replace("- [ ]", "- [x]"));
    gate_usage::settle_after_stop(&site, epoch("2026-11-30T10:45:00"));
    let sessions = f.project.join(".nightshift/shifts/night/receipts");
    let receipt = nightshift_application::receipt::receipts::path(&site, "3. Third item.", None);
    assert!(receipt.starts_with(&sessions), "{}", receipt.display());
    let rows = nightshift_application::receipt::receipt_ledger::session_data(&receipt)
        .expect("its sessions");
    let closed: Vec<&str> = rows
        .lines()
        .filter(|row| row.contains(" ticked "))
        .collect();
    assert_eq!(closed.len(), 1, "{rows}");
    let cells: Vec<&str> = closed[0].split(' ').collect();
    assert_eq!(
        cells[1..6],
        [
            epoch("2026-11-30T10:30:00").to_string().as_str(),
            epoch("2026-11-30T10:40:00").to_string().as_str(),
            "600",
            "3000",
            "300",
        ]
    );
}

#[test]
fn an_agent_no_hook_recorded_is_named_in_the_work_it_did() {
    for (model, named) in [
        ("", "host=codex/-"),
        ("model=gpt-6.3-astra\n", "host=codex/gpt-6.3-astra"),
    ] {
        let f = Fixture::new("gate-usage-unrecorded-agent");
        site(&f);
        let run = "shifts/night-builder-aa11/runtime";
        f.file(
            &format!("{run}/agent"),
            &format!("parent=night\nitem=aa11\nhost=codex\n{model}"),
        );
        f.file(
            &format!("{run}/usage/marks.tsv"),
            "1798437167\tarm\t\t\t\tb3d370fc9a5f5deb\n1798437534\t1. One.\t\tswitch\t\n",
        );
        let agent =
            Site::open(&f.project, Some("night-builder-aa11".to_owned())).expect("the site");
        gate_usage::session_row(&agent, "1. One.", "switched-away");
        let receipt = std::fs::read_to_string(
            f.project
                .join(".nightshift/shifts/night/receipts/01-one-aa11.md"),
        )
        .expect("the receipt");
        assert!(receipt.contains(named), "{named} in {receipt}");
    }
}
