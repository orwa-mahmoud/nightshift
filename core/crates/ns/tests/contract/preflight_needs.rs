//! `ns preflight-needs` reads tonight's open items as the shell does: every category, ticked and
//! stopped boxes skipped, work orders under any heading, owner patterns old and new, a pattern
//! `grep -E` refuses, policy verdicts, both formats, and the usage errors.

use std::path::Path;

use crate::support::{compare_writes, compare_writes_named, Fixture};

const TEMPLATE: &str =
    include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json");

const LIST: &str = "# Punch List — night\n\n## Shift contract\n\n- Run `sudo` never.\n\n## Items\n\n- [x] **1. Done.** Ran sudo make install.\n- [ ] **2. Containers.** <!-- id: aa11 -->\n  - Run `docker compose up -d` and `npm install -g pnpm`.\n- [-] **3. Stopped.** brew install jq\n- [ ] **4. Plain\tword \u{1}item.**\n  - Done when: tests pass.\n## Notes\n\nsudo here is not an item.\n";

const ORDERS: &str = "# Work orders\n\n## Work order\n\n- [ ] Start the db with systemctl start postgresql\n\n## Another\n\n- [ ] gh auth login then ship\n- [x] sudo reboot\n";

/// The template with its elevation block replaced by `elevation`.
fn rules(f: &Fixture, elevation: &str) {
    let start = TEMPLATE
        .find("  \"elevation\": {")
        .expect("an elevation block");
    let end = start + TEMPLATE[start..].find("\n  },\n").expect("its end") + 6;
    let text = format!(
        "{}  \"elevation\": {elevation},\n{}",
        &TEMPLATE[..start],
        &TEMPLATE[end..]
    );
    f.file("rules.json", &text);
}

fn site(f: &Fixture) {
    f.file("state-version", "3\n");
    f.file("runs/night/punch-list.md", LIST);
    f.file("staging/work-orders.md", ORDERS);
}

fn args(rest: &'static [&'static str]) -> impl Fn(&Path) -> Vec<String> {
    move |p| {
        let mut v = vec!["--project".to_owned(), p.display().to_string()];
        v.extend(rest.iter().map(|s| (*s).to_owned()));
        v
    }
}

#[test]
fn preflight_needs_reads_the_open_items_as_the_shell_does() {
    let night = |name: &str, build: &dyn Fn(&Fixture), rest: &'static [&'static str]| {
        compare_writes_named(
            "preflight-needs",
            name,
            Some("night"),
            build,
            args(rest),
            &str::to_owned,
        );
    };
    for rest in [&[][..], &["--json"][..], &["--json", "--text"][..]] {
        night("pn-plain", &site, rest);
    }
    compare_writes("preflight-needs", "pn-unnamed", site, args(&[]));
    let owner = |f: &Fixture| {
        site(f);
        rules(
            f,
            r#"{"sudo": {"policy": "allow"}, "containers": {"policy": "deny", "pattern": "compose[[:space:]]+up"}, "global-packages": {"policy": "deny"}, "daemons": {"policy": "deny", "pattern": "postgres"}}"#,
        );
    };
    for rest in [&[][..], &["--json"][..]] {
        night("pn-owner", &owner, rest);
    }
    let broken = |f: &Fixture| {
        site(f);
        rules(
            f,
            r#"{"daemons": {"policy": "deny", "pattern": "(unclosed"}}"#,
        );
    };
    for rest in [&[][..], &["--json"][..]] {
        night("pn-broken", &broken, rest);
    }
    let exact = |f: &Fixture| {
        site(f);
        f.file(
            "runs/night/run/shift-policy.json",
            r#"{"schemaVersion":1,"shiftId":"0123456789abcdef","createdAt":"2026-12-12T00:00:00Z","source":"composition","verificationLevel":"final","toolingPolicy":"existing-tools","allowances":[{"category":"containers","scope":"exact-plan","provenance":"one-shift","plan":{"workTarget":"/w","digest":"0000000000000000000000000000000000000000000000000000000000000000","commands":["docker run x"]}}],"shift":{"hours":2,"copyIn":[]}}"#,
        );
    };
    night("pn-exact", &exact, &[]);
    compare_writes("preflight-needs", "pn-empty", |_| {}, args(&[]));
    compare_writes(
        "preflight-needs",
        "pn-orders-only",
        |f| f.file("work-orders.md", ORDERS),
        args(&["--json"]),
    );
}

#[test]
fn preflight_needs_refuses_as_the_shell_refuses() {
    compare_writes("preflight-needs", "pn-bogus", site, args(&["--bogus"]));
    compare_writes("preflight-needs", "pn-help", site, args(&["--help"]));
    compare_writes("preflight-needs", "pn-no-value", site, |_| {
        vec!["--project".to_owned()]
    });
    compare_writes(
        "preflight-needs",
        "pn-bad-link",
        |f| f.file(".nightshift-link", "relative/path\n"),
        args(&[]),
    );
    compare_writes("preflight-needs", "pn-no-project", site, |p| {
        vec![
            "--project".to_owned(),
            p.join("missing").display().to_string(),
        ]
    });
}
