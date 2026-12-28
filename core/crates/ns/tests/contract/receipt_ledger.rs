//! Sessions reach an item's ledger and receipt as the shell writes them: a first session on a new
//! receipt, the same session again, a repeated checkpoint, a second host, Cursor turns set on one
//! session, a write interrupted after its journal, and an older receipt folded into its first
//! section. A single-shift site with a receipts repository learns to ignore the ledger.

use std::path::Path;
use std::process::Command;

use nightshift_application::receipt::receipt_ledger as ledger;

use crate::support::Fixture;

fn shell(site: &Fixture, call: &str, args: &[&str]) {
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift/lib/lib.sh");
    let status = {
        let mut command = Command::new("bash");
        command
            .arg("-c")
            .arg(format!(". '{}'; {call}", lib.display()))
            .arg("bash")
            .args(args)
            .current_dir(&site.project)
            .env("NIGHTSHIFT_SHIFT", "night");
        crate::recorded::shell(&mut command)
    };
    assert!(status.success(), "{call} {args:?}");
}

fn tree(site: &Fixture) -> Vec<(String, String)> {
    let root = site.project.join(".nightshift");
    let mut out = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir)
            .expect("the folder reads")
            .filter_map(Result::ok)
        {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let rel = crate::support::fixture_path(path.strip_prefix(&root).expect("inside"));
                out.push((rel, std::fs::read_to_string(&path).unwrap_or_default()));
            }
        }
    }
    out.sort();
    out
}

const LEGACY: &str = "# 3. Old item\n\nDid the thing.\n\n| Tokens | Amount |\n| --- | ---: |\n| input | 1.2k |\n\n<!-- tokens 1200 0 50 300 - -->\nclaude opus · 1 segment. Overlap.\n\n| Time | |\n| --- | --- |\n| working | 12m 0s |\n| span | 2026-11-01T10:00Z → 2026-11-01T10:12Z |\n";

fn steps(site: &Fixture, receipts: &str, native: bool) {
    let first = format!("{receipts}/01-first-aa11.md");
    let old = format!("{receipts}/03-old-cc33.md");
    let p = |rel: &str| site.project.join(".nightshift").join(rel);
    let rows = [
        (first.as_str(), "1. First", "s-1 1797000000 1797000600 500 1200 40 switched-away cw=10 cr=900 rea=- paused=0 host=claude/opus effort=high checkpoint=g:1"),
        (first.as_str(), "1. First", "s-1 1797000000 1797000600 500 1200 40 switched-away cw=10 cr=900 rea=- paused=0 host=claude/opus effort=high checkpoint=g:1"),
        (first.as_str(), "1. First", "s-1 1797000000 1797000700 600 1300 41 switched-away checkpoint=g:1"),
        (first.as_str(), "1. First", "s-2 1797001000 1797001900 900 - - ticked cw=- cr=- rea=- paused=0 host=cursor effort=xhigh checkpoint=g:2 commits=abc"),
        (old.as_str(), "3. Old item", "s-3 1797002000 1797002300 300 10 2 ticked cw=0 cr=0 rea=0 paused=0 host=claude/opus checkpoint=g:3"),
    ];
    for (receipt, label, row) in rows {
        if native {
            ledger::add_session(&p(receipt), label, row, Some("night"))
                .expect("the session is added");
        } else {
            let f: Vec<&str> = row.splitn(8, ' ').collect();
            let path = p(receipt).display().to_string();
            let mut args = vec![path.as_str(), label];
            args.extend(&f);
            shell(site, "ns_receipt_add_session \"$@\"", &args);
        }
    }
    let path = p(&first).display().to_string();
    if native {
        ledger::set_turns(
            &p(&first),
            "1. First",
            "g:2",
            "t1/input=500,output=20/P01;P02\nt2/input=7/P01",
            "grok",
        )
        .expect("the turns are set");
    } else {
        shell(
            site,
            "ns_receipt_set_turns \"$@\"",
            &[
                &path,
                "1. First",
                "g:2",
                "t1/input=500,output=20/P01;P02\nt2/input=7/P01",
                "grok",
            ],
        );
    }
}

fn interrupted(site: &Fixture, ledger_dir: &str, receipt: &str, native: bool) {
    let dir = site.project.join(".nightshift").join(ledger_dir);
    // A journal carries the whole checkpoint: the item's label, then every session line.
    let lines = std::fs::read_to_string(dir.join("01-first-aa11.md.tsv")).expect("the ledger");
    let journal =
        format!("1. First\n{lines}s-9 1797003000 1797003100 100 5 5 ticked checkpoint=g:9\n");
    std::fs::write(dir.join("01-first-aa11.md.tsv.pending"), journal).expect("the journal");
    let receipt = site
        .project
        .join(".nightshift")
        .join(receipt)
        .join("01-first-aa11.md");
    if native {
        ledger::refresh(&receipt).expect("the journal is finished");
    } else {
        shell(
            site,
            "ns_receipt_refresh \"$1\"",
            &[&receipt.display().to_string()],
        );
    }
}

