//! `ns provision-recover` and `ns provision` settle and seatbelt installs as the shell does: a
//! restore from the blob store and from the inline copy, created paths removed with their empty
//! folders, an unprovable restore, every malformed field, the diagnosis, a record stage finished
//! with its inventory row and tooling commit, a forced rollback, a failed install, and the
//! seatbelt's baseline, diff, restore, refusals and hand-over of a leftover transaction.

use std::path::Path;
use std::process::Command;

use regex::Regex;
use serde_json::{json, Value};

use crate::support::{compare_writes_named, Fixture};

const TX: &str = "shifts/night/runtime/provision-transaction.json";
const STORE: &str = "shifts/night/runtime/provision-baseline";

fn normal(t: &str) -> String {
    let t = Regex::new(r"\b[0-9a-f]{40}\b")
        .expect("compiles")
        .replace_all(t, "<commit>");
    Regex::new(r"[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z")
        .expect("compiles")
        .replace_all(&t, "<now>")
        .into_owned()
}

fn site(f: &Fixture) {
    f.file("state-version", "5\n");
    f.file("shifts/night/punch-list.md", "## Items\n");
}

fn write(f: &Fixture, rel: &str, bytes: &[u8]) {
    let p = f.project.join(rel);
    std::fs::create_dir_all(p.parent().expect("a folder")).expect("folder");
    std::fs::write(p, bytes).expect("written");
}

/// A transaction at `stage` over `baseline`, the work target this fixture.
fn tx(f: &Fixture, stage: &str, failed: bool, baseline: &Value, extra: &[(&str, Value)]) {
    let mut doc = json!({
        "schemaVersion": 1,
        "stage": stage,
        "capabilityId": "lint-tool",
        "failed": failed,
        "workTarget": f.project.display().to_string(),
        "touched": ["tool.json", "made/deep/new.txt"],
        "baseline": baseline.clone(),
    });
    for (k, v) in extra {
        doc[*k] = v.clone();
    }
    f.file(TX, &doc.to_string());
}

fn kept(f: &Fixture, bytes: &[u8], blob: bool) -> Value {
    let digest = nightshift_domain::digest::sha256_hex(bytes);
    if blob {
        f.file(
            &format!("{STORE}/{digest}"),
            std::str::from_utf8(bytes).expect("text"),
        );
        json!({"existed": true, "digest": digest, "blob": digest})
    } else {
        json!({"existed": true, "digest": digest, "content": base64(bytes)})
    }
}

