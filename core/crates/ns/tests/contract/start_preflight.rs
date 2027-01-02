//! `ns start-preflight` gives the verdicts the shell gives and leaves the same files: the
//! workspace and binding checks, and the worktree phase, which makes, names, reuses and refuses a
//! shift's own worktree as the shell does.

use std::path::Path;
use std::process::Command;

use regex::Regex;

use crate::support::{compare_writes, compare_writes_as, native, Fixture, POLICY};

fn normal(text: &str) -> String {
    Regex::new(r"[0-9]{4}-[0-9]{2}-[0-9]{2} [0-9]{2}:[0-9]{2}(:[0-9]{2})? \(UTC[+-][0-9:]+\)")
        .expect("compiles")
        .replace_all(text, "<time>")
        // The recorded rules name the prepare command in the shell's own words.
        .replace(PREPARE, POSIX_PREPARE)
        .replace(PREPARE_FAILS, POSIX_PREPARE_FAILS)
}

/// Compare one worktree case, the shift log's clock read as a placeholder.
fn case(name: &str, build: impl Fn(&Fixture), args: impl Fn(&Path) -> Vec<String>) {
    compare_writes_as("start-preflight", name, build, args, &normal);
}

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
    f.file("state-version", "5\n");
    f.file(
        "shifts/night/punch-list.md",
        "# Punch List — Night Work: Ünïcode & more\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n",
    );
    f.file("shifts/night/runtime/shift-policy.json", POLICY);
    crate::support::write_record(f.project.join(".gitignore"), ".nightshift/\n")
        .expect("an ignore");
    crate::support::write_record(f.project.join("env.local"), "SECRET=1\n").expect("a local file");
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

/// A prepare command that writes `prepared` to `prepared.txt` in the owner's shell: PowerShell on
/// Windows, whose `>` would write UTF-16.
const PREPARE: &str = if cfg!(windows) {
    "Set-Content -NoNewline -Path prepared.txt -Value prepared"
} else {
    POSIX_PREPARE
};
const POSIX_PREPARE: &str = "printf prepared > prepared.txt";
/// A prepare command that prints three lines and fails with 4; in the shell the second goes to
/// the error stream.
const PREPARE_FAILS: &str = if cfg!(windows) {
    "echo one; Write-Output two; echo three; exit 4"
} else {
    POSIX_PREPARE_FAILS
};
const POSIX_PREPARE_FAILS: &str = "echo one; echo two >&2; echo three; exit 4";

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
            &format!(
                r#"{{"isolation": "worktree", "copyIn": ["env.local", "../escape", "missing.txt"], "prepare": "{PREPARE}"}}"#
            ),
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
            let today = crate::support::today();
            git(
                &f.project,
                &["branch", &format!("shift/{today}-night-work-ünïcode-more")],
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
                &format!(r#"{{"isolation": "worktree", "prepare": "{PREPARE_FAILS}"}}"#),
            );
        },
        args(WT),
    );
    case(
        "wt-chosen",
        |f| {
            repo(f);
            rules(f, r#"{"isolation": "worktree"}"#);
            f.file("shifts/night/runtime/branch", "feature/x\n");
        },
        args(WT),
    );
    case(
        "wt-chosen-current",
        |f| {
            repo(f);
            rules(f, r#"{"isolation": "worktree"}"#);
            f.file("shifts/night/runtime/branch", "main\n");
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
                    .join(".nightshift/shifts/night/runtime/shift-policy.json"),
            )
            .expect("the policy goes");
        },
        args(WT),
    );
    case(
        "wt-artifact",
        |f| {
            repo(f);
            f.file("shifts/night/runtime/work-mode", "artifact\n");
        },
        args(WT),
    );
}

