//! A receipt's runtime section reads and redraws as the shell's programs do, on every real receipt
//! the developer's laptop holds, live and filed: the session data it carries, the section drawn
//! back under its heading, the lines the model wrote, the stacked blocks of older receipts read as
//! sessions, and turns set on one session.

use std::path::{Path, PathBuf};
use std::process::Command;

use nightshift_domain::receipt_sessions as rs;

fn lib() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift/lib")
}

fn awk(program: &str, vars: &[(&str, &str)], file: &Path) -> String {
    let mut command = Command::new("awk");
    for (k, v) in vars {
        command.arg("-v").arg(format!("{k}={v}"));
    }
    let out = command
        .arg("-f")
        .arg(lib().join(program))
        .arg(file)
        .output()
        .expect("awk runs");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn shell(call: &str, args: &[&str]) -> String {
    let out = Command::new("bash")
        .arg("-c")
        .arg(format!(". '{}'; {call}", lib().join("lib.sh").display()))
        .arg("bash")
        .args(args)
        .output()
        .expect("bash runs");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn receipts(limit: usize) -> Vec<PathBuf> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let found = Command::new("find")
        .args([
            "Developer/oss/nightshift/.nightshift",
            "Developer/sample/.nightshift",
            "Developer/oss/adapttable/.nightshift",
        ])
        .args(["-path", "*receipts/*", "-name", "*.md", "-type", "f"])
        .current_dir(&home)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    let mut out: Vec<PathBuf> = found.lines().map(|l| home.join(l)).collect();
    out.sort();
    // Every older receipt with stacked blocks, then an even spread of the rest.
    let (legacy, rest): (Vec<PathBuf>, Vec<PathBuf>) = out.into_iter().partition(|p| {
        let t = std::fs::read_to_string(p).unwrap_or_default();
        t.contains("| Tokens | Amount |") && !t.contains("<!-- usage -->")
    });
    let step = (rest.len() / limit).max(1);
    legacy
        .into_iter()
        .chain(rest.into_iter().step_by(step))
        .collect()
}

#[test]
fn receipt_sections_match_the_shell() {
    let block = std::env::temp_dir().join(format!("ns-block-{}", std::process::id()));
    std::fs::write(
        &block,
        "<!-- usage -->\n**Tokens:** unavailable\n<!-- /usage -->\n",
    )
    .expect("the block");
    for receipt in receipts(60) {
        let name = receipt.display().to_string();
        let text = String::from_utf8_lossy(&std::fs::read(&receipt).expect("the receipt reads"))
            .into_owned();
        assert_eq!(
            rs::session_data(&text),
            awk("state-receipt-session-data.awk", &[], &receipt),
            "data {name}"
        );
        let section = "<!-- usage -->\n**Tokens:** unavailable\n<!-- /usage -->\n";
        assert_eq!(
            rs::redraw(&text, section),
            awk(
                "state-receipt-redraw.awk",
                &[("blockfile", &block.to_string_lossy())],
                &receipt
            ),
            "redraw {name}"
        );
        assert_eq!(
            rs::model_lines(&text),
            shell("ns_receipt_model_lines \"$1\"", &[&name]),
            "model lines {name}"
        );
        let blocks: String = rs::legacy_blocks(&text)
            .iter()
            .map(|b| b.join("\t") + "\n")
            .collect();
        assert_eq!(
            blocks,
            awk("receipt-legacy.awk", &[], &receipt),
            "legacy blocks {name}"
        );
        assert_eq!(
            rs::legacy_sessions(&text),
            shell("ns_receipt_legacy_sessions \"$1\"", &[&name]),
            "legacy sessions {name}"
        );
    }
    let _ = std::fs::remove_file(&block);
}

#[test]
fn turns_are_set_as_the_shell_sets_them() {
    let data = "s 1 2 3 4 5 ticked checkpoint=g:2 host=cursor turn=old with=P01\ns 1 2 3 4 5 ticked checkpoint=g:3 host=claude/opus";
    let file = std::env::temp_dir().join(format!("ns-turns-{}", std::process::id()));
    std::fs::write(&file, format!("{data}\n")).expect("the data");
    for (cp, turns, model) in [
        ("g:2", "t1/input=5/P01 t2/output=1/P01;P02", ""),
        ("g:2", "t3/input=9/P01", "grok"),
        ("g:3", "", "grok"),
        ("g:9", "x", ""),
    ] {
        let expected = awk(
            "state-receipt-set-turns.awk",
            &[
                ("cp", &format!("checkpoint={cp}")),
                ("turns", turns),
                ("model", model),
            ],
            &file,
        );
        assert_eq!(
            rs::set_turns(data, cp, turns, model) + "\n",
            expected,
            "{cp} {turns} {model}"
        );
    }
    let _ = std::fs::remove_file(&file);
}
