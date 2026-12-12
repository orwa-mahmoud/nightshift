//! `ns template-status` stamps and checks owner templates as the shell runtime does.

mod support;

use std::path::Path;
use std::process::Command;

use support::{compare, Fixture};

fn stamp(rel: &str) -> String {
    let script = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../plugins/nightshift/runtime/template-status.sh");
    let out = Command::new("bash")
        .arg(script)
        .args(["stamp", rel])
        .output()
        .expect("bash runs");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn template_status_matches_the_shell_runtime() {
    let plugin = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift");
    // SAFETY of intent: the tests in this file run one at a time and only read this variable.
    std::env::set_var(
        "NIGHTSHIFT_PLUGIN_ROOT",
        std::fs::canonicalize(&plugin).expect("the plugin resolves"),
    );
    let rel = "skills/nightshift/references/receipts/morning.md";
    let current = stamp(rel);
    assert!(
        current.starts_with("<!-- nightshift-template: "),
        "the shell stamps {rel}: {current}"
    );
    let site = Fixture::new("templates");
    site.file("state-version", "3\n");
    site.file("runs/night/punch-list.md", "# Punch List\n");
    site.file(
        "rules.json",
        "{\"receipts\": {\"templatePath\": \".nightshift/t/receipt.md\"}, \"handoff\": {\"templatePath\": \".nightshift/t/handoff.md\"}, \"archive\": {\"templatePath\": \".nightshift/t/gone.md\", \"historyTemplatePath\": \".nightshift/t/none.md\"}, \"catalogs\": {\"gates\": {\"template\": \".nightshift/t/plain.md\"}, \"shifts\": {\"template\": \".nightshift/t/old.md\"}}}\n",
    );
    site.file("t/receipt.md", &format!("{current}body\n"));
    site.file(
        "t/old.md",
        &format!(
            "<!-- nightshift-template: {rel} 0.1.0 {} -->\nx\n",
            "0".repeat(64)
        ),
    );
    site.file(
        "t/gone.md",
        "<!-- nightshift-template: skills/none.md 0.1.0 abc -->\n",
    );
    site.file("t/plain.md", "no marker\n");
    let dir = site.project.to_string_lossy().into_owned();
    for args in [
        vec!["--project", dir.as_str()],
        vec!["--project", dir.as_str(), "check"],
        vec!["stamp", rel],
        vec!["stamp", "../x"],
        vec!["stamp", "no/such.md"],
        vec!["stamp"],
        vec!["--bogus"],
    ] {
        compare("template-status", &site, Some("night"), &args);
    }
}
