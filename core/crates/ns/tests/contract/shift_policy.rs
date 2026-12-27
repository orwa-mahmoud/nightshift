//! `ns shift-policy get` reads the snapshot as the shell runtime does: the canonical document, an
//! absent file, and each kind of malformed snapshot with the field it names.

use crate::support::{compare, Fixture};

const GOOD: &str = r#"{"toolingPolicy":"existing-tools","schemaVersion":1,"shiftId":"0123456789abcdef","createdAt":"2026-12-12T00:00:00Z","source":"composition","verificationLevel":"final","deadlineEpoch":1765500000,"budgets":{"item-1":3600},"receipts":{"evidence":{"check":"block"}},"agents":{"coordinator":{"model":"opus"}},"launchScope":"bypassPermissions","note":null}"#;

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
        site.file("state-version", "5\n");
        site.file("shifts/night/punch-list.md", "# Punch List — night\n");
        if let Some(text) = policy {
            site.file("shifts/night/runtime/shift-policy.json", &text);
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
  "agents": {"coordinator": {"model": "opus", "fallback": [{"model": "b", "host": "a"}]}}
}
"#;

const SNAPSHOT: &str = r#"{"schemaVersion":1,"shiftId":"0123456789abcdef","createdAt":"2026-12-12T00:00:00Z","source":"composition","verificationLevel":"final","toolingPolicy":"existing-tools","allowances":[{"category":"containers","scope":"exact-plan","provenance":"one-shift","plan":{"workTarget":"/w","digest":"0000000000000000000000000000000000000000000000000000000000000000","commands":["docker run x"]}},{"category":"sudo","scope":"category","provenance":"rules"}],"shift":{"hours":2,"copyIn":[]},"agents":{"builder":{"fallback":[{"model":"z","host":"cursor"}]}}}"#;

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
        site.file("state-version", "5\n");
        site.file("shifts/night/punch-list.md", "# Punch List — night\n");
        if let Some(rules) = rules {
            site.file("rules.json", rules);
        }
        if let Some(snapshot) = snapshot {
            site.file("shifts/night/runtime/shift-policy.json", snapshot);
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

#[test]
fn defaults_get_matches_the_shell_runtime() {
    let cases: [(&str, Option<&str>, Option<&str>); 6] = [
        ("none", None, None),
        (
            "legacy",
            Some(
                r#"{"schemaVersion":1,"verificationProfile":"strict","hours":4,"toolingPolicy":"review-missing","execution":"review-first","updatedAt":"2026-01-01T00:00:00Z"}"#,
            ),
            None,
        ),
        (
            "legacy-bad",
            Some(r#"{"verificationProfile":"slow","hours":4}"#),
            None,
        ),
        ("legacy-not-json", Some("{"), None),
        (
            "rules",
            Some(r#"{"hours":4}"#),
            Some(
                r#"{"shift": {"verificationProfile": "balanced", "hours": null, "execution": "review-first"}}"#,
            ),
        ),
        (
            "rules-only",
            None,
            Some(r#"{"shift": {"hours": 8, "toolingPolicy": "existing-tools"}}"#),
        ),
    ];
    for (name, legacy, rules) in cases {
        let site = Fixture::new(&format!("defaults-{name}"));
        site.file("state-version", "5\n");
        site.file("shifts/night/punch-list.md", "# Punch List — night\n");
        if let Some(legacy) = legacy {
            site.file("shift-defaults.json", legacy);
        }
        if let Some(rules) = rules {
            site.file("rules.json", rules);
        }
        compare("shift-policy", &site, Some("night"), &["defaults-get"]);
    }
}

#[test]
fn defaults_set_matches_the_shell_runtime() {
    use crate::support::compare_writes;
    let site = |rules: Option<&'static str>, armed: bool| {
        move |f: &Fixture| {
            f.file("state-version", "5\n");
            f.file("shifts/night/punch-list.md", "# Punch List — night\n");
            if let Some(rules) = rules {
                f.file("rules.json", rules);
            }
            if armed {
                f.file("shifts/night/runtime/.shift-armed", "");
            }
        }
    };
    let rules = Some("{\n  \"watchMinutes\": 10,\n  \"shift\": {\"isolation\": \"worktree\", \"hours\": 2},\n  \"zeta\": \"é\",\n  \"alpha\": [\"b\", \"a\"]\n}\n");
    let with = |rest: &[&str]| {
        let rest: Vec<String> = rest.iter().map(|s| (*s).to_owned()).collect();
        move |p: &std::path::Path| {
            let mut args = vec![
                "--project".to_owned(),
                p.to_string_lossy().into_owned(),
                "defaults-set".to_owned(),
            ];
            args.extend(rest.clone());
            args
        }
    };
    compare_writes(
        "shift-policy",
        "set-all",
        site(rules, false),
        with(&[
            "--verificationProfile",
            "strict",
            "--hours",
            "6",
            "--toolingPolicy",
            "review-missing",
            "--execution",
            "review-first",
        ]),
    );
    compare_writes(
        "shift-policy",
        "set-null",
        site(rules, false),
        with(&["--hours", "null"]),
    );
    compare_writes("shift-policy", "set-none", site(rules, false), with(&[]));
    compare_writes(
        "shift-policy",
        "bad-profile",
        site(rules, false),
        with(&["--verificationProfile", "slow"]),
    );
    compare_writes(
        "shift-policy",
        "bad-hours",
        site(rules, false),
        with(&["--hours", "6h"]),
    );
    compare_writes(
        "shift-policy",
        "armed",
        site(rules, true),
        with(&["--hours", "3"]),
    );
    compare_writes(
        "shift-policy",
        "no-rules",
        site(None, false),
        with(&["--hours", "3"]),
    );
}

#[test]
fn set_writes_the_policy_the_shell_writes() {
    use crate::support::compare_writes_as;
    let candidate = r#"{"schemaVersion":1,"shiftId":"9f2c40ab77e51d63","createdAt":"2026-12-12T00:00:00Z","source":"composition","deadlineEpoch":null,"verificationLevel":"final","toolingPolicy":"existing-tools"}"#;
    let site = |list: &'static str, rules: bool, armed: bool, cand: &'static str| {
        move |f: &Fixture| {
            f.file("state-version", "5\n");
            f.file("shifts/night/punch-list.md", list);
            f.file("candidate.json", cand);
            if rules {
                f.file(
                    "rules.json",
                    "{\"shift\": {\"isolation\": \"worktree\", \"copyIn\": [\"a\"]}, \"handoff\": {\"view\": \"reviewer\"}, \"archive\": {\"layout\": \"name\"}}\n",
                );
            }
            if armed {
                f.file("shifts/night/runtime/.shift-armed", "");
            }
        }
    };
    let with = |file: &'static str| {
        move |p: &std::path::Path| {
            vec![
                "--project".to_owned(),
                p.display().to_string(),
                "set".to_owned(),
                "--from-json".to_owned(),
                p.join(".nightshift").join(file).display().to_string(),
            ]
        }
    };
    let ids = regex::Regex::new(r"id: [a-z][a-z0-9]{3}|\b[0-9a-f]{64}\b").expect("compiles");
    let normal = move |t: &str| crate::support::item_files_read_as_one(&ids.replace_all(t, "<id>"));
    let listed = "# Punch List — night\n\n## Shift contract\n\nWork it.\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n- [x] **2. Two.** <!-- id: bb22 -->\n";
    let bare = "# Punch List — night\n\n## Items\n\n- [ ] **1. One.**\n- [ ] **2. Two.**\n";
    compare_writes_as(
        "shift-policy",
        "pset-basic",
        site(listed, true, false, candidate),
        with("candidate.json"),
        &|t| t.to_owned(),
    );
    compare_writes_as(
        "shift-policy",
        "pset-norules",
        site(listed, false, false, candidate),
        with("candidate.json"),
        &|t| t.to_owned(),
    );
    compare_writes_as(
        "shift-policy",
        "pset-ids",
        site(bare, true, false, candidate),
        with("candidate.json"),
        &normal,
    );
    compare_writes_as(
        "shift-policy",
        "pset-armed",
        site(listed, true, true, candidate),
        with("candidate.json"),
        &|t| t.to_owned(),
    );
    compare_writes_as(
        "shift-policy",
        "pset-invalid",
        site(listed, true, false, r#"{"schemaVersion":2}"#),
        with("candidate.json"),
        &|t| t.to_owned(),
    );
    compare_writes_as(
        "shift-policy",
        "pset-empty",
        site(listed, true, false, ""),
        with("candidate.json"),
        &|t| t.to_owned(),
    );
    compare_writes_as(
        "shift-policy",
        "pset-missing",
        site(listed, true, false, candidate),
        with("nothing.json"),
        &|t| t.to_owned(),
    );
}
