//! `ns start-preflight` gives the verdicts the shell gives and leaves the same files: the
//! workspace and binding checks, and the worktree phase, which makes, names, reuses and refuses a
//! shift's own worktree as the shell does.

use std::path::Path;
use std::process::Command;

use regex::Regex;

use crate::support::{compare_writes, compare_writes_as, Fixture};

fn normal(text: &str) -> String {
    Regex::new(r"[0-9]{4}-[0-9]{2}-[0-9]{2} [0-9]{2}:[0-9]{2}(:[0-9]{2})? \(UTC[+-][0-9:]+\)")
        .expect("compiles")
        .replace_all(text, "<time>")
        .into_owned()
}

/// Compare one worktree case, the shift log's clock read as a placeholder.
fn case(name: &str, build: impl Fn(&Fixture), args: impl Fn(&Path) -> Vec<String>) {
    compare_writes_as("start-preflight", name, build, args, &normal);
}

const POLICY: &str = r#"{"schemaVersion":1,"shiftId":"9f2c40ab77e51d63","createdAt":"2026-12-12T00:00:00Z","source":"composition","deadlineEpoch":null,"verificationLevel":"final","toolingPolicy":"existing-tools"}"#;

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "T")
        .env("GIT_AUTHOR_EMAIL", "t@example.com")
        .env("GIT_COMMITTER_NAME", "T")
        .env("GIT_COMMITTER_EMAIL", "t@example.com")
        .env("GIT_AUTHOR_DATE", "1797000000 +0000")
        .env("GIT_COMMITTER_DATE", "1797000000 +0000")
        .output()
        .expect("git runs")
        .status
        .success();
    assert!(ok, "git {args:?}");
}

/// A workspace that is its own repository, with one commit, a list and a policy.
fn repo(f: &Fixture) {
    f.file("state-version", "3\n");
    f.file(
        "runs/night/punch-list.md",
        "# Punch List — Night Work: Ünïcode & more\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n",
    );
    f.file("runs/night/run/shift-policy.json", POLICY);
    std::fs::write(f.project.join(".gitignore"), ".nightshift/\n").expect("an ignore");
    std::fs::write(f.project.join("env.local"), "SECRET=1\n").expect("a local file");
    git(&f.project, &["init", "-q", "-b", "main"]);
    git(&f.project, &["add", ".gitignore"]);
    git(&f.project, &["commit", "-q", "-m", "start"]);
}

fn rules(f: &Fixture, shift: &str) {
    f.file("rules.json", &format!("{{\"shift\": {shift}}}\n"));
}

fn args(rest: &'static [&'static str]) -> impl Fn(&Path) -> Vec<String> {
    move |p| {
        let mut v = vec![
            "--project".to_owned(),
            p.display().to_string(),
            "--host".into(),
            "claude".into(),
        ];
        v.extend(rest.iter().map(|s| (*s).to_owned()));
        v
    }
}

const WT: &[&str] = &["--phase", "worktree"];

