//! `ns catalog-new` and `ns evidence-archive` answer as the shell does. A catalog entry is started
//! from the shipped template and from the owner's own, and refused for an unknown catalog, a bad
//! key, an existing file and a missing project. The findings ledger is filed into the shift's
//! folder, gains records on a second filing, finishes an interrupted one, and does nothing with
//! no ledger.

use std::path::Path;

use regex::Regex;

use crate::support::{compare_writes_as, compare_writes_named, Fixture};

fn plugin() -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../plugins/nightshift")
        .display()
        .to_string()
}

fn same(t: &str) -> String {
    t.to_owned()
}

fn new_args(rest: &'static [&'static str]) -> impl Fn(&Path) -> Vec<String> {
    move |p| {
        let mut v = vec![
            "--project".to_owned(),
            p.display().to_string(),
            "--plugin-root".to_owned(),
            plugin(),
        ];
        v.extend(rest.iter().map(|s| (*s).to_owned()));
        v
    }
}

fn site(f: &Fixture) {
    f.file("state-version", "3\n");
    f.file("runs/night/punch-list.md", "## Items\n");
}

#[test]
fn catalog_new_answers_as_the_shell_does() {
    for (name, rest) in [
        (
            "cn-shifts",
            &["--catalog", "shifts", "--key", "fast-start"][..],
        ),
        (
            "cn-gates",
            &["--catalog", "gates", "--key", "rust-stack"][..],
        ),
        ("cn-unknown", &["--catalog", "nope", "--key", "a"][..]),
        (
            "cn-bad-key",
            &["--catalog", "shifts", "--key", "Bad_Key"][..],
        ),
        (
            "cn-user-bad-key",
            &["--catalog", "shifts", "--key", "x y", "--user"][..],
        ),
        ("cn-missing", &["--catalog", "shifts"][..]),
        ("cn-bogus", &["--bogus"][..]),
        ("cn-help", &["--help"][..]),
        ("cn-no-value", &["--key"][..]),
    ] {
        compare_writes_as("catalog-new", name, site, new_args(rest), &same);
    }
    let exists = |f: &Fixture| {
        site(f);
        f.file("catalogs/shifts/fast-start.md", "mine\n");
    };
    compare_writes_as(
        "catalog-new",
        "cn-exists",
        exists,
        new_args(&["--catalog", "shifts", "--key", "fast-start"]),
        &same,
    );
    let owner_template = |f: &Fixture| {
        site(f);
        f.file(
            "rules.json",
            &include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json")
                .replacen(
                    "\"shifts\": {\n      \"paths\": [],\n      \"template\": \"\"",
                    "\"shifts\": {\n      \"paths\": [],\n      \"template\": \".nightshift/my-shift.md\"",
                    1,
                ),
        );
        f.file(
            "my-shift.md",
            "<!-- nightshift-template: shift v1 -->\n# My shift\n",
        );
    };
    compare_writes_as(
        "catalog-new",
        "cn-owner-template",
        owner_template,
        new_args(&["--catalog", "shifts", "--key", "mine"]),
        &same,
    );
    compare_writes_as(
        "catalog-new",
        "cn-no-project",
        site,
        |_| {
            [
                "--catalog",
                "shifts",
                "--key",
                "a",
                "--plugin-root",
                &plugin(),
            ]
            .iter()
            .map(|s| (*s).to_owned())
            .collect()
        },
        &same,
    );
}

fn time(t: &str) -> String {
    Regex::new(r"20[0-9]{2}-[0-9]{2}-[0-9]{2}")
        .expect("compiles")
        .replace_all(t, "<date>")
        .into_owned()
}

fn ledger(f: &Fixture) {
    site(f);
    f.file(
        "runs/night/run/shift-policy.json",
        r#"{"schemaVersion":1,"shiftId":"0123456789abcdef","createdAt":"2026-12-12T00:00:00Z","source":"composition","verificationLevel":"final","toolingPolicy":"existing-tools","allowances":[],"shift":{"hours":2,"copyIn":[]}}"#,
    );
    f.file(
        "runs/night/run/evidence/findings.jsonl",
        "{\"id\":\"f1\"}\n{\"id\":\"f2\"}\n",
    );
}

fn archive(name: &str, build: &dyn Fn(&Fixture), rest: &'static [&'static str]) {
    compare_writes_named(
        "evidence-archive",
        name,
        Some("night"),
        build,
        move |p| {
            let mut v = vec!["--project".to_owned(), p.display().to_string()];
            v.extend(rest.iter().map(|s| (*s).to_owned()));
            v
        },
        &time,
    );
}

#[test]
fn evidence_archive_answers_as_the_shell_does() {
    archive("ea-file", &ledger, &[]);
    archive("ea-named", &ledger, &["--shift-id", "abc"]);
    let again = |f: &Fixture| {
        ledger(f);
        f.file(
            "runs/night/run/.ended",
            "shiftId=0123456789abcdef\narchiveFolder=night\n",
        );
        f.file(
            "archive/night/runs/night/run/evidence/findings.jsonl",
            "{\"id\":\"f0\"}\n",
        );
    };
    archive("ea-again", &again, &[]);
    let interrupted = |f: &Fixture| {
        ledger(f);
        f.file(
            "runs/night/run/evidence/findings.jsonl.archiving",
            "{\"id\":\"s1\"}\n",
        );
    };
    archive("ea-interrupted", &interrupted, &[]);
    let empty = |f: &Fixture| {
        site(f);
        f.file("runs/night/run/evidence/findings.jsonl", "");
    };
    archive("ea-empty", &empty, &[]);
    archive("ea-none", &site, &[]);
    for (name, rest) in [
        ("ea-bogus", &["--bogus"][..]),
        ("ea-help", &["--help"][..]),
        ("ea-no-value", &["--shift-id"][..]),
    ] {
        archive(name, &ledger, rest);
    }
}
