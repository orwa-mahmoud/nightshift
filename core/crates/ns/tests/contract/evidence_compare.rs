//! `ns evidence-compare` scores a baseline as the shell does: every class, a re-measurement, a
//! moved environment, an unavailable source, dedupe, both modes with selected debt, both
//! renderings, and every refusal.

use std::path::Path;

use crate::support::{compare_writes, Fixture};

const LEDGER: &str = "runs/night/run/evidence/findings.jsonl";

fn finding(id: &str, status: &str, digest: &str) -> String {
    format!(
        r#"{{"id":"{id}","domain":"lint","sourceClass":"eslint","source":"eslint .","status":"{status}","locator":"src/app.js:1","digest":"{digest}"}}"#
    )
}

fn baseline(id: &str, status: &str, env: &str, seen: &[(&str, &str)]) -> String {
    let seen: Vec<String> = seen
        .iter()
        .map(|(i, d)| format!(r#"{{"id":"{i}","digest":"{d}"}}"#))
        .collect();
    format!(
        r#"{{"id":"{id}","domain":"baseline","sourceClass":"eslint","source":"eslint .","status":"{status}","locator":"src/","digest":"digest-{id}","details":{{"environmentDigest":"{env}","seen":[{}]}}}}"#,
        seen.join(",")
    )
}

fn every_class() -> String {
    let mut lines = vec![
        baseline(
            "b1",
            "open",
            "env-1",
            &[
                ("c1", "dc1"),
                ("u1", "du1"),
                ("r1", "dr1"),
                ("h1", "dh1"),
                ("p1", "dp1"),
                ("d1", "dd1"),
                ("x1", "dx1"),
                ("g1", "dg1"),
            ],
        ),
        finding("c1", "fixed", "dc1"),
        finding("u1", "open", "du1"),
        finding("r1", "open", "dr2"),
        finding("h1", "human-only", "dh1"),
        r#"{"id":"p1","domain":"lint","sourceClass":"eslint","source":"eslint .","status":"open","disposition":"parked","digest":"dp1"}"#.to_owned(),
        r#"{"id":"d1","domain":"lint","sourceClass":"tsc","source":"tsc .","status":"rejected","disposition":"duplicate","digest":"dd1","sources":["eslint","tsc"]}"#.to_owned(),
        r#"{"id":"t1","domain":"lint","sourceClass":"eslint","status":"rejected","duplicateOf":"u1","digest":"dt1","sources":["eslint","stylelint"]}"#.to_owned(),
        finding("x1", "unmeasured", "dx1"),
        finding("n1", "open", "dn1"),
        String::new(),
        "   ".to_owned(),
        baseline("b2", "open", "env-1", &[("r1", "dr2"), ("n1", "dn1")]),
    ];
    lines.push(String::new());
    lines.join("\n")
}

const POLICY: &str = r#"{"schemaVersion":1,"shiftId":"9f2c40ab77e51d63","createdAt":"2026-09-02T00:00:00Z","source":"composition","deadlineEpoch":null,"verificationLevel":"final","toolingPolicy":"existing-tools","completionMode":"MODE","selectedDebt":[DEBT]}"#;

fn site(ledger: String, policy: Option<(&'static str, &'static str)>) -> impl Fn(&Fixture) {
    move |f: &Fixture| {
        f.file("state-version", "3\n");
        f.file("runs/night/punch-list.md", "# Punch List — night\n");
        f.file(LEDGER, &ledger);
        if let Some((mode, debt)) = policy {
            f.file(
                "runs/night/run/shift-policy.json",
                &POLICY.replace("MODE", mode).replace("DEBT", debt),
            );
        }
    }
}

fn args(rest: &'static [&'static str]) -> impl Fn(&Path) -> Vec<String> {
    move |p| {
        let mut v = vec!["--project".to_owned(), p.display().to_string()];
        v.extend(rest.iter().map(|s| (*s).to_owned()));
        v
    }
}

#[test]
fn every_class_scores_as_the_shell_scores_it() {
    for (name, flags) in [
        ("cmp-json", &["--baseline", "b1", "--json"][..]),
        ("cmp-md", &["--baseline", "b1", "--md"][..]),
        ("cmp-b2", &["--baseline", "b2"][..]),
    ] {
        let flags: &'static [&'static str] = flags;
        compare_writes(
            "evidence-compare",
            name,
            site(every_class(), None),
            args(flags),
        );
    }
    let moved = [
        baseline("b1", "open", "env-1", &[("a1", "da1"), ("a2", "da2")]),
        finding("a1", "fixed", "da1"),
        baseline("b2", "open", "env-2", &[("a2", "da2")]),
    ]
    .join("\n");
    compare_writes(
        "evidence-compare",
        "cmp-moved",
        site(moved, None),
        args(&["--baseline", "b1", "--md"]),
    );
    let failed = [
        baseline("b1", "open", "env-1", &[("a1", "da1")]),
        baseline("b2", "unavailable", "env-1", &[]),
    ]
    .join("\n");
    compare_writes(
        "evidence-compare",
        "cmp-failed",
        site(failed, None),
        args(&["--baseline", "b1", "--md"]),
    );
    let none = baseline("b1", "open", "env-1", &[]);
    compare_writes(
        "evidence-compare",
        "cmp-empty",
        site(none.clone(), None),
        args(&["--baseline", "b1", "--md"]),
    );
    compare_writes(
        "evidence-compare",
        "cmp-empty-json",
        site(none, None),
        args(&["--baseline", "b1"]),
    );
}

