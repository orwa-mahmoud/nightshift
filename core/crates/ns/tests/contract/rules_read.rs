//! The strict rules reader reads every document exactly as the shell's rules-read.awk does: the
//! same rows for an accepted document, the same reason for one that fails closed.

use std::path::Path;
use std::process::Command;

use nightshift_domain::rules::{scan, Row};

fn awk(text: &str) -> String {
    let script = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../plugins/nightshift/lib/rules-read.awk");
    let dir = std::env::temp_dir().join(format!("ns-rules-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("the folder is created");
    let file = dir.join("rules.json");
    std::fs::write(&file, text).expect("the document is written");
    let out = {
        let mut command = Command::new("awk");
        command
            .args(["-v", "mode=rules", "-f"])
            .arg(&script)
            .arg(&file);
        crate::recorded::shell(&mut command, None)
    };
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn native(text: &str) -> String {
    match scan(text) {
        Ok(rows) => rows.iter().map(|r: &Row| r.line() + "\n").collect(),
        Err(reason) => format!("ERR\t{reason}\n"),
    }
}

#[test]
fn the_reader_matches_the_shell_on_every_shape() {
    let template = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../plugins/nightshift/config/nightshift-rules-template.json"),
    )
    .expect("the template reads");
    let documents = [
        template.as_str(),
        "{}",
        "",
        "  \n",
        "[1]",
        "{\"a\": 1,}",
        "{\"a\": [\"x\",]}",
        "{\"a\": 1 # note\n}",
        "{\"a\": /* x */ 1}",
        "{\"a\": 1.5}",
        "{\"a\": 1e3}",
        "{\"a\": -1}",
        "{\"a\": 01}",
        "{\"a\": null}",
        "{\"a\": tru}",
        "{\"a\": {}}",
        "{\"a\": \"x",
        "{\"a\": \"tab\there\"}",
        "{\"a\": \"esc \\u00e9 \\n \\\" \\/\"}",
        "{\"a\": \"bad \\q\"}",
        "{\"a\" 1}",
        "{\"a\": 1",
        "{\"a\": 1} x",
        "{\"a\": [1]}",
        "{\"a\": [\"x\", \"y\"], \"b\": true, \"c\": false, \"d\": 0}",
        "{\"shift\": {\"hours\": null, \"isolation\": \"worktree\", \"copyIn\": [\".env\"], \"x\": {}}}",
        "{\"receipts\": {\"evidence\": {\"check\": \"block\", \"deep\": {}}}}",
        "{\"catalogs\": {\"gates\": {\"paths\": [\"a\"], \"template\": \"t\"}}}",
        "{\"toolDeny\": {\"AskUserQuestion\": \"park it\"}}",
        "{\"toolDeny\": {\"x\": 1}}",
        "{\"elevation\": {\"sudo\": {\"allow\": \"^apt \"}}}",
        "{\"retention\": {\"archiveDays\": 30}}",
        "{\"retention\": {\"archiveDays\": \"30\"}}",
        "{\"workers\": {\"coordinator\": {\"host\": \"claude\", \"model\": \"opus\", \"waitMinutes\": 20, \"fallback\": [{\"model\": \"b\", \"host\": \"a\", \"model\": \"c\"}]}}}",
        "{\"workers\": {\"helper\": {\"waitMinutes\": 3}}}",
        "{\"workers\": {\"helper\": {\"fallback\": [1]}}}",
        "{\"workers\": {\"helper\": {\"fallback\": {}}}}",
        "{\"workers\": {\"custom\": {\"my-cli\": {\"command\": \"run it\", \"usage\": {\"format\": \"json\"}}}}}",
        "{\"workers\": {\"custom\": {\"my-cli\": {}}}}",
        "{\"workers\": {\"custom\": {\"My\": {\"command\": \"x\"}}}}",
        "{\"workers\": {\"custom\": {\"a\": {\"command\": \"\"}}}}",
        "{\"workers\": {\"custom\": {\"a\": {\"command\": \"x\"}, \"a\": {\"command\": \"y\"}}}}",
        "{\"workers\": {\"bad.role\": {}}}",
        "{\"key\twith tab\": 1}",
        "{\"key\twith tab\" 1}",
    ];
    for doc in documents {
        assert_eq!(
            native(doc),
            awk(doc),
            "the reader disagrees with rules-read.awk on {doc:?}"
        );
    }
}
