//! `ns catalog-index` lists, resolves and checks catalogs as the shell does: every catalog's
//! listing, an owner entry that replaces a shipped one and one that is new, the template in force
//! shipped and the owner's, a draft that passes, one that fails and one that is not there, a key
//! found and one missing, and the refusals.

use std::path::Path;

use crate::support::{compare_writes_as, Fixture};

const TEMPLATE: &str =
    include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json");

fn plugin() -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../plugins/nightshift")
        .display()
        .to_string()
}

fn same(t: &str) -> String {
    t.to_owned()
}

fn args(rest: &'static [&'static str]) -> impl Fn(&Path) -> Vec<String> {
    move |p| {
        let mut v = vec![
            "--plugin-root".to_owned(),
            plugin(),
            "--project".to_owned(),
            p.display().to_string(),
        ];
        v.extend(rest.iter().map(|s| (*s).to_owned()));
        v
    }
}

fn site(f: &Fixture) {
    f.file("state-version", "4\n");
    f.file("shifts/night/punch-list.md", "## Items\n");
    f.file(
        "catalogs/shifts/nightly-docs.md",
        "# Nightly docs — finite\n\n<!-- a note -->\nKeep the docs in step.\n\n## When to use\n\n- [ ] **Docs.**\n  - Verify: the docs build\n",
    );
    f.file("catalogs/shifts/broken.md", "# Broken entry\n\nno ending\n");
    f.file(
        "catalogs/gates/my-stack.md",
        "# My stack — the gates my stack runs\n\nMatch: Cargo.toml\n",
    );
    f.file(
        "good.md",
        "# Fast — finite — a summary\n\n- [ ] **Item.**\n  - Verify: it runs\n",
    );
    f.file("bad.md", "# Fast\n\nnothing\n");
}

#[test]
fn catalog_index_answers_as_the_shell_does() {
    for catalog in ["shifts", "evidence", "gates", "edge-cases"] {
        let rest: &'static [&'static str] = match catalog {
            "shifts" => &["--catalog", "shifts"],
            "evidence" => &["--catalog", "evidence"],
            "gates" => &["--catalog", "gates"],
            _ => &["--catalog", "edge-cases"],
        };
        compare_writes_as(
            "catalog-index",
            &format!("ci-{catalog}"),
            site,
            args(rest),
            &same,
        );
    }
    for (name, rest) in [
        ("ci-default", &[][..]),
        ("ci-template", &["--template"][..]),
        (
            "ci-gates-template",
            &["--catalog", "gates", "--template"][..],
        ),
        ("ci-path", &["--path", "nightly-docs"][..]),
        ("ci-path-missing", &["--path", "no-such"][..]),
        ("ci-path-bad-key", &["--path", "Bad Key"][..]),
        ("ci-unknown", &["--catalog", "nope"][..]),
        ("ci-bogus", &["--bogus"][..]),
        ("ci-help", &["--help"][..]),
        ("ci-no-value", &["--catalog"][..]),
    ] {
        compare_writes_as("catalog-index", name, site, args(rest), &same);
    }
    let owner = |f: &Fixture| {
        site(f);
        f.file(
            "rules.json",
            &TEMPLATE.replacen(
                "\"shifts\": {\n      \"paths\": [],\n      \"template\": \"\"",
                "\"shifts\": {\n      \"paths\": [],\n      \"template\": \"mine.md\"",
                1,
            ),
        );
    };
    compare_writes_as(
        "catalog-index",
        "ci-owner-template",
        owner,
        args(&["--template"]),
        &same,
    );
    for (name, file) in [
        ("ci-good", "good.md"),
        ("ci-bad", "bad.md"),
        ("ci-missing", "none.md"),
    ] {
        compare_writes_as(
            "catalog-index",
            name,
            site,
            move |p| {
                let mut v = args(&["--catalog", "shifts"])(p);
                v.push("--check-draft".into());
                v.push(p.join(".nightshift").join(file).display().to_string());
                v
            },
            &same,
        );
    }
    compare_writes_as(
        "catalog-index",
        "ci-no-root",
        site,
        |p| vec!["--plugin-root".into(), p.join("none").display().to_string()],
        &same,
    );
}
