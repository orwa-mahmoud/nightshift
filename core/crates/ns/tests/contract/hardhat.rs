//! The pre-tool guard answers as the shell's does: ordinary work passes, and the rules file, the
//! control files, the lease, forbidden commands, elevation categories, unreadable payloads, the
//! question tools, the plan room and a spent hard budget are refused in the shell's words; another
//! conversation and an unarmed site are left alone.

use std::path::Path;
use std::process::Command;

use regex::Regex;

use crate::support::{
    compare_hook, finish_native_hook, native_hook, start_native_hook, Fixture, HookCall,
};

fn normal(t: &str) -> String {
    let t = Regex::new(r"[0-9]{4}-[0-9]{2}-[0-9]{2} [0-9:]{5,8}( \(UTC[+-][0-9:]+\))?")
        .expect("compiles")
        .replace_all(t, "<time>");
    let t = Regex::new(r"\b1[0-9]{9}\b")
        .expect("compiles")
        .replace_all(&t, "<epoch>");
    // A lease nonce carries its writer's process id.
    Regex::new(r"(?m)^[0-9]+$")
        .expect("compiles")
        .replace_all(&t, "<n>")
        .into_owned()
}

fn claude(project: &Path) -> Vec<(String, String)> {
    vec![("CLAUDE_PROJECT_DIR".into(), project.display().to_string())]
}

const RULES: &str = r#"{"forbiddenCommands":"git .*push","toolDeny":{"AskUserQuestion":"BLOCKED: park the question instead.","WebFetch":""}}"#;

const PUNCH: &str =
    "# Punch List — night\n\n## Items\n\n- [ ] **1. Open one.** <!-- id: aa11 -->\n";

/// An armed run owned by conversation `s1`.
fn armed(f: &Fixture) {
    f.file("state-version", "5\n");
    f.file("rules.json", RULES);
    f.file("shifts/night/punch-list.md", PUNCH);
    f.file("shifts/night/runtime/.shift-armed", "");
    f.file("shifts/night/runtime/.shift-session", "s1\n\n\n\nclaude\n");
    f.file(
        "shifts/night/inbox/parking-lot.md",
        "# Parking lot\n\n---\n",
    );
}

fn bash(session: &str, command: &str) -> String {
    serde_json::json!({"session_id": session, "tool_name": "Bash", "tool_input": {"command": command}, "cwd": "<project>"})
        .to_string()
}

fn case(name: &str, build: impl Fn(&Fixture), payload: &str) {
    let env = claude;
    compare_hook(
        name,
        build,
        &HookCall {
            host: "claude",
            hook: "hardhat",
            payload,
            env: &env,
        },
        &normal,
    );
}

#[test]
fn ordinary_work_passes() {
    case("hh-ls", armed, &bash("s1", "ls -la"));
    case(
        "hh-lease-ls",
        armed,
        &bash("s1", "ls -la .nightshift/shifts/night/runtime/.shift-lease"),
    );
    case(
        "hh-parking-note",
        armed,
        &bash(
            "s1",
            "echo '- a note' >> .nightshift/shifts/night/inbox/parking-lot.md",
        ),
    );
    case(
        "hh-webfetch",
        armed,
        r#"{"session_id":"s1","tool_name":"WebFetch","tool_input":{"url":"https://example.com"}}"#,
    );
    case(
        "hh-unarmed",
        |f| f.file("state-version", "5\n"),
        &bash("s1", "rm -rf .nightshift"),
    );
    case(
        "hh-other-session",
        armed,
        &bash("s2", "echo x > .nightshift/rules.json"),
    );
}