#[test]
fn the_workspace_checks_match_the_shell() {
    compare_writes(
        "start-preflight",
        "sp-no-site",
        |f| f.file("state-version", "5\n"),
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

/// What `ns <verb>` says in the project, which it does.
fn said(f: &Fixture, verb: &str, rest: &'static [&'static str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_ns"))
        .args([verb, "--project"])
        .arg(&f.project)
        .args(rest)
        .env_remove("NIGHTSHIFT_SHIFT")
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR")
        .output()
        .expect("ns runs");
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(out.status.success(), "{said}");
    said
}

/// Runs the worktree phase, which makes the shift's worktree, and answers what it said.
fn worktree_made(f: &Fixture) -> String {
    said(
        f,
        "start-preflight",
        &["--host", "claude", "--phase", "worktree"],
    )
}

#[test]
fn the_merge_the_morning_page_names_works_after_the_owner_committed_too() {
    let f = Fixture::new("wt-diverged");
    repo(&f);
    rules(&f, r#"{"isolation": "worktree"}"#);
    worktree_made(&f);
    let merge = || {
        let page = said(&f, "morning-receipt", &["--shift", "night"]);
        let named = page.lines().find_map(|l| l.strip_prefix("- Merge: "));
        named.unwrap_or_else(|| panic!("{page}")).to_owned()
    };
    let wt = f.project.join(".nightshift/worktrees/9f2c40ab77e51d63");
    git(&wt, &["commit", "-q", "--allow-empty", "-m", "the shift's"]);
    assert!(merge().contains("--ff-only"));
    let own = ["commit", "-q", "--allow-empty", "-m", "the owner's"];
    git(&f.project, &own);
    assert!(!merge().contains("--ff-only"));
}

#[cfg(unix)]
#[test]
fn a_checkout_hook_that_fails_is_told_and_the_shift_gets_its_worktree() {
    use std::os::unix::fs::PermissionsExt as _;
    let f = Fixture::new("wt-hook");
    repo(&f);
    rules(&f, r#"{"isolation": "worktree"}"#);
    let hook = f.project.join(".git/hooks/post-checkout");
    std::fs::create_dir_all(hook.parent().expect("a folder")).expect("the hooks folder");
    crate::support::write_record(&hook, "#!/bin/sh\necho node was not found >&2\nexit 2\n")
        .expect("a hook");
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).expect("a mode");
    let said = worktree_made(&f);
    assert!(said.contains("node was not found"), "{said}");
    let record = f
        .project
        .join(".nightshift/shifts/night/runtime/shift-worktree");
    assert!(record.is_file(), "{said}");
}

#[test]
fn a_made_worktree_holds_the_copied_file_and_what_prepare_wrote() {
    let f = Fixture::new("wt-made");
    repo(&f);
    rules(
        &f,
        &format!(r#"{{"isolation": "worktree", "copyIn": ["env.local"], "prepare": "{PREPARE}"}}"#),
    );
    worktree_made(&f);
    let wt = f.project.join(".nightshift/worktrees/9f2c40ab77e51d63");
    assert_eq!(
        crate::support::read_record(wt.join("env.local"))
            .ok()
            .as_deref(),
        Some("SECRET=1\n")
    );
    assert_eq!(
        crate::support::read_record(wt.join("prepared.txt"))
            .ok()
            .as_deref(),
        Some("prepared")
    );
    let record = crate::support::read_record(
        f.project
            .join(".nightshift/shifts/night/runtime/shift-worktree"),
    )
    .expect("the record");
    assert!(record.contains("shift=9f2c40ab77e51d63\n") && record.contains("branch=shift/"));
}

#[test]
fn the_snapshot_phase_matches_the_shell() {
    let normal = |t: &str| {
        let t = normal(t);
        Regex::new(r"\b[0-9a-f]{64}\b|\b[0-9a-f]{16}\b|[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9:]{8}Z|id: [a-z][a-z0-9]{3} |-[a-z][a-z0-9]{3}\.md|(?m)^item\t[a-z][a-z0-9]{3}\t")
            .expect("compiles")
            .replace_all(&t, "<new>")
            .into_owned()
    };
    let snap: &'static [&'static str] = &["--phase", "snapshot"];
    let open = |f: &Fixture| {
        f.file("state-version", "5\n");
        f.file(
            "shifts/night/punch-list.md",
            "# Punch List — night\n\n## Shift contract\n\nWork it.\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n- [ ] **2. Two.**\n",
        );
        f.file("shifts/night/runtime/deadline", "1797003600\n");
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
            f.file("state-version", "5\n");
            f.file(
                "shifts/night/punch-list.md",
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
            f.file("shifts/night/runtime/shift-policy.json", POLICY);
            f.file(
                "shifts/night/runtime/.list-seen",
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
            f.file("state-version", "5\n");
            f.file(
                "shifts/night/punch-list.md",
                "# Punch List — night\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n",
            );
            f.file("shifts/night/runtime/.shift-armed", "");
            f.file(
                "shifts/night/runtime/.shift-session",
                &format!("{sid}\n/t.jsonl\n\n\n{host}\n"),
            );
            f.file(
                "shifts/night/runtime/.shift-lease",
                "sid\nclaude\n1\n\n\n\n",
            );
        }
    };
    let uuid = "0199f0a1-1c2b-7d3e-8f40-a1b2c3d4e5f6";
    // A bind that passes logs the start too, which only the core does.
    let logged = |sid: &'static str, host: &'static str| {
        move |f: &Fixture| {
            session(sid, host)(f);
            f.file("shifts/night/runtime/shift-log.md", "# Shift Log\n");
        }
    };
    let but_the_start = |t: &str| {
        normal(t)
            .split_inclusive('\n')
            .filter(|l| !l.contains(" · shift started ("))
            .collect()
    };
    for (name, sid, host) in [
        ("bind-claude", "abc", "claude"),
        ("bind-codex", uuid, "codex"),
        ("bind-codex-missing", "", "codex"),
    ] {
        let site = logged(sid, host);
        compare_writes_as("start-preflight", name, site, args(bind), &but_the_start);
    }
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
                "runtime/hook-copies",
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
fn a_start_that_binds_is_in_the_shift_log_once_with_its_time() {
    let f = Fixture::new("bind-logged");
    f.file("state-version", "5\n");
    f.file(
        "shifts/night/punch-list.md",
        "# Punch List — night\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n",
    );
    f.file("shifts/night/runtime/.shift-armed", "");
    f.file(
        "shifts/night/runtime/.shift-session",
        "abc\n/t.jsonl\n\n\ncursor\n",
    );
    for phase in [&["--phase", "bind", "--dry-run"][..], &["--phase", "bind"]] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
        command
            .arg("start-preflight")
            .args(phase)
            .arg("--project")
            .arg(&f.project)
            .env_remove("NIGHTSHIFT_SHIFT");
        crate::support::without_conversation_ids(&mut command);
        let out = command.output().expect("ns runs");
        assert!(out.status.success(), "{out:?}");
    }
    let log = f
        .project
        .join(".nightshift/shifts/night/runtime/shift-log.md");
    let log = crate::support::read_record(log).expect("the shift log");
    let started =
        Regex::new(r"(?m)^\d{4}-\d\d-\d\d \d\d:\d\d:\d\d \(UTC[^)]*\) · shift started \(cursor\)$")
            .expect("compiles");
    assert_eq!(started.find_iter(&log).count(), 1, "{log}");
}

#[test]
fn two_copies_answering_refuse_the_bind_and_take_the_start_back() {
    let f = Fixture::new("bind-two");
    f.file("state-version", "5\n");
    f.file(
        "shifts/night/punch-list.md",
        "# Punch List — night\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n",
    );
    f.file("shifts/night/runtime/.shift-armed", "");
    f.file(
        "shifts/night/runtime/.shift-session",
        "abc\n/t.jsonl\n\n\nclaude\n",
    );
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("after the epoch")
        .as_secs();
    f.file(
        "runtime/hook-copies",
        &format!("{now}\tclaude\tabc\t/x/one\t0.55.0\n{now}\tclaude\tabc\t/x/two\t0.54.0\n"),
    );
    let out = Command::new(env!("CARGO_BIN_EXE_ns"))
        .arg("start-preflight")
        .args(args(&["--phase", "bind"])(&f.project))
        .env_remove("NIGHTSHIFT_SHIFT")
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR")
        .output()
        .expect("ns runs");
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert!(text.contains("refuse copies 2 Nightshift copies answer this claude session: /x/one (0.55.0) and /x/two (0.54.0)"), "{text}");
    assert!(!f
        .project
        .join(".nightshift/shifts/night/runtime/.shift-armed")
        .exists());
}

/// Cursor loads the copy installed for Claude Code beside its own, and the two share each event.
/// Two copies installed for Cursor do not.
#[test]
fn cursor_binds_with_the_claude_copy_beside_its_own_and_not_with_two_of_its_own() {
    let own = ".cursor/plugins/cache/market/nightshift/one";
    for (name, other, binds) in [
        ("bind-shared", ".claude/plugins/cache/nightshift/one", true),
        ("bind-clash", ".cursor/plugins/local/nightshift", false),
    ] {
        let f = Fixture::new(name);
        f.file("state-version", "5\n");
        f.file(
            "shifts/night/punch-list.md",
            "# Punch List — night\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n",
        );
        f.file("shifts/night/runtime/.shift-armed", "");
        f.file(
            "shifts/night/runtime/.shift-session",
            "abc\n/t.jsonl\n\n\ncursor\n",
        );
        let home = f.project.join("home");
        let rows: Vec<String> = [own, other]
            .iter()
            .map(|copy| {
                let root = home.join(copy);
                std::fs::create_dir_all(&root).expect("a plugin copy");
                let root = root.canonicalize().expect("the copy's folder");
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .expect("after the epoch")
                    .as_secs();
                format!("{now}\tcursor\tabc\t{}\t0.76.0\n", root.display())
            })
            .collect();
        f.file("runtime/hook-copies", &rows.concat());
        let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
        command
            .args(["start-preflight", "--phase", "bind", "--project"])
            .arg(&f.project)
            .env_remove("NIGHTSHIFT_SHIFT")
            .env("HOME", &home)
            .env("USERPROFILE", &home);
        crate::support::without_conversation_ids(&mut command);
        let out = command.output().expect("ns runs");
        let text = String::from_utf8_lossy(&out.stdout);
        assert_eq!(out.status.success(), binds, "{text}");
        let armed = f
            .project
            .join(".nightshift/shifts/night/runtime/.shift-armed");
        assert_eq!(armed.exists(), binds, "{text}");
    }
}

const TEMPLATE: &str =
    include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json");

fn pf_normal(t: &str) -> String {
    let t = normal(t);
    Regex::new(r"shift-policy\.[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{6}(-[0-9]+)?\.json|usage-[0-9]{8}T[0-9]{6}Z|\b1[0-9]{9}\b")
        .expect("compiles")
        .replace_all(&t, "<stamp>")
        .into_owned()
}

/// A site that is its own repository, with the shipped rules and one open item.
fn pf_site(f: &Fixture) {
    repo(f);
    f.file("rules.json", TEMPLATE);
}

fn pf(name: &str, build: impl Fn(&Fixture), extra: &'static [&'static str]) {
    let mut flags = vec!["--phase", "preflight"];
    flags.extend_from_slice(extra);
    let flags: &'static [&'static str] = Box::leak(flags.into_boxed_slice());
    compare_writes_as("start-preflight", name, build, args(flags), &pf_normal);
}

#[test]
fn the_preflight_phase_matches_the_shell() {
    pf("pf-fresh", pf_site, &[]);
    pf("pf-dry", pf_site, &["--dry-run"]);
    pf("pf-no-rules", repo, &[]);
    pf("pf-no-rules-dry", repo, &["--dry-run"]);
    pf(
        "pf-bad-rules",
        |f| {
            repo(f);
            f.file("rules.json", "{not json");
        },
        &[],
    );
    pf(
        "pf-legacy",
        |f| {
            pf_site(f);
            f.file("state-version", "2\n");
        },
        &[],
    );
    pf(
        "pf-plan-room",
        |f| {
            pf_site(f);
            f.file("staging/.plan-room", "\nclaude\n1797000000\n");
        },
        &[],
    );
    pf(
        "pf-several-runs",
        |f| {
            pf_site(f);
            f.file(
                "shifts/day/punch-list.md",
                "# Punch List — day\n\n## Items\n\n- [ ] **1. Day.** <!-- id: dd11 -->\n",
            );
        },
        &[],
    );
}

#[test]
fn the_preflight_reads_tonights_policy_and_work_as_the_shell_does() {
    pf(
        "pf-malformed-policy",
        |f| {
            pf_site(f);
            f.file(
                "shifts/night/runtime/shift-policy.json",
                "{\"schemaVersion\": 2}\n",
            );
        },
        &[],
    );
    pf(
        "pf-replay",
        |f| {
            pf_site(f);
            f.file("archive/2026-12-01/.shift-id", "9f2c40ab77e51d63\n");
            f.file("archive/2026-12-01/runtime/shift-policy.json", POLICY);
        },
        &[],
    );
    pf(
        "pf-open-ended",
        |f| {
            pf_site(f);
            std::fs::remove_file(
                f.project
                    .join(".nightshift/shifts/night/runtime/shift-policy.json"),
            )
            .expect("the policy goes");
            f.file("shifts/night/punch-list.md", "# Punch List — night\n\n## Items\n\n- [ ] **1. Walk.** <!-- id: aa11 -->\n  - Ending: open-ended\n");
        },
        &[],
    );
    pf(
        "pf-staged",
        |f| {
            pf_site(f);
            f.file(
                "shifts/night/punch-list.md",
                "# Punch List — night\n\n## Items\n\n- [x] **1. One.** <!-- id: aa11 -->\n",
            );
            f.file(
                "staging/work-orders.md",
                "## Work order\n\n- [ ] **Order.**\n",
            );
            f.file(
                "staging/drafting-table.md",
                "- [ ] **Example.**\n\n---\n\n- [ ] **Draft.**\n- [ ] **Draft two.**\n",
            );
            f.file(
                "plans/next/punch-list.md",
                "# Punch List — next\n\n## Items\n\n- [ ] **1. Next.**\n",
            );
        },
        &[],
    );
    pf(
        "pf-provision",
        |f| {
            pf_site(f);
            f.file("shifts/night/runtime/provision-transaction.json", r#"{"stage":"apply","capabilityId":"c","baseline":{"a.txt":{"existed":true,"digest":"0000","content":"aGkK"}}}"#);
        },
        &[],
    );
    pf(
        "pf-gates",
        |f| {
            pf_site(f);
            f.file(
                "rules.json",
                &TEMPLATE.replacen('{', "{\n  \"baselineGates\": true,", 1),
            );
            f.file("shifts/night/punch-list.md", "# Punch List — night\n\n## Gates\n\n- `true`\n- `exit 3`\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n");
        },
        &[],
    );
}

#[test]
fn the_preflight_resets_as_the_shell_does() {
    pf(
        "pf-paused-deadline",
        |f| {
            pf_site(f);
            f.file("shifts/night/runtime/STOP", "deadline\n");
            f.file("shifts/night/runtime/deadline", "1000000000\n");
        },
        &[],
    );
    pf(
        "pf-finished",
        |f| {
            pf_site(f);
            f.file(
                "shifts/night/punch-list.md",
                "# Punch List — night\n\n## Items\n\n- [x] **1. One.** <!-- id: aa11 -->\n",
            );
            f.file("shifts/night/runtime/.ended", "shiftId=9f2c40ab77e51d63\n");
        },
        &[],
    );
    pf(
        "pf-continued",
        |f| {
            pf_site(f);
            std::fs::remove_file(
                f.project
                    .join(".nightshift/shifts/night/runtime/shift-policy.json"),
            )
            .expect("the policy goes");
            f.file(
                "shifts/night/runtime/.ended",
                "shiftId=9f2c40ab77e51d63\narchiveFolder=2026-12-11\n",
            );
            f.file("archive/2026-12-11/.shift-id", "9f2c40ab77e51d63\n");
            f.file("archive/2026-12-11/runtime/shift-policy.json", POLICY);
            f.file(
                "shifts/night/runtime/usage/marks.tsv",
                "1797000000\tarm\t\t\t\n",
            );
            f.file("shifts/night/runtime/.pulse", "1797000500 working\n");
            f.file("shifts/night/runtime/.shift-armed", "");
        },
        &[],
    );
    pf(
        "pf-set-aside",
        |f| {
            pf_site(f);
            f.file("shifts/night/punch-list.md", "# Punch List — night\n\n## Items\n\n- [x] **1. One.** <!-- id: aa11 -->\n- [ ] **2. Two.** <!-- id: bb22 -->\n");
            f.file(
                "shifts/night/runtime/usage/marks.tsv",
                "1797000000\tarm\t\t\t\n",
            );
        },
        &[],
    );
}

/// The preflight's exit code and lines for a shift whose project rules give the claude host the
/// tool selection `claude`, once `more` has written what else the case needs.
fn preflight_with(
    name: &str,
    claude: serde_json::Value,
    more: impl Fn(&Fixture),
) -> (Option<i32>, String) {
    let f = Fixture::new(name);
    repo(&f);
    let mut shared: serde_json::Value =
        serde_json::from_str(TEMPLATE).expect("the template parses");
    shared["agents"]["toolSelection"]["claude"] = claude;
    f.file("rules.json", &shared.to_string());
    more(&f);
    let out = Command::new(env!("CARGO_BIN_EXE_ns"))
        .arg("start-preflight")
        .args(args(&["--phase", "preflight"])(&f.project))
        .env_remove("NIGHTSHIFT_SHIFT")
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR")
        .output()
        .expect("ns runs");
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    )
}

#[test]
fn a_tool_selection_that_is_on_is_refused_when_its_list_leaves_out_a_needed_tool() {
    let (code, said) = preflight_with(
        "pf-tools-short",
        serde_json::json!({ "enabled": true, "tools": ["Bash", "Read"] }),
        |_| {},
    );
    assert_eq!(code, Some(1), "{said}");
    assert!(
        said.lines().any(|l| l == "refuse rules agents.toolSelection.claude.tools leaves out Skill, PowerShell, which a worker on the claude host cannot run without"),
        "{said}"
    );
    let repair = |said: &str| {
        said.lines()
            .find(|l| l.starts_with("repair add Skill, ") && l.contains(" to the list in "))
            .map_or_else(|| panic!("no repair line\n{said}"), str::to_owned)
    };
    // A path on Windows mixes both separators, so it is read with one.
    let in_shift = |line: String| line.replace('\\', "/").contains("shifts/night/");
    assert!(
        repair(&said).ends_with("rules.json, then run this again") && !in_shift(repair(&said)),
        "{said}"
    );
    let (code, said) = preflight_with(
        "pf-tools-off",
        serde_json::json!({ "enabled": false, "tools": ["Bash"] }),
        |_| {},
    );
    assert!(said.lines().any(|l| l == "ok rules readable"), "{said}");
    assert!(!said.contains("agents.toolSelection"), "{said}");
    assert_eq!(code, Some(0), "{said}");

    // The repair names the file that states the list in force, which a list in a narrower file
    // would replace whole; with no list stated, the narrowest file that states the host's entry.
    for (name, project, own, tools, in_own) in [
        (
            "pf-tools-turned-on",
            serde_json::json!({ "enabled": false, "tools": ["Bash"] }),
            r#"{"agents": {"toolSelection": {"claude": {"enabled": true}}}}"#,
            "Skill, PowerShell",
            false,
        ),
        (
            "pf-tools-own-list",
            serde_json::json!({ "enabled": false, "tools": ["Skill", "Bash", "PowerShell"] }),
            r#"{"agents": {"toolSelection": {"claude": {"enabled": true, "tools": ["Bash"]}}}}"#,
            "Skill, PowerShell",
            true,
        ),
        (
            "pf-tools-unlisted",
            serde_json::json!({ "enabled": false }),
            r#"{"agents": {"toolSelection": {"claude": {"enabled": true}}}}"#,
            "Skill, Bash, PowerShell",
            true,
        ),
    ] {
        let (code, said) = preflight_with(name, project, |f| {
            f.file("shifts/night/rules.json", own);
        });
        assert_eq!(code, Some(1), "{name}\n{said}");
        let line = repair(&said);
        assert!(
            line.starts_with(&format!("repair add {tools} to the list in "))
                && in_shift(line.clone()) == in_own
                && line.ends_with("rules.json, then run this again"),
            "{name}\n{said}"
        );
    }
}

#[test]
fn an_earlier_layout_is_refused_with_its_migration_and_nothing_else() {
    let f = Fixture::new("pf-older-rules");
    f.file("state-version", "3\n");
    f.file("rules.json", "{ \"runs\": { \"layout\": \"name\" } }\n");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_ns"))
        .args(["start-preflight", "--host", "claude", "--project"])
        .arg(&f.project)
        .env_remove("NIGHTSHIFT_SHIFT")
        .env_remove("CLAUDE_PROJECT_DIR")
        .output()
        .expect("ns runs");
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert_eq!(out.status.code(), Some(1), "{said}");
    let refused: Vec<_> = said.lines().filter(|l| l.starts_with("refuse ")).collect();
    assert_eq!(refused.len(), 1, "{said}");
    assert!(refused[0].contains("ns migrate-state --apply"), "{said}");
    assert!(!said.contains("rules.json"), "{said}");
}

#[test]
fn a_list_that_cannot_be_read_is_not_started_as_an_empty_one() {
    let f = Fixture::new("pf-damaged-list");
    pf_site(&f);
    f.file("shifts/night/punch-list.md", "");
    let item = f
        .project
        .join(".nightshift/shifts/night/items/01-caf-aa11.md");
    std::fs::create_dir_all(item.parent().expect("a folder")).expect("the items' folder");
    let damaged = b"# 1. Caf\xe9.\n\n- [ ] Done <!-- id: aa11 -->\n";
    std::fs::write(&item, damaged).expect("the damaged item");
    let (out, err, code) = native(&f, "start-preflight", &["--host", "claude"]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(
        out.contains("night/contract.md cannot be read: items/01-caf-aa11.md: line 1"),
        "{out}"
    );
    assert!(!out.contains("punch-list empty"), "{out}");
    let (status, err, code) = native(&f, "status", &[]);
    assert_eq!(code, 0, "{status}{err}");
    assert!(status.contains("open=1 ticked=0"), "{status}");
    assert_eq!(std::fs::read(&item).expect("the item"), damaged);
}

#[test]
fn a_budget_that_sets_no_limit_is_told_before_the_shift_starts() {
    let f = Fixture::new("pf-budget");
    pf_site(&f);
    f.file(
        "shifts/night/punch-list.md",
        "# Punch List — night\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n  - Budget: 2 hours\n- [ ] **2. Two.** <!-- id: bb22 -->\n  - Budget: hard 2h\n- [x] **3. Three.** <!-- id: cc33 -->\n  - Budget: 2 hours\n",
    );
    let (out, err, code) = native(&f, "start-preflight", &["--host", "claude"]);
    assert_eq!(code, 0, "{out}{err}");
    let told: Vec<&str> = out.lines().filter(|l| l.contains(" budget ")).collect();
    assert_eq!(told.len(), 1, "{out}");
    assert!(
        told[0].starts_with("warn budget 1. One. sets no limit: \"2 hours\""),
        "{told:?}"
    );
}

#[test]
fn changes_waiting_on_the_current_layout_are_named_and_the_shift_starts() {
    let f = Fixture::new("pf-filed-list");
    pf_site(&f);
    f.file(
        "archive/2026-01-08-day/punch-list.md",
        "# Punch List — Day\n\n## Items\n\n- [x] **1. One.** <!-- id: ab12 -->\n",
    );
    f.file(
        "archive/2026-01-08-day/inbox/parking-lot.md",
        "# Parking lot\n\n---\n\n- 2026-01-05 — Keep the old name? — answered by Ada, 2026-01-06: yes\n",
    );
    let start = || {
        let (out, err, code) = native(&f, "start-preflight", &["--host", "claude"]);
        assert_eq!(code, 0, "{out}{err}");
        out.lines()
            .filter(|line| line.contains("migrat"))
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };

    let said = start();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].starts_with("warn migration "), "{said:?}");
    assert!(said[0].contains("ns migrate-state --apply"), "{said:?}");

    let (out, err, code) = native(&f, "migrate-state", &["--apply"]);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(start(), Vec::<String>::new());
}

/// A guard whose setting it cannot work with would be off for the whole night, or refuse every
/// command, so Start names the setting.
#[test]
fn a_guard_setting_that_cannot_be_used_is_refused_at_start() {
    for (value, why) in [
        (
            r#"["rm -rf", "git push"]"#,
            "forbiddenCommands is not one text",
        ),
        (r#""rm (""#, "forbiddenCommands is not a valid extended"),
    ] {
        let f = Fixture::new("pf-guard-setting");
        pf_site(&f);
        f.file(
            "rules.json",
            &format!("{{\"forbiddenCommands\": {value}}}\n"),
        );
        let (out, _, code) = native(&f, "start-preflight", &["--host", "claude"]);
        assert_eq!(code, 1, "{out}");
        assert!(out.contains(why), "{out}");
    }
}

/// Taken as 0, a word would leave the shift without a watchman and Start would call that ready.
#[test]
fn a_setting_of_another_kind_is_named_and_the_watchmans_is_refused() {
    let f = Fixture::new("pf-other-kind");
    pf_site(&f);
    f.file(
        "rules.json",
        r#"{"watchMinutes": "five", "stallMax": "never", "idleWindowMinutes": "10", "watchMinuets": 5,
            "agents": {"builder": {"host": "cluade"}, "reveiwer": {"host": "claude"}}}"#,
    );
    f.file("shifts/night/runtime/member-settings", "alice\n");
    f.file("settings/alice.json", r#"{"stallWarnEvery": "often"}"#);
    let (out, _, code) = native(&f, "start-preflight", &["--host", "claude"]);
    assert_eq!(code, 1, "{out}");
    let told = |verdict: &str, name: &str| {
        out.lines()
            .any(|l| l.starts_with(verdict) && l.contains(name))
    };
    assert!(told("refuse", "watchMinutes is five"), "{out}");
    assert!(told("warn", "stallMax takes"), "{out}");
    assert!(told("warn", "alice.json: stallWarnEvery takes"), "{out}");
    for name in ["watchMinuets", "cluade", "agents.reveiwer"] {
        assert!(told("warn", name), "{name}: {out}");
    }
    assert!(!told("warn", "idleWindowMinutes takes"), "{out}");
}

/// Records a command run with `sudo` left to another user, for example.
#[cfg(unix)]
#[test]
fn a_start_lock_that_cannot_be_written_is_not_told_as_another_start() {
    use std::os::unix::fs::PermissionsExt;

    let f = Fixture::new("pf-closed-lock");
    pf_site(&f);
    let folder = f.project.join(".nightshift/runtime/starting");
    std::fs::create_dir_all(&folder).expect("the folder");
    let mode = |bits| {
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(bits)).expect("its mode");
    };
    mode(0o555);
    let (out, _, code) = native(&f, "start-preflight", &["--host", "claude"]);
    mode(0o755);
    assert_eq!(code, 1, "{out}");
    assert!(!out.contains("another Start"), "{out}");
    assert!(out.contains("yours to write"), "{out}");
}
