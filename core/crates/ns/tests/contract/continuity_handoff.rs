//! `ns continuity-handoff fence-check` reads the fence as the shell does: a dead holder fenced, a
//! live holder, a live second worker, no lease, a malformed session, an unknown host, a missing
//! state folder and the usage errors.

use std::path::Path;

use crate::support::{compare_writes_named, Fixture};

fn args(rest: &'static [&'static str]) -> impl Fn(&Path) -> Vec<String> {
    move |p| {
        let mut v = vec![
            "fence-check".to_owned(),
            "--project".to_owned(),
            p.display().to_string(),
        ];
        v.extend(rest.iter().map(|s| (*s).to_owned()));
        v
    }
}

fn site(f: &Fixture, lease_pid: &str, session_pid: &str, host: &str) {
    f.file("state-version", "5\n");
    f.file("shifts/night/punch-list.md", "## Items\n");
    f.file(
        "shifts/night/runtime/.shift-lease",
        &format!("sid-1\nclaude\n1\n\n{lease_pid}\n\n"),
    );
    f.file(
        "shifts/night/runtime/.shift-session",
        &format!("sid-1\n/t\n{session_pid}\n\n{host}\n"),
    );
}

fn case(name: &str, build: &dyn Fn(&Fixture), argv: impl Fn(&Path) -> Vec<String>) {
    compare_writes_named(
        "continuity-handoff",
        name,
        Some("night"),
        build,
        argv,
        &str::to_owned,
    );
}

#[test]
fn fence_check_reads_the_fence_as_the_shell_does() {
    let me = std::process::id().to_string();
    case("ch-dead", &|f| site(f, "999999", "", "claude"), args(&[]));
    case("ch-live", &|f| site(f, &me, "", "claude"), args(&[]));
    case(
        "ch-duplicate",
        &|f| site(f, "999999", &me, "claude"),
        args(&[]),
    );
    case(
        "ch-unleased",
        &|f| site(f, "", "999999", "claude"),
        args(&[]),
    );
    case(
        "ch-bad-host",
        &|f| site(f, "999999", "", "nobody"),
        args(&[]),
    );
    let no_lease = |f: &Fixture| {
        site(f, "1", "", "claude");
        std::fs::remove_file(
            f.project
                .join(".nightshift/shifts/night/runtime/.shift-lease"),
        )
        .expect("removed");
    };
    case("ch-no-lease", &no_lease, args(&[]));
    let no_sid = |f: &Fixture| {
        site(f, "999999", "", "claude");
        f.file("shifts/night/runtime/.shift-session", "\n");
    };
    case("ch-no-sid", &no_sid, args(&[]));
    let bare = |f: &Fixture| site(f, "999999", "", "claude");
    case("ch-missing", &bare, |p| {
        vec![
            "fence-check".into(),
            "--project".into(),
            p.join("nope").display().to_string(),
        ]
    });
    case("ch-no-project", &bare, |_| vec!["fence-check".into()]);
    for (name, argv) in [
        ("ch-none", vec![]),
        ("ch-bogus", vec!["--bogus"]),
        ("ch-help", vec!["--help"]),
        ("ch-no-value", vec!["fence-check", "--project"]),
    ] {
        case(name, &bare, move |_| {
            argv.iter().map(|s| (*s).to_owned()).collect()
        });
    }
}

/// Codex records no process on macOS and Linux, so only what its conversation did last tells it is there.
#[test]
fn a_conversation_with_no_process_on_record_is_known_by_what_it_did_last() {
    let now = crate::status::now();
    for (name, pulse, action, code) in [
        ("ch-at-work", now, "refuse", 1),
        ("ch-silent", now - 24 * 60 * 60, "proceed", 0),
    ] {
        let f = Fixture::new(name);
        site(&f, "", "", "codex");
        f.file(
            "shifts/night/runtime/.shift-lease",
            "sid-1\ncodex\n1\n\n\n\n",
        );
        f.file(
            "shifts/night/runtime/.shift-pulse",
            &format!("{pulse} working\n"),
        );
        let project = f.project.display().to_string();
        let asked = ["continuity-handoff", "fence-check", "--project", &project];
        let (out, err, status) = crate::competition::ns_with(&f, &asked, &[]);
        let told: serde_json::Value = serde_json::from_str(&out).expect("json");
        assert_eq!(
            (told["action"].as_str(), status),
            (Some(action), code),
            "{name}: {out}{err}"
        );
        assert_eq!(told["priorWorkerActive"], action == "refuse", "{name}");
    }
}
