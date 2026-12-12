//! `ns shift-policy get` reads the snapshot as the shell runtime does: the canonical document, an
//! absent file, and each kind of malformed snapshot with the field it names.

mod support;

use support::{compare, Fixture};

const GOOD: &str = r#"{"toolingPolicy":"existing-tools","schemaVersion":1,"shiftId":"0123456789abcdef","createdAt":"2026-12-12T00:00:00Z","source":"composition","verificationLevel":"final","deadlineEpoch":1765500000,"budgets":{"item-1":3600},"receipts":{"evidence":{"check":"block"}},"workers":{"coordinator":{"model":"opus"}},"launchScope":"bypassPermissions","note":null}"#;

#[test]
fn get_matches_the_shell_runtime() {
    let cases = [
        ("valid", Some(GOOD.replace(",\"note\":null", ""))),
        (
            "unicode",
            Some(GOOD.replace(
                ",\"note\":null",
                ",\"catalogs\":{\"gates\":{\"template\":\"é\"}}",
            )),
        ),
        ("unknown-field", Some(GOOD.to_owned())),
        ("not-json", Some("{".to_owned())),
        ("array", Some("[]".to_owned())),
        (
            "bad-id",
            Some(
                GOOD.replace(",\"note\":null", "")
                    .replace("0123456789abcdef", "XYZ"),
            ),
        ),
        (
            "bad-budget",
            Some(GOOD.replace(",\"note\":null", "").replace("3600", "\"1h\"")),
        ),
        ("absent", None),
    ];
    for (name, policy) in cases {
        let site = Fixture::new(name);
        site.file("state-version", "3\n");
        site.file("runs/night/punch-list.md", "# Punch List — night\n");
        if let Some(text) = policy {
            site.file("runs/night/run/shift-policy.json", &text);
        }
        let dir = site.project.to_string_lossy().into_owned();
        compare(
            "shift-policy",
            &site,
            Some("night"),
            &["--project", &dir, "get"],
        );
        compare("shift-policy", &site, Some("night"), &["get", "get"]);
        compare("shift-policy", &site, Some("night"), &["--bogus"]);
    }
}

const RULES: &str = r#"{
  "watchMinutes": 15,
  "expectedEmail": "a@b.c",
  "protectedDirs": "",
  "elevation": {"sudo": {"policy": "deny", "pattern": "^sudo "}, "daemons": {"pattern": "x"}},
  "shift": {"hours": 6, "copyIn": [".env", "a b"], "isolation": "worktree"},
  "receipts": {"evidence": {"check": "report"}},
  "catalogs": {"gates": {"paths": ["g"], "template": "t.md"}},
  "workers": {"coordinator": {"model": "opus", "fallback": [{"model": "b", "host": "a"}]}}
}
"#;

const SNAPSHOT: &str = r#"{"schemaVersion":1,"shiftId":"0123456789abcdef","createdAt":"2026-12-12T00:00:00Z","source":"composition","verificationLevel":"final","toolingPolicy":"existing-tools","allowances":[{"category":"containers","scope":"exact-plan","provenance":"one-shift","plan":{"workTarget":"/w","digest":"0000000000000000000000000000000000000000000000000000000000000000","commands":["docker run x"]}},{"category":"sudo","scope":"category","provenance":"rules"}],"shift":{"hours":2,"copyIn":[]},"workers":{"helper":{"fallback":[{"model":"z","host":"cursor"}]}}}"#;

#[test]
fn resolve_matches_the_shell_runtime() {
    let cases = [
        ("none", None, None),
        ("rules", Some(RULES), None),
        ("both", Some(RULES), Some(SNAPSHOT)),
        ("snapshot", None, Some(SNAPSHOT)),
        (
            "broken-rules",
            Some("{\"watchMinutes\": 15,}"),
            Some(SNAPSHOT),
        ),
    ];
    for (name, rules, snapshot) in cases {
        let site = Fixture::new(&format!("resolve-{name}"));
        site.file("state-version", "3\n");
        site.file("runs/night/punch-list.md", "# Punch List — night\n");
        if let Some(rules) = rules {
            site.file("rules.json", rules);
        }
        if let Some(snapshot) = snapshot {
            site.file("runs/night/run/shift-policy.json", snapshot);
        }
        compare("shift-policy", &site, Some("night"), &["resolve"]);
        compare(
            "shift-policy",
            &site,
            Some("night"),
            &["resolve", "--table"],
        );
    }
}