#[test]
fn the_folder_that_holds_the_shifts_is_refused_whatever_the_layout_names_it() {
    // Layout 3 keeps the shifts in `runs`, and their runtime files in `run`.
    for (version, shifts, runtime) in [(3, "runs", "run"), (4, "shifts", "runtime")] {
        let f = Fixture::new(&format!("shifts-folder-{version}"));
        f.file("state-version", &format!("{version}\n"));
        f.file(&format!("{shifts}/night/punch-list.md"), PUNCH);
        f.file(&format!("{shifts}/night/{runtime}/.shift-armed"), "");
        f.file(
            &format!("{shifts}/night/{runtime}/.shift-session"),
            "s1\n\n\n\nclaude\n",
        );
        let refused = |command: &str| {
            let payload = bash("s1", command);
            let call = HookCall {
                host: "claude",
                hook: "hardhat",
                payload: &payload,
                env: &claude,
            };
            native_hook(&f, &call).0.contains("BLOCKED")
        };
        for command in [
            format!("rm -rf .nightshift/{shifts}"),
            format!("mv .nightshift/{shifts} old"),
            format!("cd .nightshift && rm -rf {shifts}"),
            format!("cd .nightshift && rm -rf {shifts}/night"),
            format!("rm -rf .nightshift/{shifts}/night/{runtime}"),
        ] {
            assert!(refused(&command), "layout {version}: {command}");
        }
        for command in [
            format!("rm -rf {shifts} src/{shifts}/old"),
            format!("ls .nightshift/{shifts}"),
            format!("cd .nightshift/worktrees/aa11 && rm -rf {shifts}"),
        ] {
            assert!(!refused(&command), "layout {version}: {command}");
        }
    }
}

#[test]
fn protected_files_are_refused() {
    case(
        "hh-rules-redirect",
        armed,
        &bash("s1", "echo '{}' > .nightshift/rules.json"),
    );
    case(
        "hh-control-delete",
        armed,
        &bash("s1", "rm .nightshift/shifts/night/runtime/.shift-armed"),
    );
    case(
        "hh-control-stop",
        armed,
        &bash("s1", "touch .nightshift/shifts/night/STOP"),
    );
    case(
        "hh-punch-delete",
        armed,
        &bash("s1", "rm .nightshift/shifts/night/contract.md"),
    );
    case(
        "hh-lease-read",
        armed,
        &bash("s1", "cat .nightshift/shifts/night/runtime/.shift-lease"),
    );
    case(
        "hh-write-rules",
        armed,
        r#"{"session_id":"s1","tool_name":"Write","tool_input":{"file_path":"<project>/.nightshift/rules.json","content":"{}"}}"#,
    );
    case("hh-not-json", armed, "this is not json");
}

