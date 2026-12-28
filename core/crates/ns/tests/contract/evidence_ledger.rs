//! `ns evidence` keeps the findings ledger as `runtime/evidence.sh` does: init, validate, append
//! with its defaults and raw output, dispositions, the Markdown page, the TSV export and migrate,
//! with every refusal, on a run's ledger and a single-shift one.

use std::path::Path;

use crate::support::{compare_writes_env, Fixture};

const NOW: &str = "2026-12-12T08:00:00Z";

fn plugin() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift");
    std::env::set_var(
        "NIGHTSHIFT_PLUGIN_ROOT",
        nightshift_application::system::fs::resolved(root).expect("the plugin resolves"),
    );
}

const FINDING: &str = r#"{"id":"f1","domain":"tests","scope":"repo","severity":"low","confidence":"high","impact":"developer","status":"open","ladder":"observed","locator":"src/a.rs:1","host":"claude","workTarget":"/w","sourceCommand":"cargo test","message":"café | two\nlines"}"#;

const LEDGER: &str = concat!(
    r#"{"action":"","confidence":"high","digest":"d","disposition":"","domain":"tests","firstSeen":"2026-12-01T00:00:00Z","fix":"","host":"claude","id":"f1","impact":"user","lastChecked":"2026-12-01T00:00:00Z","ladder":"observed","locator":"src/a.rs:1","rollback":"","schemaVersion":1,"scope":"repo","severity":"high","source":"lint","sourceClass":"tool","status":"open","verificationLocator":"","workTarget":"/w"}"#,
    "\n\n",
    r#"{"id":"bad","ladder":"climbing","locator":"https://example.com/x","schemaVersion":2,"tags":["a",{"k":null}]}"#,
    "\n",
    "  [1, 2]  \n",
);

fn run_site(f: &Fixture) {
    f.file("state-version", "5\n");
    f.file("shifts/night/punch-list.md", "# Punch List — night\n");
}

fn with_ledger(f: &Fixture) {
    run_site(f);
    f.file("shifts/night/evidence/findings.jsonl", LEDGER);
    f.file("shifts/night/evidence/schema-version", "1\n");
}

fn env(_: &Path) -> Vec<(String, String)> {
    vec![("NIGHTSHIFT_EVIDENCE_NOW".to_owned(), NOW.to_owned())]
}

fn same(text: &str) -> String {
    text.to_owned()
}

fn compare(name: &str, build: fn(&Fixture), rest: &[&str]) {
    let rest: Vec<String> = rest.iter().map(|s| (*s).to_owned()).collect();
    compare_writes_env(
        "evidence",
        &format!("evidence-{name}"),
        Some("night"),
        build,
        |p| {
            let mut a = vec!["--project".to_owned(), p.display().to_string()];
            a.extend(rest.iter().cloned());
            a
        },
        &env,
        &same,
    );
}

#[test]
fn a_new_ledger_takes_findings_as_the_shell_does() {
    plugin();
    let not_object = "[1]".to_owned();
    let missing = r#"{"id":"x"}"#.to_owned();
    let cases: Vec<(&str, Vec<&str>)> = vec![
        ("init", vec!["init"]),
        ("validate-none", vec!["validate"]),
        ("render-none", vec!["render"]),
        ("append", vec!["append", "--record", FINDING]),
        (
            "append-raw",
            vec!["append", "--record", FINDING, "--raw", "line one\nline two"],
        ),
        ("append-missing", vec!["append", "--record", &missing]),
        ("append-not-object", vec!["append", "--record", &not_object]),
        ("append-not-json", vec!["append", "--record", "{oops"]),
        ("migrate-nothing", vec!["migrate"]),
        ("usage", vec!["frobnicate"]),
    ];
    for (name, rest) in cases {
        compare(name, run_site, &rest);
    }
}

#[test]
fn an_existing_ledger_reads_and_changes_as_the_shell_does() {
    plugin();
    let promoted = FINDING.replace(
        r#""ladder":"observed""#,
        r#""ladder":"measured","promoteBy":"prose""#,
    );
    let cases: Vec<(&str, Vec<&str>)> = vec![
        ("validate", vec!["validate"]),
        ("render", vec!["render"]),
        ("export", vec!["export-tsv"]),
        (
            "disposition",
            vec!["disposition", "f1", "fixed in abc", "measured"],
        ),
        ("disposition-unknown", vec!["disposition", "nope", "x"]),
        (
            "disposition-bad-ladder",
            vec!["disposition", "f1", "x", "sky"],
        ),
        ("append-prose", vec!["append", "--record", &promoted]),
        ("migrate", vec!["migrate"]),
    ];
    for (name, rest) in cases {
        compare(name, with_ledger, &rest);
    }
}

#[test]
fn a_ledger_the_plugin_cannot_read_is_refused() {
    plugin();
    compare(
        "future-version",
        |f| {
            run_site(f);
            f.file("shifts/night/evidence/schema-version", "2\n");
        },
        &["validate"],
    );
    compare(
        "malformed-line",
        |f| {
            run_site(f);
            f.file(
                "shifts/night/evidence/findings.jsonl",
                "{\"id\":\"a\"}\n{nope\n",
            );
        },
        &["export-tsv"],
    );
}
