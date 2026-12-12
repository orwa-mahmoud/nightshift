//! `ns check-report` holds a report to its manifest as the shell does: a report that keeps the
//! contract, each failure (fabricated, uncited and undisclosed sources, a malformed or empty
//! manifest, a bad id or status, a secret line, a missing or empty output), and the usage errors.

use std::path::Path;

use crate::support::{compare_writes_as, Fixture};

fn same(t: &str) -> String {
    t.to_owned()
}

fn write(f: &Fixture, rel: &str, text: &str) {
    let path = f.project.join(rel);
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("folder");
    std::fs::write(path, text).expect("written");
}

const MANIFEST: &str = "# status\tkind\tid\tlocator\nok\tweb\tS1\thttps://a.example\nunavailable\tweb\tS2\thttps://b.example\n";

fn case(name: &str, report: &'static str, manifest: &'static str, extra: &'static [&'static str]) {
    compare_writes_as(
        "check-report",
        name,
        move |f| {
            write(f, "research/report.md", report);
            write(f, "research/sources.tsv", manifest);
            write(f, "research/empty.md", "");
        },
        move |p: &Path| {
            let mut v = vec![
                "--project".to_owned(),
                p.display().to_string(),
                "--report".to_owned(),
                "research/report.md".to_owned(),
                "--manifest".to_owned(),
                p.join("research/sources.tsv").display().to_string(),
            ];
            v.extend(extra.iter().map(|s| (*s).to_owned()));
            v
        },
        &same,
    );
}

#[test]
fn check_report_answers_as_the_shell_does() {
    case("cr-held", "Fact [S1]. S2 was unreachable.\n", MANIFEST, &[]);
    case(
        "cr-outputs",
        "Fact [S1]. S2 down.\n",
        MANIFEST,
        &[
            "--output",
            "research/report.md",
            "--output",
            "research/sources.tsv",
        ],
    );
    case("cr-fabricated", "Fact [S1] [S7]. S2.\n", MANIFEST, &[]);
    case("cr-uncited", "S2 was down.\n", MANIFEST, &[]);
    case("cr-hidden", "Fact [S1]. S21 only.\n", MANIFEST, &[]);
    case("cr-malformed", "[S1]\n", "ok\tweb\tS1\n", &[]);
    case("cr-bad-id", "[S1]\n", "ok\tweb\tX1\thttps://a\n", &[]);
    case(
        "cr-bad-status",
        "[S1]\n",
        "maybe\tweb\tS1\thttps://a\n",
        &[],
    );
    case("cr-no-records", "[S1]\n", "# only a comment\n\n", &[]);
    case("cr-secret", "Fact [S1]. S2.\ntoken: abc\n", MANIFEST, &[]);
    case(
        "cr-secret-manifest",
        "Fact [S1]. S2.\n",
        "ok\tweb\tS1\thttps://me:pw@a.example\n",
        &[],
    );
    case(
        "cr-empty-output",
        "Fact [S1]. S2.\n",
        MANIFEST,
        &["--output", "research/empty.md"],
    );
    case(
        "cr-missing-output",
        "Fact [S1]. S2.\n",
        MANIFEST,
        &["--output", "research/none.md"],
    );
    for (name, argv) in [
        ("cr-no-report", vec!["--manifest", "x"]),
        ("cr-no-manifest", vec!["--report", "x"]),
        ("cr-bogus", vec!["--bogus"]),
        ("cr-help", vec!["--help"]),
        ("cr-no-value", vec!["--report"]),
    ] {
        compare_writes_as(
            "check-report",
            name,
            |_| {},
            move |p| {
                let mut v = vec!["--project".to_owned(), p.display().to_string()];
                v.extend(argv.iter().map(|s| (*s).to_owned()));
                v
            },
            &same,
        );
    }
    compare_writes_as(
        "check-report",
        "cr-missing-report",
        |_| {},
        |p| {
            [
                "--project",
                &p.display().to_string(),
                "--report",
                "none.md",
                "--manifest",
                "none.tsv",
            ]
            .iter()
            .map(|s| (*s).to_owned())
            .collect()
        },
        &same,
    );
}
