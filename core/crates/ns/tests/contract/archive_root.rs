//! The archive root resolves, and is refused, as the shell resolves and refuses it.

use std::process::Command;

use crate::support::{spelled, Fixture};
use nightshift_application::filing::archive::root;
use nightshift_application::project::site::Site;

fn shell(site: &Fixture) -> (String, i32) {
    let lib = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../plugins/nightshift/lib/lib.sh");
    let out = {
        let mut command = Command::new("bash");
        command
            .arg("-c")
            .arg(format!(". '{}'; ns_archive_root \"$1\"", lib.display()))
            .arg("bash")
            .arg(&site.project)
            .env("NIGHTSHIFT_SHIFT", "night");
        crate::recorded::shell(&mut command)
    };
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        out.status.code().unwrap_or(-1),
    )
}

/// A case: its name, then the rules, snapshot and ending marker it holds.
type Case = (
    &'static str,
    Option<&'static str>,
    Option<&'static str>,
    Option<&'static str>,
);

#[test]
fn the_archive_root_matches_the_shell() {
    let snapshot = r#"{"schemaVersion":1,"shiftId":"0123456789abcdef","createdAt":"2026-12-12T00:00:00Z","source":"composition","verificationLevel":"final","toolingPolicy":"existing-tools","archive":{"root":"frozen-history"}}"#;
    let cases: [Case; 7] = [
        ("default", None, None, None),
        (
            "owner",
            Some(r#"{"archive": {"root": "history"}}"#),
            None,
            None,
        ),
        (
            "live",
            Some(r#"{"archive": {"root": "shifts/night/receipts"}}"#),
            None,
            None,
        ),
        (
            "hidden",
            Some(r#"{"archive": {"root": "a/.hidden"}}"#),
            None,
            None,
        ),
        (
            "outside",
            Some(r#"{"archive": {"root": "../outside"}}"#),
            None,
            None,
        ),
        (
            "frozen",
            Some(r#"{"archive": {"root": "history"}}"#),
            Some(snapshot),
            None,
        ),
        (
            "ended",
            Some(r#"{"archive": {"root": "history"}}"#),
            None,
            Some("shiftId=x\narchiveRoot=ended-history\n"),
        ),
    ];
    for (name, rules, policy, ended) in cases {
        let site = Fixture::new(&format!("archive-{name}"));
        site.file("state-version", "5\n");
        site.file("shifts/night/punch-list.md", "# Punch List\n");
        if let Some(rules) = rules {
            site.file("rules.json", rules);
        }
        if let Some(policy) = policy {
            site.file("shifts/night/runtime/shift-policy.json", policy);
        }
        if let Some(ended) = ended {
            site.file("shifts/night/runtime/.ended", ended);
        }
        let (expected, code) = shell(&site);
        let native = Site::open(&site.project, Some("night".to_owned())).expect("the site opens");
        let actual = root(&native).map(|p| p.to_string_lossy().into_owned());
        assert_eq!(
            spelled(actual.as_deref().unwrap_or_default()),
            spelled(&expected),
            "the root for {name}"
        );
        assert_eq!(actual.is_some(), code == 0, "the status for {name}");
    }
}
