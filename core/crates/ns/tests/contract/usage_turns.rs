//! The Cursor turn ledger, the cursor-turn record and the span helpers behave as the shell's.

use std::path::Path;
use std::process::Command;

use crate::support::Fixture;
use nightshift_domain::usage_turns::{bound_source, dec, enc, span_fields};
use nightshift_infra::site::Site;
use nightshift_infra::usage;

fn shell(site: &Fixture, call: &str, args: &[&str]) -> String {
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift/lib/lib.sh");
    let out = {
        let mut command = Command::new("bash");
        command
            .arg("-c")
            .arg(format!(". '{}'; {call}", lib.display()))
            .arg("bash")
            .arg(site.project.join(".nightshift"))
            .args(args)
            .env("NIGHTSHIFT_RUN", "night");
        crate::recorded::shell(&mut command, None)
    };
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn read(site: &Fixture, name: &str) -> String {
    std::fs::read_to_string(
        site.project
            .join(".nightshift/runs/night/run/usage")
            .join(name),
    )
    .unwrap_or_default()
}

#[test]
fn the_turn_ledger_matches_the_shell() {
    let shell_site = Fixture::new("turns-shell");
    let native_site = Fixture::new("turns-native");
    let marks = "900\tarm\t\t\t\tgen\n1000\t1. One; with @ and /\tinput=1\ttick\t\n1100\t2. Two\tinput=2\tswitch\t\n1200\t2. Two\tinput=3\ttick\t\n";
    for site in [&shell_site, &native_site] {
        site.file("state-version", "3\n");
        site.file("runs/night/punch-list.md", "# Punch List — night\n");
        site.file("runs/night/run/usage/marks.tsv", marks);
    }
    std::env::set_var("NIGHTSHIFT_RUN", "night");
    let native =
        Site::open(&native_site.project, Some("night".to_owned())).expect("the site opens");
    for id in ["t1", "t1", "t2", "t1"] {
        assert_eq!(
            usage::cursor_turn(&native, id),
            shell(&shell_site, "ns_usage_cursor_turn \"$1\" \"$2\"", &[id]),
            "the turn {id}"
        );
        assert_eq!(
            read(&native_site, "cursor-turn"),
            read(&shell_site, "cursor-turn")
        );
    }
    let label = "1. One; with @ and /";
    let covered = format!("{}@2;{}@open", enc(label), enc("2. Two"));
    for (id, fields, cov) in [
        ("t1", "input=5", covered.as_str()),
        ("t2", "input=7", ""),
        ("t1", "input=9", "ignored"),
        ("t3", "output=1", ""),
    ] {
        shell(&shell_site, "ns_usage_turn_note \"$@\"", &[id, fields, cov]);
        usage::turn_note(&native, id, fields, cov).expect("the turn is noted");
        assert_eq!(
            read(&native_site, "turns.tsv"),
            read(&shell_site, "turns.tsv"),
            "the ledger after {id}"
        );
    }
    assert_eq!(
        usage::turn_covered(&native, "t1"),
        shell(&shell_site, "ns_usage_turn_covered \"$1\" \"$2\"", &["t1"])
    );
    for (l, m) in [("2. Two", "4"), (label, "2")] {
        shell(&shell_site, "ns_usage_turn_resolve \"$@\"", &[l, m]);
        usage::turn_resolve(&native, l, m).expect("the turns resolve");
        assert_eq!(
            read(&native_site, "turns.tsv"),
            read(&shell_site, "turns.tsv"),
            "the ledger after resolving {l}"
        );
        assert_eq!(
            usage::turns_for(&native, l, m),
            shell(&shell_site, "ns_usage_turns_for \"$@\"", &[l, m]),
            "the turns for {l}"
        );
    }
}

#[test]
fn the_span_helpers_match_the_shell() {
    let shell_site = Fixture::new("helpers-shell");
    shell_site.file("state-version", "3\n");
    let native_site = &shell_site;
    let odd = "a %b/c;d@e\tf";
    assert_eq!(
        enc(odd),
        shell(&shell_site, "ns_usage_turn_enc \"$2\"", &[odd])
    );
    assert_eq!(dec(&enc(odd)), odd);
    let (earlier, later) = (
        "claude/opus:input=5;cursor/grok:input=1",
        "claude/opus:input=9,output=2;codex/gpt:input=4;cursor/grok:input=6",
    );
    for (skip, sources) in [
        ("", ""),
        ("cursor", ""),
        ("", "claude/opus+codex/gpt"),
        ("claude", "claude/opus"),
    ] {
        assert_eq!(
            span_fields(earlier, later, skip, sources),
            shell(
                &shell_site,
                "ns_usage_span_fields \"$2\" \"$3\" \"$4\" \"$5\"",
                &[earlier, later, skip, sources]
            ),
            "skip {skip:?} sources {sources:?}"
        );
    }
    let table = "s.jsonl\tclaude\topus\ttranscript-incremental\t1\t\tinput=1\t\ns.jsonl#5\tclaude\t\ttranscript-incremental\t1\t\tinput=2\t\ncursor:c1:g\tcursor\tgrok\tstop-payload\t\t\tinput=3\t\n";
    std::fs::write(native_site.project.join("segments.tsv"), table).expect("the table is written");
    let file = native_site.project.join("segments.tsv");
    let awk = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../plugins/nightshift/lib/usage-bound-source.awk");
    for (host, kind, id) in [
        ("claude", "transcript", "s.jsonl"),
        ("cursor", "payload", "cursor:c1"),
        ("codex", "transcript", "x"),
    ] {
        let out = {
            let mut command = Command::new("awk");
            command
                .args([
                    "-F",
                    "\t",
                    "-v",
                    &format!("host={host}"),
                    "-v",
                    &format!("source_kind={kind}"),
                    "-f",
                ])
                .arg(&awk)
                .arg(&file)
                .env("NS_USAGE_BOUND_ID", id);
            crate::recorded::shell(&mut command, None)
        };
        assert_eq!(
            bound_source(table, host, kind, id),
            String::from_utf8_lossy(&out.stdout),
            "the source for {id}"
        );
    }
}