fn base64(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(A[((n >> (18 - 6 * i)) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn recover(name: &str, build: &dyn Fn(&Fixture), rest: &'static [&'static str]) {
    compare_writes_named(
        "provision-recover",
        name,
        Some("night"),
        build,
        move |p: &Path| {
            let mut v = vec!["--project".to_owned(), p.display().to_string()];
            v.extend(rest.iter().map(|s| (*s).to_owned()));
            v
        },
        &normal,
    );
}

fn rolled(f: &Fixture) {
    site(f);
    let a = kept(f, b"owner baseline\n", true);
    let b = kept(f, b"second\n", false);
    write(f, "tool.json", b"engine rewrote this\n");
    write(f, "other.cfg", b"changed\n");
    write(f, "made/deep/new.txt", b"created\n");
    tx(
        f,
        "apply",
        false,
        &json!({"tool.json": a, "other.cfg": b, "made/deep/new.txt": {"existed": false}}),
        &[],
    );
}

/// A record-stage install in a repository, its recipe and an earlier cache row.
fn record(f: &Fixture) {
    site(f);
    let git = |a: &[&str]| {
        let ok = Command::new("git")
            .args(a)
            .current_dir(&f.project)
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@example.invalid")
            .env("GIT_AUTHOR_DATE", "2026-01-01T00:00:00Z")
            .env("GIT_COMMITTER_DATE", "2026-01-01T00:00:00Z")
            .status()
            .expect("git")
            .success();
        assert!(ok, "git {a:?}");
    };
    write(f, ".gitignore", b".nightshift/\n");
    git(&["init", "-q", "-b", "main"]);
    git(&[
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@example.invalid",
        "commit",
        "-q",
        "--allow-empty",
        "-m",
        "start",
    ]);
    write(f, "tool.json", b"{\"new\": true}\n");
    let recipe = f.project.join("recipe.json");
    std::fs::write(
        &recipe,
        json!({"capabilityId": "lint-tool", "allowedFiles": ["./tool.json"], "recipeVersion": 2, "smoke": {"cmd": "lint --version"}}).to_string(),
    )
    .expect("recipe");
    f.file(
        "runtime/capabilities.json",
        "{\"items\": [{\"capability\": \"lint-tool\", \"old\": true}, {\"capability\": \"other\"}]}",
    );
    tx(
        f,
        "record",
        false,
        &json!({"tool.json": {"existed": false}}),
        &[
            ("recipePath", json!(recipe.display().to_string())),
            ("touched", json!(["tool.json"])),
        ],
    );
}

#[test]
fn provision_recover_settles_as_the_shell_does() {
    recover("pr-none", &site, &[]);
    recover("pr-rollback", &rolled, &[]);
    recover("pr-diagnose", &rolled, &["--diagnose"]);
    let unprovable = |f: &Fixture| {
        site(f);
        write(f, "tool.json", b"engine rewrote this\n");
        tx(
            f,
            "smoke",
            false,
            &json!({"tool.json": {"existed": true, "digest": nightshift_domain::digest::sha256_hex(b"lost\n")}}),
            &[],
        );
    };
    recover("pr-unprovable", &unprovable, &[]);
    recover("pr-unprovable-diagnose", &unprovable, &["--diagnose"]);
    recover("pr-record", &record, &[]);
    recover("pr-record-rollback", &record, &["--rollback"]);
    let failed = |f: &Fixture| {
        rolled(f);
        let text = std::fs::read_to_string(f.project.join(".nightshift").join(TX)).expect("tx");
        f.file(
            TX,
            &text
                .replace("\"stage\":\"apply\"", "\"stage\":\"record\"")
                .replace("\"failed\":false", "\"failed\":true"),
        );
    };
    recover("pr-failed-record", &failed, &[]);
    for (name, rest) in [
        ("pr-bogus", &["--bogus"][..]),
        ("pr-help", &["--help"][..]),
        ("pr-budget", &["--budget-seconds", "x"][..]),
        ("pr-no-value", &["--project"][..]),
    ] {
        compare_writes_named(
            "provision-recover",
            name,
            Some("night"),
            site,
            |p| {
                let mut v = vec!["--project".to_owned(), p.display().to_string()];
                v.extend(rest.iter().map(|s| (*s).to_owned()));
                if rest == ["--project"] {
                    v.truncate(1);
                }
                v
            },
            &normal,
        );
    }
}

#[test]
fn provision_recover_names_a_malformed_field_as_the_shell_does() {
    let bad: [(&str, Value); 9] = [
        ("stage", json!("nope")),
        ("capabilityId", json!("")),
        ("failed", json!("x")),
        ("workTarget", json!("relative/path")),
        ("touched", json!("x")),
        ("baseline", json!({"../escape": {"existed": false}})),
        ("baseline", json!({"a.txt": {"digest": "d"}})),
        (
            "baseline",
            json!({"a.txt": {"existed": true, "digest": "d", "blob": "short"}}),
        ),
        ("baseline", json!({"punch-list.md": {"existed": false}})),
    ];
    for (i, (field, value)) in bad.iter().enumerate() {
        let build = |f: &Fixture| {
            site(f);
            tx(f, "apply", false, &json!({}), &[(field, value.clone())]);
        };
        recover(&format!("pr-malformed-{i}"), &build, &[]);
        recover(
            &format!("pr-malformed-{i}-diagnose"),
            &build,
            &["--diagnose"],
        );
    }
    let torn = |f: &Fixture| {
        site(f);
        f.file(TX, "{ torn");
    };
    recover("pr-torn", &torn, &[]);
}

fn belt(name: &str, build: &dyn Fn(&Fixture), rest: &'static [&'static str]) {
    compare_writes_named(
        "provision",
        name,
        Some("night"),
        build,
        move |p: &Path| {
            let mut v = vec!["--project".to_owned(), p.display().to_string()];
            v.extend(rest.iter().map(|s| (*s).to_owned()));
            v
        },
        &normal,
    );
}

fn provision(f: &Fixture, rest: &[&str]) -> (String, i32) {
    let out = Command::new(env!("CARGO_BIN_EXE_ns"))
        .args(["provision", "--project"])
        .arg(&f.project)
        .args(rest)
        .env("NIGHTSHIFT_SHIFT", "night")
        .output()
        .expect("ns runs");
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        out.status.code().unwrap_or(-1),
    )
}

fn surfaced(f: &Fixture) {
    site(f);
    write(f, "tool.json", b"before\n");
    write(f, "conf/a.cfg", b"a\n");
    let files = ["tool.json", "conf/a.cfg", "new.txt"];
    let (said, code) = provision(f, &[["baseline", "--surface"].as_slice(), &files].concat());
    assert_eq!(code, 0, "{said}");
    write(f, "tool.json", b"after\n");
    write(f, "new.txt", b"made\n");
}

#[test]
fn an_install_that_works_is_settled_and_no_later_rollback_undoes_it() {
    let f = Fixture::new("pv-keep");
    surfaced(&f);
    let left = |name: &str| {
        f.project
            .join(format!(".nightshift/shifts/night/runtime/{name}"))
    };
    let (said, code) = provision(&f, &["keep"]);
    assert_eq!((said.as_str(), code), ("{\"ok\":true,\"kept\":true}\n", 0));
    for name in [
        "provision-transaction.json",
        "provision-surface",
        "provision-baseline",
    ] {
        assert!(!left(name).exists(), "{name}");
    }
    assert_eq!(provision(&f, &["rollback"]).1, 0);
    let tool = std::fs::read_to_string(f.project.join("tool.json")).expect("the tool's file");
    assert_eq!(tool, "after\n");
}

#[test]
fn an_unsettled_install_can_still_be_undone_after_another_baseline_is_asked_for() {
    let f = Fixture::new("pv-unsettled");
    surfaced(&f);
    let (said, code) = provision(&f, &["baseline", "--surface", "tool.json"]);
    assert_eq!(code, 2, "{said}");
    assert!(said.contains("ns provision keep"), "{said}");
    let site =
        nightshift_application::project::site::Site::open(&f.project, Some("night".to_owned()))
            .expect("the project's records");
    let line =
        nightshift_application::checkout::provision::diagnose(&site).expect("an install is open");
    assert!(line.starts_with("provable\t"), "{line}");
    assert_eq!(provision(&f, &["rollback"]).1, 0);
    let tool = std::fs::read_to_string(f.project.join("tool.json")).expect("the tool's file");
    assert_eq!(tool, "before\n");
}

#[cfg(unix)]
#[test]
fn a_script_an_install_changed_can_run_again_once_it_is_put_back() {
    use std::os::unix::fs::PermissionsExt as _;
    let f = Fixture::new("pv-script");
    site(&f);
    write(&f, "build.sh", b"one\n");
    let script = f.project.join("build.sh");
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).expect("a mode");
    assert_eq!(provision(&f, &["baseline", "--surface", "build.sh"]).1, 0);
    write(&f, "build.sh", b"two\n");
    assert_eq!(provision(&f, &["rollback"]).1, 0);
    let mode = std::fs::metadata(&script)
        .expect("the script")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o755);
}