#[test]
fn the_worktree_phase_matches_the_shell() {
    case("wt-none", repo, args(WT));
    case(
        "wt-bad",
        |f| {
            repo(f);
            rules(f, r#"{"isolation": "sideways"}"#);
        },
        args(WT),
    );
    let isolated = |f: &Fixture| {
        repo(f);
        rules(
            f,
            r#"{"isolation": "worktree", "copyIn": ["env.local", "../escape", "missing.txt"], "prepare": "printf prepared > prepared.txt"}"#,
        );
    };
    case("wt-make", isolated, args(WT));
    case(
        "wt-dry",
        isolated,
        args(&["--phase", "worktree", "--dry-run"]),
    );
    case(
        "wt-taken",
        |f| {
            isolated(f);
            let today = Command::new("date")
                .arg("+%Y-%m-%d")
                .output()
                .expect("date");
            let today = String::from_utf8_lossy(&today.stdout).trim().to_owned();
            git(
                &f.project,
                &["branch", &format!("shift/{today}-night-work-n-code-more")],
            );
            std::fs::create_dir_all(f.project.join(".nightshift/worktrees/9f2c40ab77e51d63"))
                .expect("a folder in the way");
        },
        args(WT),
    );
    case(
        "wt-prepare-fails",
        |f| {
            repo(f);
            rules(
                f,
                r#"{"isolation": "worktree", "prepare": "echo one; echo two >&2; echo three; exit 4"}"#,
            );
        },
        args(WT),
    );
    case(
        "wt-chosen",
        |f| {
            repo(f);
            rules(f, r#"{"isolation": "worktree"}"#);
            f.file("runs/night/run/branch", "feature/x\n");
        },
        args(WT),
    );
    case(
        "wt-chosen-current",
        |f| {
            repo(f);
            rules(f, r#"{"isolation": "worktree"}"#);
            f.file("runs/night/run/branch", "main\n");
        },
        args(WT),
    );
    case(
        "wt-no-policy",
        |f| {
            repo(f);
            rules(f, r#"{"isolation": "worktree"}"#);
            std::fs::remove_file(
                f.project
                    .join(".nightshift/runs/night/run/shift-policy.json"),
            )
            .expect("the policy goes");
        },
        args(WT),
    );
    case(
        "wt-artifact",
        |f| {
            repo(f);
            f.file("runs/night/run/work-mode", "artifact\n");
        },
        args(WT),
    );
}

#[test]
fn the_workspace_checks_match_the_shell() {
    compare_writes(
        "start-preflight",
        "sp-no-site",
        |f| f.file("state-version", "3\n"),
        args(WT),
    );
    compare_writes(
        "start-preflight",
        "sp-no-state",
        |f| std::fs::remove_dir_all(f.project.join(".nightshift")).expect("the state goes"),
        args(WT),
    );
    compare_writes("start-preflight", "sp-missing", repo, |p| {
        vec![
            "--project".into(),
            p.join("gone").display().to_string(),
            "--host".into(),
            "claude".into(),
            "--phase".into(),
            "worktree".into(),
        ]
    });
    for (name, flags) in [
        ("sp-bad-phase", &["--phase", "later"][..]),
        ("sp-bad-host", &["--host", "nobody"][..]),
        ("sp-bogus", &["--bogus"][..]),
        ("sp-no-value", &["--phase"][..]),
    ] {
        let flags: &'static [&'static str] = flags;
        compare_writes("start-preflight", name, repo, move |p| {
            let mut v = vec!["--project".to_owned(), p.display().to_string()];
            v.extend(flags.iter().map(|s| (*s).to_owned()));
            v
        });
    }
}

#[test]
fn a_made_worktree_holds_the_copied_file_and_what_prepare_wrote() {
    let f = Fixture::new("wt-made");
    repo(&f);
    rules(
        &f,
        r#"{"isolation": "worktree", "copyIn": ["env.local"], "prepare": "printf prepared > prepared.txt"}"#,
    );
    let out = Command::new(env!("CARGO_BIN_EXE_ns"))
        .arg("start-preflight")
        .args(args(WT)(&f.project))
        .env_remove("NIGHTSHIFT_RUN")
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR")
        .output()
        .expect("ns runs");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    let wt = f.project.join(".nightshift/worktrees/9f2c40ab77e51d63");
    assert_eq!(
        std::fs::read_to_string(wt.join("env.local"))
            .ok()
            .as_deref(),
        Some("SECRET=1\n")
    );
    assert_eq!(
        std::fs::read_to_string(wt.join("prepared.txt"))
            .ok()
            .as_deref(),
        Some("prepared")
    );
    let record =
        std::fs::read_to_string(f.project.join(".nightshift/runs/night/run/shift-worktree"))
            .expect("the record");
    assert!(record.contains("shift=9f2c40ab77e51d63\n") && record.contains("branch=shift/"));
}

#[test]
fn the_snapshot_phase_matches_the_shell() {
    let normal = |t: &str| {
        let t = normal(t);
        Regex::new(r"\b[0-9a-f]{64}\b|\b[0-9a-f]{16}\b|[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9:]{8}Z|id: [a-z][a-z0-9]{3} |(?m)^item\t[a-z][a-z0-9]{3}\t")
            .expect("compiles")
            .replace_all(&t, "<new>")
            .into_owned()
    };
    let snap: &'static [&'static str] = &["--phase", "snapshot"];
    let open = |f: &Fixture| {
        f.file("state-version", "3\n");
        f.file(
            "runs/night/punch-list.md",
            "# Punch List — night\n\n## Shift contract\n\nWork it.\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n- [ ] **2. Two.**\n",
        );
        f.file("runs/night/run/deadline", "1797003600\n");
    };
    compare_writes_as("start-preflight", "snap-record", open, args(snap), &normal);
    compare_writes_as(
        "start-preflight",
        "snap-profile",
        |f| {
            open(f);
            f.file(
                "rules.json",
                "{\"shift\": {\"verificationProfile\": \"strict\", \"toolingPolicy\": \"review-missing\"}}\n",
            );
        },
        args(snap),
        &normal,
    );
    compare_writes_as(
        "start-preflight",
        "snap-dry",
        open,
        args(&["--phase", "snapshot", "--dry-run"]),
        &normal,
    );
    compare_writes_as(
        "start-preflight",
        "snap-none",
        |f| {
            f.file("state-version", "3\n");
            f.file(
                "runs/night/punch-list.md",
                "# Punch List — night\n\n## Items\n\n- [x] **1. One.** <!-- id: aa11 -->\n",
            );
        },
        args(snap),
        &normal,
    );
    compare_writes_as(
        "start-preflight",
        "snap-composed",
        |f| {
            open(f);
            f.file("runs/night/run/shift-policy.json", POLICY);
            f.file(
                "runs/night/run/.list-seen",
                "contract\tabc\nitem\taa11\t1. One.\t- [ ] **1. Uno.**\nitem\tgone\tGone.\t- [ ] **Gone.**\n",
            );
        },
        args(snap),
        &normal,
    );
}

#[test]
fn the_bind_phase_matches_the_shell() {
    let bind: &'static [&'static str] = &["--phase", "bind"];
    let session = |sid: &'static str, host: &'static str| {
        move |f: &Fixture| {
            f.file("state-version", "3\n");
            f.file(
                "runs/night/punch-list.md",
                "# Punch List — night\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n",
            );
            f.file("runs/night/run/.shift-armed", "");
            f.file(
                "runs/night/run/.shift-session",
                &format!("{sid}\n/t.jsonl\n\n\n{host}\n"),
            );
            f.file("runs/night/run/.shift-lease", "sid\nclaude\n1\n\n\n\n");
        }
    };
    let uuid = "0199f0a1-1c2b-7d3e-8f40-a1b2c3d4e5f6";
    compare_writes_as(
        "start-preflight",
        "bind-claude",
        session("abc", "claude"),
        args(bind),
        &normal,
    );
    compare_writes_as(
        "start-preflight",
        "bind-codex",
        session(uuid, "codex"),
        args(bind),
        &normal,
    );
    compare_writes_as(
        "start-preflight",
        "bind-codex-missing",
        session("", "codex"),
        args(bind),
        &normal,
    );
    compare_writes_as(
        "start-preflight",
        "bind-codex-thread",
        session("thread_abc", "codex"),
        args(bind),
        &normal,
    );
    compare_writes_as(
        "start-preflight",
        "bind-codex-bad",
        session("a b", "codex"),
        args(bind),
        &normal,
    );
    compare_writes_as(
        "start-preflight",
        "bind-codex-dry",
        session("thread_abc", "codex"),
        args(&["--phase", "bind", "--dry-run"]),
        &normal,
    );
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("after the epoch")
        .as_secs();
    compare_writes_as(
        "start-preflight",
        "bind-copies",
        move |f: &Fixture| {
            session("abc", "claude")(f);
            f.file(
                "run/hook-copies",
                &format!(
                    "{}\tclaude\told\t/x/old\t0.1.0\n{now}\tclaude\tabc\t/x/one\t0.55.0\n{now}\tclaude\tabc\t/x/two\t0.54.0\n{now}\tcodex\tabc\t/x/three\t0.1.0\n",
                    now - 60
                ),
            );
        },
        args(bind),
        &normal,
    );
}

#[test]
fn two_copies_answering_refuse_the_bind_and_take_the_start_back() {
    let f = Fixture::new("bind-two");
    f.file("state-version", "3\n");
    f.file(
        "runs/night/punch-list.md",
        "# Punch List — night\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n",
    );
    f.file("runs/night/run/.shift-armed", "");
    f.file(
        "runs/night/run/.shift-session",
        "abc\n/t.jsonl\n\n\nclaude\n",
    );
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("after the epoch")
        .as_secs();
    f.file(
        "run/hook-copies",
        &format!("{now}\tclaude\tabc\t/x/one\t0.55.0\n{now}\tclaude\tabc\t/x/two\t0.54.0\n"),
    );
    let out = Command::new(env!("CARGO_BIN_EXE_ns"))
        .arg("start-preflight")
        .args(args(&["--phase", "bind"])(&f.project))
        .env_remove("NIGHTSHIFT_RUN")
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR")
        .output()
        .expect("ns runs");
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert!(text.contains("refuse copies 2 Nightshift copies answer this claude session: /x/one (0.55.0) and /x/two (0.54.0)"), "{text}");
    assert!(!f
        .project
        .join(".nightshift/runs/night/run/.shift-armed")
        .exists());
}