#[test]
fn the_modes_and_selected_debt_score_as_the_shell_scores_them() {
    let debt = [
        baseline("b1", "open", "env-1", &[("k1", "dk1"), ("k2", "dk2")]),
        finding("k1", "fixed", "dk1"),
        finding("k2", "open", "dk2"),
    ]
    .join("\n");
    for (name, policy) in [
        (
            "cmp-debt-pass",
            ("no-regression-plus-selected-debt", r#""k1""#),
        ),
        (
            "cmp-debt-fail",
            ("no-regression-plus-selected-debt", r#""k1","k2""#),
        ),
        ("cmp-clear-all", ("clear-all", r#""k2""#)),
    ] {
        for flag in ["--json", "--md"] {
            let flags: &'static [&'static str] = if flag == "--json" {
                &["--baseline", "b1", "--json"]
            } else {
                &["--baseline", "b1", "--md"]
            };
            compare_writes(
                "evidence-compare",
                &format!("{name}{flag}"),
                site(debt.clone(), Some(policy)),
                args(flags),
            );
        }
    }
}

#[test]
fn refusals_match_the_shell() {
    let ledger = every_class();
    for (name, flags) in [
        ("cmp-no-baseline", &["--baseline", "zz"][..]),
        ("cmp-not-baseline", &["--baseline", "c1"][..]),
        ("cmp-usage", &[][..]),
        ("cmp-bogus", &["--baseline", "b1", "--bogus"][..]),
        ("cmp-no-value", &["--baseline"][..]),
    ] {
        let flags: &'static [&'static str] = flags;
        compare_writes(
            "evidence-compare",
            name,
            site(ledger.clone(), None),
            args(flags),
        );
    }
    compare_writes(
        "evidence-compare",
        "cmp-bad-line",
        site(format!("{}\nnot json\n", finding("a", "open", "d")), None),
        args(&["--baseline", "b1"]),
    );
    compare_writes(
        "evidence-compare",
        "cmp-no-class",
        site(r#"{"id":"b1","domain":"baseline"}"#.to_owned(), None),
        args(&["--baseline", "b1"]),
    );
    compare_writes(
        "evidence-compare",
        "cmp-bad-source",
        site(
            [
                baseline("b1", "open", "env-1", &[]),
                r#"{"id":"s1","domain":"lint","sourceClass":"eslint","sources":["eslint",7]}"#
                    .to_owned(),
            ]
            .join("\n"),
            None,
        ),
        args(&["--baseline", "b1"]),
    );
    compare_writes(
        "evidence-compare",
        "cmp-no-ledger",
        |f: &Fixture| {
            f.file("state-version", "3\n");
            f.file("runs/night/punch-list.md", "# Punch List — night\n");
        },
        args(&["--baseline", "b1"]),
    );
    compare_writes(
        "evidence-compare",
        "cmp-no-project",
        |_: &Fixture| {},
        |p: &Path| {
            vec![
                "--project".into(),
                p.join("gone").display().to_string(),
                "--baseline".into(),
                "b1".into(),
            ]
        },
    );
}