#[test]
fn provision_seatbelt_answers_as_the_shell_does() {
    let tree = |f: &Fixture| {
        site(f);
        write(f, "tool.json", b"x\n");
        write(f, "conf/a.cfg", b"a\n");
        std::fs::create_dir_all(f.project.join("adir")).expect("a folder");
    };
    belt(
        "pv-baseline",
        &tree,
        &[
            "baseline",
            "--surface",
            "tool.json",
            "conf/a.cfg",
            "missing.txt",
        ],
    );
    belt(
        "pv-repeated",
        &tree,
        &[
            "baseline",
            "--surface",
            "tool.json",
            "--surface",
            "conf/a.cfg",
        ],
    );
    belt("pv-escape", &tree, &["baseline", "--surface", "../out"]);
    belt("pv-locked", &tree, &["baseline", "--surface", "rules.json"]);
    belt(
        "pv-state",
        &tree,
        &["baseline", "--surface", ".nightshift/x"],
    );
    belt("pv-not-file", &tree, &["baseline", "--surface", "adir"]);
    // The system's hosts file and its folder: a file and a folder outside every project.
    let etc = if cfg!(windows) {
        std::path::PathBuf::from(
            std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()),
        )
        .join("System32/drivers/etc")
    } else {
        std::path::PathBuf::from("/etc")
    };
    let linked = move |f: &Fixture| {
        tree(f);
        crate::support::symlink(&etc.join("hosts"), &f.project.join("link.cfg"));
        crate::support::symlink(&etc, &f.project.join("out"));
    };
    belt(
        "pv-symlink",
        &linked,
        &["baseline", "--surface", "link.cfg"],
    );
    belt(
        "pv-link-escape",
        &linked,
        &["baseline", "--surface", "out/hosts"],
    );
    belt("pv-diff", &surfaced, &["diff"]);
    belt("pv-rollback", &surfaced, &["rollback"]);
    belt("pv-recover", &surfaced, &["recover"]);
    belt("pv-no-manifest", &tree, &["diff"]);
    belt("pv-nothing", &tree, &["rollback"]);
    belt("pv-leftover", &rolled, &["recover"]);
    belt("pv-leftover-rollback", &rolled, &["rollback"]);
    for (name, rest) in [
        ("pv-no-verb", &[][..]),
        ("pv-two-verbs", &["diff", "rollback"][..]),
        ("pv-bogus", &["diff", "--bogus"][..]),
        ("pv-no-surface", &["baseline", "--surface"][..]),
        ("pv-baseline-empty", &["baseline"][..]),
        ("pv-help", &["--help"][..]),
    ] {
        belt(name, &tree, rest);
    }
}