#[test]
fn sessions_are_recorded_as_the_shell_records_them() {
    std::env::set_var("NIGHTSHIFT_SHIFT", "night");
    for (layout, receipts, sessions) in [
        (
            "3",
            "shifts/night/receipts",
            "shifts/night/runtime/item-sessions",
        ),
        ("", "receipts", ".item-sessions"),
    ] {
        let sites = [
            Fixture::new(&format!("ledger-shell-{layout}")),
            Fixture::new(&format!("ledger-native-{layout}")),
        ];
        for site in &sites {
            if layout.is_empty() {
                site.file(".git/HEAD", "ref: refs/heads/main\n");
                site.file(".gitignore", "run/\n");
            } else {
                site.file("state-version", "5\n");
                site.file("shifts/night/punch-list.md", "# Punch List — night\n");
            }
            site.file(&format!("{receipts}/03-old-cc33.md"), LEGACY);
        }
        steps(&sites[0], receipts, false);
        steps(&sites[1], receipts, true);
        interrupted(&sites[0], sessions, receipts, false);
        interrupted(&sites[1], sessions, receipts, true);
        let theirs = tree(&sites[0]);
        let file = |rel: &str| {
            theirs
                .iter()
                .find(|(p, _)| p == rel)
                .map(|(_, t)| t.clone())
        };
        assert!(
            file(&format!("{sessions}/01-first-aa11.md.tsv")).is_some_and(|t| t.contains("s-9")),
            "the shell's ledger: {theirs:?}"
        );
        assert!(
            file(&format!("{receipts}/01-first-aa11.md"))
                .is_some_and(|t| t.contains("**Sessions**") && t.contains("turn=t1")),
            "the shell's receipt: {:?}",
            file(&format!("{receipts}/01-first-aa11.md"))
        );
        assert!(
            file(&format!("{sessions}/01-first-aa11.md.tsv.pending")).is_none(),
            "the shell's journal is gone"
        );
        if layout.is_empty() {
            assert!(
                file(".gitignore").is_some_and(|t| t.contains(".item-sessions/")),
                "the shell's ignore file"
            );
        }
        assert_eq!(tree(&sites[1]), theirs, "layout {layout:?}");
    }
}

#[test]
fn receipts_follow_their_items_renames_as_the_shell_moves_them() {
    std::env::set_var("NIGHTSHIFT_SHIFT", "night");
    let list = "# Punch List — night\n\n## Items\n\n- [ ] **1. Renamed first.** <!-- id: aa11 -->\n- [x] **2. Second.** <!-- id: bb22 -->\n- [ ] **3. Third, now longer.** <!-- id: cc33 -->\n- [ ] **4. Taken.** <!-- id: dd44 -->\n";
    let sites = [Fixture::new("rename-shell"), Fixture::new("rename-native")];
    for site in &sites {
        site.file("state-version", "5\n");
        site.file("shifts/night/punch-list.md", list);
        site.file(
            "shifts/night/receipts/01-first-aa11.md",
            "# 1. First\n\n![shot](./01-first-aa11/a.png)\n",
        );
        site.file("shifts/night/receipts/01-first-aa11/a.png", "png");
        site.file(
            "shifts/night/receipts/morning-2026-12-12.md",
            "- [1](./01-first-aa11.md) [ev](./01-first-aa11/)\n",
        );
        site.file(
            "shifts/night/runtime/item-sessions/01-first-aa11.md.tsv",
            "s-1 1797000000 1797000600 500 10 2 switched-away checkpoint=g:1\n",
        );
        site.file("shifts/night/receipts/02-second-bb22.md", "# 2. Second\n");
        site.file("shifts/night/receipts/03-third.md", "# 3. Third\n");
        site.file("shifts/night/receipts/04-old-dd44.md", "# 4. Old\n");
        site.file("shifts/night/receipts/04-taken-dd44.md", "# someone else\n");
    }
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift/lib/lib.sh");
    let status = {
        let mut command = Command::new("bash");
        command
            .arg("-c")
            .arg(format!(". '{}'; ns_receipts_rename \"$1\"", lib.display()))
            .arg("bash")
            .arg(&sites[0].project)
            .env("NIGHTSHIFT_SHIFT", "night");
        crate::recorded::shell(&mut command)
    };
    let site = nightshift_application::project::site::Site::open(
        &sites[1].project,
        Some("night".to_owned()),
    )
    .expect("the site opens");
    assert_eq!(ledger::rename_receipts(&site).is_ok(), status.success());
    let theirs = tree(&sites[0]);
    assert!(
        theirs
            .iter()
            .any(|(p, _)| p.ends_with("01-renamed-first-aa11/a.png")),
        "the shell moved the evidence: {theirs:?}"
    );
    assert_eq!(tree(&sites[1]), theirs);
}
