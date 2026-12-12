//! `ns shift-estimate` sizes a shift as the shell does: no receipts, too few readings, live and
//! archived receipts with time and tokens, a receipt with a figure missing, an item count, and
//! the refusals.

use std::fmt::Write as _;
use std::path::Path;

use crate::support::{compare_writes_named, Fixture};

fn same(t: &str) -> String {
    t.to_owned()
}

fn receipt(work: &str, tokens: Option<(u64, u64)>) -> String {
    let mut text = format!("# Item\n\n<!-- usage -->\n| working | {work} |\n");
    if let Some((i, o)) = tokens {
        nightshift_domain::put!(text, "<!-- tokens {i} 0 0 {o} 0 -->\n");
    }
    text.push_str("<!-- /usage -->\n\nThe model wrote this.\n");
    text
}

fn site(f: &Fixture, n: usize) {
    f.file("state-version", "3\n");
    let mut list = String::from("## Items\n\n");
    for i in 1..=n {
        nightshift_domain::put!(list, "- [x] **{i}. Item {i}.** <!-- id: a{i:03} -->\n");
    }
    list.push_str("- [ ] **9. Open.**\n");
    f.file("runs/night/punch-list.md", &list);
}

fn case(name: &str, build: &dyn Fn(&Fixture), rest: &'static [&'static str]) {
    compare_writes_named(
        "shift-estimate",
        name,
        Some("night"),
        build,
        move |p: &Path| {
            let mut v = vec!["--project".to_owned(), p.display().to_string()];
            v.extend(rest.iter().map(|s| (*s).to_owned()));
            v
        },
        &same,
    );
}

#[test]
fn shift_estimate_answers_as_the_shell_does() {
    case("se-none", &|f| site(f, 0), &[]);
    let few = |f: &Fixture| {
        site(f, 2);
        f.file(
            "runs/night/receipts/01-item-1-a001.md",
            &receipt("10m 0s", Some((1000, 500))),
        );
        f.file(
            "runs/night/receipts/02-item-2-a002.md",
            &receipt("20m 0s", None),
        );
    };
    case("se-few", &few, &["--items", "3"]);
    let many = |f: &Fixture| {
        site(f, 4);
        f.file(
            "runs/night/receipts/01-item-1-a001.md",
            &receipt("10m 0s", Some((100_000, 20_000))),
        );
        f.file(
            "runs/night/receipts/02-item-2-a002.md",
            &receipt("1h 5m", Some((900_000, 400_000))),
        );
        f.file(
            "runs/night/receipts/03-item-3-a003.md",
            &receipt("30m 10s", None),
        );
        f.file(
            "runs/night/receipts/04-item-4-a004.md",
            &receipt("45s", Some((5000, 1000))),
        );
        f.file(
            "archive/2026-01-01/runs/old/receipts/01-old-b001.md",
            &receipt("2h 0m", Some((2_000_000, 100_000))),
        );
        f.file(
            "archive/2026-01-01/runs/old/receipts/README.md",
            "# index\n",
        );
        f.file(
            "archive/2026-01-01/runs/old/receipts/morning-x.md",
            "# morning\n",
        );
    };
    case("se-many", &many, &[]);
    case("se-items", &many, &["--items", "12"]);
    for (name, rest) in [
        ("se-bad-items", &["--items", "0"][..]),
        ("se-big-items", &["--items", "1000"][..]),
        ("se-bogus", &["--bogus"][..]),
        ("se-help", &["--help"][..]),
        ("se-no-value", &["--items"][..]),
    ] {
        case(name, &|f| site(f, 0), rest);
    }
    compare_writes_named(
        "shift-estimate",
        "se-no-project",
        None,
        |_| {},
        |_| Vec::new(),
        &same,
    );
}