#[test]
fn owner_rules_refuse_commands_and_tools() {
    case("hh-forbidden", armed, &bash("s1", "git push origin main"));
    case(
        "hh-forbidden-in-message",
        armed,
        &bash("s1", "git commit -m 'later: git push'"),
    );
    case(
        "hh-elevation",
        armed,
        &bash("s1", "sudo apt-get install jq"),
    );
    case(
        "hh-question",
        armed,
        r#"{"session_id":"s1","tool_name":"AskUserQuestion","tool_input":{"questions":[]}}"#,
    );
    let no_entry = |f: &Fixture| {
        armed(f);
        f.file("rules.json", r#"{"toolDeny":{}}"#);
    };
    case(
        "hh-question-missing",
        no_entry,
        r#"{"session_id":"s1","tool_name":"AskUserQuestion","tool_input":{}}"#,
    );
}

/// A shift with every box ticked that the clock-out gate still holds keeps the owner's rules, as
/// its agent works on; once its receipt is written the shift is done and they lift.
#[test]
fn the_owners_rules_hold_until_a_done_shift_is_let_go() {
    let held = |f: &Fixture| {
        armed(f);
        f.file(
            "shifts/night/punch-list.md",
            "# Punch List — night\n\n## Items\n\n- [x] **1. Done.** <!-- id: aa11 -->\n",
        );
    };
    let finished = |f: &Fixture| {
        held(f);
        f.file(
            "shifts/night/receipts/01-done-aa11.md",
            "# 1. Done.\n\nShipped the one item.\n",
        );
    };
    case("hh-held-at-done", held, &bash("s1", "git push origin main"));
    case("hh-done", finished, &bash("s1", "git push origin main"));
}

#[test]
fn the_binding_probe_claims_the_shift() {
    let fresh = |f: &Fixture| {
        armed(f);
        crate::support::clean(
            &f.project
                .join(".nightshift/shifts/night/runtime/.shift-session"),
        );
    };
    case(
        "hh-probe-claims",
        fresh,
        &bash("s1", ": nightshift-binding-probe"),
    );
    case(
        "hh-probe-lost",
        armed,
        &bash("s2", ": nightshift-binding-probe"),
    );
}

#[test]
fn a_spent_hard_budget_leaves_only_wrap_up() {
    let spent = |f: &Fixture| {
        armed(f);
        f.file(
            "shifts/night/runtime/budget.tsv",
            "1. Open one.\thard\t1700000000\taa11\n",
        );
    };
    case("hh-budget-refuses", spent, &bash("s1", "rm -rf build"));
    case(
        "hh-budget-allows",
        spent,
        &bash("s1", "git status && git add -A && git commit -m wip"),
    );
}

#[test]
fn the_plan_room_holds_its_conversation() {
    let room = |f: &Fixture| {
        f.file("state-version", "5\n");
        f.file("runtime/plan-room", "s1\nclaude\n1797000000\n");
    };
    case(
        "hh-room-edit",
        room,
        r#"{"session_id":"s1","tool_name":"Edit","tool_input":{"file_path":"<project>/src/main.rs","old_string":"a","new_string":"b"}}"#,
    );
    case("hh-room-commit", room, &bash("s1", "git commit -m plan"));
    case("hh-room-read", room, &bash("s1", "cat README.md"));
    case(
        "hh-room-marker",
        room,
        &bash("s1", "rm .nightshift/runtime/plan-room"),
    );
    let unbound = |f: &Fixture| {
        f.file("state-version", "5\n");
        f.file("runtime/plan-room", "\nclaude\n1797000000\n");
    };
    case(
        "hh-room-probe",
        unbound,
        &bash("s1", ": nightshift-plan-probe"),
    );
}

#[test]
fn commit_guards_read_the_commit_git_would_make() {
    let repo = |f: &Fixture| {
        armed(f);
        f.file("rules.json", r#"{"expectedEmail":"owner@example.com","neverCommitPatterns":"SECRET_TOKEN","protectedDirs":"vendor"}"#);
        let git = |a: &[&str]| {
            let ok = Command::new("git")
                .args(a)
                .current_dir(&f.project)
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .output()
                .expect("git runs")
                .status
                .success();
            assert!(ok, "git {a:?}");
        };
        git(&["init", "-q"]);
        git(&["config", "user.email", "someone@example.com"]);
        std::fs::create_dir_all(f.project.join("vendor")).expect("folder");
        std::fs::write(f.project.join("vendor/lib.txt"), "x\n").expect("file");
        std::fs::write(f.project.join("app.txt"), "SECRET_TOKEN=1\n").expect("file");
    };
    case("hh-email", repo, &bash("s1", "git commit -m wip"));
    case(
        "hh-protected-add",
        repo,
        &bash("s1", "git add vendor/lib.txt"),
    );
}

/// What the guard answers to `command` in the shift's conversation; empty when it lets it run.
fn answer(f: &Fixture, command: &str) -> String {
    said(f, &bash("s1", command))
}

fn said(f: &Fixture, payload: &str) -> String {
    let env = claude;
    let call = HookCall {
        host: "claude",
        hook: "hardhat",
        payload,
        env: &env,
    };
    native_hook(f, &call).0
}

#[test]
fn a_powershell_command_is_held_to_the_same_rules() {
    let f = Fixture::new("hh powershell");
    armed(&f);
    f.file(
        "rules.json",
        r#"{"forbiddenCommands":"git push","protectedDirs":"vendor"}"#,
    );
    let init = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&f.project)
        .output();
    assert!(init.expect("git runs").status.success());
    for folder in ["vendor", "src"] {
        std::fs::create_dir_all(f.project.join(folder)).expect("folder");
        std::fs::write(f.project.join(folder).join("a.txt"), "x").expect("file");
    }
    let run = |command: &str| {
        said(
            &f,
            &bash("s1", command).replace("\"Bash\"", "\"PowerShell\""),
        )
    };
    for passes in [
        r"git add src\a.txt; git commit -m 'plant roses'",
        "Write-Host 'git push comes last'",
        "@'\nthen git push\n'@ | Set-Content docs\\deploy.md",
        "git commit -m @'\nfix: roses\n\nno git push\n'@",
        "Remove-Item -Recurse -Force .\\build",
        r"Get-Content .nightshift\punch-list.md",
    ] {
        assert_eq!(run(passes), "", "{passes}");
    }
    for refused in [
        "Write-Host hi; git push",
        r"git add vendor\a.txt",
        r"Remove-Item -Recurse .nightshift",
        r"ri -Recurse -Force .\.nightshift",
        r#"remove-item -LiteralPath ".nightshift\shifts\night\runtime\.shift-armed""#,
        r"'{}' | Set-Content .nightshift\rules.json",
    ] {
        assert!(run(refused).contains("BLOCKED"), "{refused}");
    }
}

#[test]
fn a_git_clean_leaves_the_records_there() {
    let f = Fixture::new("hh git clean");
    armed(&f);
    let git = |at: &std::path::Path, a: &[&str]| {
        let ran = Command::new("git").args(a).current_dir(at).output();
        assert!(ran.expect("git runs").status.success(), "git {a:?}");
    };
    std::fs::write(f.project.join(".gitignore"), "/.nightshift/\nbuild/\n").expect("file");
    let checkout = f.project.join(".nightshift/worktrees/one");
    for folder in [&f.project.join("build"), &f.project.join("src"), &checkout] {
        std::fs::create_dir_all(folder).expect("folder");
        std::fs::write(folder.join("made.txt"), "x").expect("file");
    }
    git(&f.project, &["init", "-q"]);
    git(&checkout, &["init", "-q"]);
    for passes in [
        "git clean -fd",
        "git clean -ndx",
        "git clean -fdx -- build",
        "git clean -fdxq -e .nightshift",
        "cd src && git clean -fdx",
        "cd .nightshift/worktrees/one && git clean -fdx",
        "git stash -u",
        "git stash pop",
    ] {
        assert_eq!(answer(&f, passes), "", "{passes}");
    }
    for refused in [
        "git clean -fdx",
        "git clean -ffdxq && npm install",
        "git clean -fXd",
        "git -C src clean -fdx ..",
        "git stash --all",
        "git stash push -a -m wip",
    ] {
        let said = answer(&f, refused);
        assert!(
            said.contains("where the project keeps the records"),
            "{refused}: {said}"
        );
    }
}

#[test]
fn a_git_write_is_judged_by_all_that_its_command_stages() {
    let f = Fixture::new("hh git writes");
    armed(&f);
    f.file("rules.json", r#"{"forbiddenCommands":"git push","neverCommitPatterns":"SECRET_TOKEN","protectedDirs":"vendor"}"#);
    let git = |a: &[&str]| {
        let ran = Command::new("git").args(a).current_dir(&f.project).output();
        assert!(ran.expect("git runs").status.success(), "git {a:?}");
    };
    git(&["init", "-q"]);
    for (path, text) in [
        ("vendor/lib.txt", "x\n"),
        ("src/key.txt", "SECRET_TOKEN=1\n"),
        ("src/my notes.md", "roses\n"),
    ] {
        let path = f.project.join(path);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("folder");
        std::fs::write(path, text).expect("file");
    }
    let at = f.project.display();
    for passes in [
        "git add 'src/my notes.md' && git commit -m 'plant roses' 2>&1 | tail -3".to_owned(),
        "cd src && git add 'my notes.md' && git commit -qm roses; git log -1".into(),
        format!("git -C \"{at}\" add \"src/my notes.md\""),
        "git commit -m \"$(cat <<'EOF'\nfix: say \"no git push\"\n\nBy: A <a@b>\nEOF\n)\"".into(),
        "git add src/key.txt; git reset -q src/key.txt; git commit -m x".into(),
        // A script the shell does not read leaves no call hidden, and no quote open.
        "python3 - <<'EOF'\ntext = '''the owner's rule'''\nEOF\ngit add 'src/my notes.md' && git commit -m 'plant roses'".into(),
    ] {
        assert_eq!(answer(&f, &passes), "", "{passes}");
    }
    for (refused, why) in [
        ("git add vendor/lib.txt && git commit -m x", "'vendor'"),
        ("git add -A && git commit -m x", "'vendor'"),
        ("cd vendor && git add lib.txt", "'vendor'"),
        ("git add src && git commit -m x", "never-commit"),
        ("git commit -m x src/key.txt", "never-commit"),
        (
            "python3 - <<'EOF'\ntext = '''the owner's rule'''\nEOF\ngit add src/key.txt && git commit -m 'feat: a key'",
            "never-commit",
        ),
        (
            "python3 - <<'EOF'\ntext = '''the owner's rule'''\nEOF\ngit add vendor/lib.txt",
            "'vendor'",
        ),
        // A shell handed its script through stdin runs it, so the write is still judged.
        (
            "bash - <<'EOF'\ngit add vendor/lib.txt\nEOF",
            "'vendor'",
        ),
        (
            "bash -s one <<'EOF'\ngit add vendor/lib.txt\nEOF",
            "'vendor'",
        ),
        (
            "bash -s node <<'EOF'\ngit add vendor/lib.txt\nEOF",
            "'vendor'",
        ),
        (
            "su node <<'EOF'\ngit add vendor/lib.txt\nEOF",
            "'vendor'",
        ),
        (
            "sudo bash -s python3 <<'EOF'\ngit add vendor/lib.txt\nEOF",
            "'vendor'",
        ),
        (
            "source /dev/stdin <<'EOF'\ngit add vendor/lib.txt\nEOF",
            "'vendor'",
        ),
        (
            "su deploy <<'EOF'\ngit add vendor/lib.txt\nEOF",
            "'vendor'",
        ),
        (
            "docker exec -i box bash <<'EOF'\ngit add vendor/lib.txt\nEOF",
            "'vendor'",
        ),
        (
            "echo x > new.md && git add new.md && git commit -m x",
            "new.md, which is not there yet",
        ),
        ("git commit --amend --no-edit", "--amend"),
    ] {
        let said = answer(&f, refused);
        assert!(said.contains(why), "{refused}: {said}");
    }
}

fn cursor_shift(f: &Fixture) {
    f.file("state-version", "5\n");
    f.file("rules.json", RULES);
    f.file("shifts/night/punch-list.md", PUNCH);
    f.file("shifts/night/runtime/.shift-armed", "");
    f.file("shifts/night/runtime/.shift-session", "c-1\n\n\n\ncursor\n");
}

fn install_copy(f: &Fixture, under: &str) {
    let root = f.project.join(".home").join(under).join("cache/nightshift");
    std::fs::create_dir_all(&root).expect("the copy's folder is made");
}

fn cursor_env(project: &Path) -> Vec<(String, String)> {
    vec![
        ("CURSOR_PROJECT_DIR".into(), project.display().to_string()),
        ("CLAUDE_PROJECT_DIR".into(), project.display().to_string()),
    ]
}

fn with_copy(project: &Path, under: &str) -> Vec<(String, String)> {
    let mut env = cursor_env(project);
    env.push((
        "NIGHTSHIFT_PLUGIN_ROOT".into(),
        project
            .join(".home")
            .join(under)
            .join("cache/nightshift")
            .display()
            .to_string(),
    ));
    env
}

fn claude_copy_env(project: &Path) -> Vec<(String, String)> {
    with_copy(project, ".claude/plugins")
}

fn cursor_copy_env(project: &Path) -> Vec<(String, String)> {
    with_copy(project, ".cursor/plugins")
}

fn cursor_shell(session: &str, command: &str, call: &str) -> String {
    serde_json::json!({
        "conversation_id": session,
        "tool_name": "Shell",
        "tool_input": {"command": command},
        "cwd": "<project>",
        "tool_use_id": call,
        "workspace_roots": ["<project>"]
    })
    .to_string()
}

fn claude_shell(session: &str, command: &str, call: &str) -> String {
    serde_json::json!({
        "session_id": session,
        "tool_name": "Bash",
        "tool_input": {"command": command},
        "cwd": "<project>",
        "tool_use_id": call
    })
    .to_string()
}

fn guarded(
    f: &Fixture,
    host: &str,
    payload: &str,
    env: &dyn Fn(&Path) -> Vec<(String, String)>,
) -> String {
    native_hook(
        f,
        &HookCall {
            host,
            hook: "hardhat",
            payload,
            env,
        },
    )
    .0
}

/// A Claude Code copy alone in Cursor still refuses a forbidden command, whether Cursor calls it
/// as Claude Code or as Cursor.
#[test]
fn a_claude_copy_alone_in_cursor_still_guards() {
    let f = Fixture::new("hh-claude-alone-cursor");
    cursor_shift(&f);
    install_copy(&f, ".claude/plugins");
    let as_claude = claude_shell("c-1", "git push origin main", "t-alone-claude");
    assert!(
        !guarded(&f, "claude", &as_claude, &claude_copy_env).is_empty(),
        "the Claude Code copy called as Claude Code let the command run"
    );
    let as_cursor = cursor_shell("c-1", "git push origin main", "t-alone-cursor");
    assert!(
        !guarded(&f, "cursor", &as_cursor, &claude_copy_env).is_empty(),
        "the Claude Code copy called as Cursor let the command run"
    );
}

/// When the Cursor copy and the Claude Code copy both fire for one event, both still refuse the
/// call, and a later different call is still refused.
#[test]
fn two_copies_in_cursor_do_one_event_once() {
    let f = Fixture::new("hh-two-copies-cursor");
    cursor_shift(&f);
    install_copy(&f, ".claude/plugins");
    install_copy(&f, ".cursor/plugins");
    let claude_first = claude_shell("c-1", "git push origin main", "t-same");
    assert!(
        !guarded(&f, "claude", &claude_first, &claude_copy_env).is_empty(),
        "the Claude Code copy let the command run"
    );
    let cursor_same = cursor_shell("c-1", "git push origin main", "t-same");
    assert!(
        !guarded(&f, "cursor", &cursor_same, &cursor_copy_env).is_empty(),
        "the Cursor copy let the same call run"
    );
    let later = claude_shell("c-1", "git push origin other", "t-later");
    assert!(
        !guarded(&f, "claude", &later, &claude_copy_env).is_empty(),
        "a later call was not guarded"
    );
}

fn hook_at_once(
    f: &Fixture,
    host: &str,
    hook: &str,
    payload: &str,
    env: &dyn Fn(&Path) -> Vec<(String, String)>,
) -> std::process::Child {
    start_native_hook(
        f,
        &HookCall {
            host,
            hook,
            payload,
            env,
        },
    )
}

/// Two copies answering one call at the same time both refuse it.
#[test]
fn two_copies_overlapping_on_one_call_both_refuse() {
    let f = Fixture::new("hh-two-copies-overlap-call");
    cursor_shift(&f);
    install_copy(&f, ".claude/plugins");
    install_copy(&f, ".cursor/plugins");
    let claude_payload = claude_shell("c-1", "git push origin main", "t-overlap");
    let cursor_payload = cursor_shell("c-1", "git push origin main", "t-overlap");
    let claude = hook_at_once(&f, "claude", "hardhat", &claude_payload, &claude_copy_env);
    let cursor = hook_at_once(&f, "cursor", "hardhat", &cursor_payload, &cursor_copy_env);
    let claude_said = finish_native_hook(claude).0;
    let cursor_said = finish_native_hook(cursor).0;
    assert!(
        !claude_said.is_empty(),
        "the Claude Code copy let the overlapping call run"
    );
    assert!(
        !cursor_said.is_empty(),
        "the Cursor copy let the overlapping call run"
    );
}

fn cursor_stop(session: &str, extra: &str) -> String {
    if extra.is_empty() {
        serde_json::json!({
            "conversation_id": session,
            "hook_event_name": "stop",
            "workspace_roots": ["<project>"]
        })
        .to_string()
    } else {
        serde_json::json!({
            "conversation_id": session,
            "hook_event_name": "stop",
            "status": extra,
            "workspace_roots": ["<project>"]
        })
        .to_string()
    }
}

/// Two copies answering one stop at the same time both hold it.
#[test]
fn two_copies_overlapping_on_one_stop_both_hold() {
    let f = Fixture::new("hh-two-copies-overlap-stop");
    cursor_shift(&f);
    install_copy(&f, ".claude/plugins");
    install_copy(&f, ".cursor/plugins");
    let payload = cursor_stop("c-1", "");
    let claude = hook_at_once(&f, "cursor", "clock-out-gate", &payload, &claude_copy_env);
    let cursor = hook_at_once(&f, "cursor", "clock-out-gate", &payload, &cursor_copy_env);
    let claude_said = finish_native_hook(claude).0;
    let cursor_said = finish_native_hook(cursor).0;
    assert!(
        !claude_said.is_empty(),
        "the Claude Code copy released the overlapping stop"
    );
    assert!(
        !cursor_said.is_empty(),
        "the Cursor copy released the overlapping stop"
    );
}

/// Two real stops right after each other are both held.
#[test]
fn two_stops_right_after_each_other_are_both_held() {
    let f = Fixture::new("hh-two-stops-held");
    cursor_shift(&f);
    install_copy(&f, ".cursor/plugins");
    let first = cursor_stop("c-1", "");
    let second = cursor_stop("c-1", "again");
    let first_said = native_hook(
        &f,
        &HookCall {
            host: "cursor",
            hook: "clock-out-gate",
            payload: &first,
            env: &cursor_copy_env,
        },
    )
    .0;
    let second_said = native_hook(
        &f,
        &HookCall {
            host: "cursor",
            hook: "clock-out-gate",
            payload: &second,
            env: &cursor_copy_env,
        },
    )
    .0;
    assert!(!first_said.is_empty(), "the first stop was released");
    assert!(!second_said.is_empty(), "the second stop was released");
}

/// A Cursor thought pulse still writes the pulse file after the parent hands it off.
#[test]
fn a_cursor_thought_pulse_still_writes() {
    let f = Fixture::new("hh-cursor-thought-pulse");
    cursor_shift(&f);
    install_copy(&f, ".cursor/plugins");
    let payload = serde_json::json!({
        "conversation_id": "c-1",
        "hook_event_name": "afterAgentThought",
        "workspace_roots": ["<project>"]
    })
    .to_string();
    native_hook(
        &f,
        &HookCall {
            host: "cursor",
            hook: "pulse",
            payload: &payload,
            env: &cursor_copy_env,
        },
    );
    let pulse = f
        .project
        .join(".nightshift/shifts/night/runtime/.shift-pulse");
    let mut written = String::new();
    for _ in 0..50 {
        if let Ok(text) = std::fs::read_to_string(&pulse) {
            if text.contains("c-1") {
                written = text;
                break;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(
        written.contains("c-1"),
        "the thought pulse was not written: {written}"
    );
}
