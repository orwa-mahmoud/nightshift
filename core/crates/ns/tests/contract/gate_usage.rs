//! The gate's item accounting runs as the shell's: arming with a transcript baseline, Start's
//! baseline and first item, a reading, a tick closing its span into the receipt, a switch to
//! another item, and a flush at the end. Clock values are compared as placeholders, since the two
//! runs read the clock seconds apart.

use std::path::{Path, PathBuf};
use std::process::Command;

use nightshift_domain::usage::Reading;
use nightshift_infra::site::Site;
use nightshift_infra::{gate_usage, usage};
use regex::Regex;

use crate::support::Fixture;

fn plugin() -> PathBuf {
    std::fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift"))
        .expect("the plugin resolves")
}

fn shell(f: &Fixture, call: &str, args: &[&str]) {
    let out = Command::new("bash")
        .arg("-c")
        .arg(format!(
            ". '{}'; . '{}'; {call}",
            plugin().join("lib/lib.sh").display(),
            plugin().join("hooks/shared/gate-core.sh").display()
        ))
        .arg("bash")
        .arg(f.project.join(".nightshift"))
        .arg(&f.project)
        .arg(f.project.join(".nightshift/runs/night/punch-list.md"))
        .args(args)
        .env("NIGHTSHIFT_RUN", "night")
        .env("PROJECT_DIR", &f.project)
        .output()
        .expect("bash runs");
    assert!(
        out.status.success(),
        "{call}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

const LIST: &str = "# Punch List — night\n\nDate: 2026-12-10\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n- [ ] **2. Two.** <!-- id: bb22 -->\n- [ ] **3. Three.** <!-- id: cc33 -->\n";

fn site(f: &Fixture) {
    f.file("state-version", "3\n");
    f.file("runs/night/punch-list.md", LIST);
    f.file("runs/night/run/.shift-armed", "");
    f.file(
        "runs/night/receipts/01-one-aa11.md",
        "# 1. One\n\nWorking on it.\n",
    );
    f.file("runs/night/inbox/parking-lot.md", "# Parking lot\n\n---\n");
    f.file("transcript.jsonl", "{\"type\":\"user\"}\n");
}

fn normal(text: &str) -> String {
    let rules: [(&str, &str); 6] = [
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
    ];
    rules.iter().fold(text.to_owned(), |t, (re, to)| {
        Regex::new(re)
            .expect("compiles")
            .replace_all(&t, *to)
            .into_owned()
    })
}

fn tree(f: &Fixture) -> Vec<(String, String)> {
    let root = f.project.join(".nightshift/runs/night");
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
            } else if !p.to_string_lossy().contains(".lock") {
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
    let p = |f: &Fixture| f.project.display().to_string();
    let a: Vec<(String, String)> = tree(ours)
        .into_iter()
        .map(|(k, v)| (k, v.replace(&p(ours), "<p>")))
        .collect();
    let b: Vec<(String, String)> = tree(theirs)
        .into_iter()
        .map(|(k, v)| (k, v.replace(&p(theirs), "<p>")))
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
    std::env::set_var("NIGHTSHIFT_RUN", "night");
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
            "runs/night/punch-list.md",
            &LIST.replace("- [ ] **1. One.**", "- [x] **1. One.**"),
        );
    }
    // Both spans then last at least a second, so neither reads as no time at all.
    std::thread::sleep(std::time::Duration::from_secs(2));
    shell(&theirs, "ns_gate_usage_sync \"$1\" \"$2\" \"$3\" 1", &[]);
    gate_usage::sync(&native, &[]).expect("the tick is recorded");
    same(&ours, &theirs, "the tick");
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
            .join(".nightshift/runs/night/receipts/01-one-aa11.md"),
    )
    .unwrap_or_default();
    assert!(
        receipt.contains("**Sessions**") && receipt.contains("ticked"),
        "the shell recorded the tick: {receipt}"
    );
}
