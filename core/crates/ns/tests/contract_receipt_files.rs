//! The runtime's receipt writes match the shell's on copies of real receipt folders: a generated
//! block set twice, links replaced, the label tracked through a rename, the Receipt cell, and an
//! evidence folder carried with a rename. Each write keeps the receipt's modification time.

use std::path::{Path, PathBuf};
use std::process::Command;

use nightshift_infra::receipt_files;

fn shell(call: &str, args: &[&str]) -> String {
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift/lib/lib.sh");
    let out = Command::new("bash")
        .arg("-c")
        .arg(format!(". '{}'; {call}", lib.display()))
        .arg("bash")
        .args(args)
        .output()
        .expect("bash runs");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn copy(from: &Path, to: &Path) {
    let status = Command::new("cp")
        .arg("-Rp")
        .arg(from)
        .arg(to)
        .status()
        .expect("cp runs");
    assert!(status.success(), "copy {}", from.display());
}

fn snapshot(dir: &Path) -> Vec<(String, String)> {
    times(dir)
        .into_iter()
        .map(|(rel, text, _)| (rel, text))
        .collect()
}

/// Every file under `dir`: its path, text and modification time.
fn times(dir: &Path) -> Vec<(String, String, Option<std::time::SystemTime>)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d)
            .expect("the folder reads")
            .filter_map(Result::ok)
        {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let rel = path
                .strip_prefix(dir)
                .expect("inside")
                .to_string_lossy()
                .into_owned();
            let text =
                String::from_utf8_lossy(&std::fs::read(&path).unwrap_or_default()).into_owned();
            let when = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
            out.push((rel, text, when));
        }
    }
    out.sort();
    out
}

fn folders() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let mut out = Vec::new();
    for ws in ["Developer/oss/nightshift", "Developer/sample"] {
        let Ok(runs) = std::fs::read_dir(home.join(ws).join(".nightshift/runs")) else {
            continue;
        };
        let mut runs: Vec<PathBuf> = runs
            .filter_map(Result::ok)
            .map(|r| r.path().join("receipts"))
            .filter(|p| p.is_dir())
            .collect();
        runs.sort();
        out.extend(runs.into_iter().take(4));
    }
    out
}

#[test]
fn receipt_writes_match_the_shell() {
    let temp = std::env::temp_dir().join(format!("ns-receipt-files-{}", std::process::id()));
    for (n, folder) in folders().iter().enumerate() {
        let (theirs, ours) = (
            temp.join(format!("{n}-shell")),
            temp.join(format!("{n}-native")),
        );
        std::fs::create_dir_all(&temp).expect("the temp folder");
        copy(folder, &theirs);
        copy(folder, &ours);
        let body = temp.join("body.txt");
        std::fs::write(&body, "| Tokens | 12 |\n| Time | 3m |\n").expect("the body");
        let before = (times(&theirs), times(&ours));
        let mut names: Vec<String> = std::fs::read_dir(&ours)
            .expect("receipts")
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| Path::new(n).extension().is_some_and(|e| e == "md"))
            .collect();
        names.sort();
        for name in &names {
            let (t, o) = (
                theirs.join(name).to_string_lossy().into_owned(),
                ours.join(name),
            );
            for _ in 0..2 {
                shell(
                    "ns_receipt_write_block \"$1\" usage \"$2\"",
                    &[&t, &body.to_string_lossy()],
                );
                receipt_files::write_block(&o, "usage", "| Tokens | 12 |\n| Time | 3m |\n")
                    .expect("the block is written");
            }
            shell(
                "NS_FIXED_DAY=1 ns_receipt_track_label \"$1\" \"$2\"",
                &[&t, "9. Renamed item"],
            );
            receipt_files::track_label(
                &o,
                "9. Renamed item",
                shell("date +%Y-%m-%d", &[]).trim_end(),
            )
            .expect("the label is tracked");
            shell(
                "_ns_replace_links \"$1\" \"$2\" \"$3\"",
                &[&t, "](./", "](./x/"],
            );
            receipt_files::replace_links(&o, "](./", "](./x/").expect("the links are replaced");
            assert_eq!(
                receipt_files::cell(&ours, name),
                shell(
                    "ns_receipt_cell \"$1\" \"$2\"",
                    &[&folder.to_string_lossy(), name]
                )
                .replace(&folder.to_string_lossy().into_owned(), ""),
                "{name}"
            );
        }
        assert_eq!(snapshot(&ours), snapshot(&theirs), "{}", folder.display());
        let kept = |side: &[(String, String, Option<std::time::SystemTime>)],
                    now: &[(String, String, Option<std::time::SystemTime>)]| {
            side.iter().zip(now).all(|(a, b)| a.0 != b.0 || a.2 == b.2)
        };
        assert!(
            kept(&before.0, &times(&theirs)) && kept(&before.1, &times(&ours)),
            "times kept in {}",
            folder.display()
        );
    }
    let _ = std::fs::remove_dir_all(&temp);
}

#[test]
fn an_evidence_folder_moves_with_its_receipt() {
    let temp = std::env::temp_dir().join(format!("ns-evidence-move-{}", std::process::id()));
    for side in ["shell", "native"] {
        let dir = temp.join(side);
        std::fs::create_dir_all(dir.join("01-old-aa11")).expect("the evidence folder");
        std::fs::write(dir.join("01-old-aa11/shot.png"), "png").expect("the evidence");
        std::fs::write(dir.join("01-old-aa11/.hidden"), "").expect("a hidden file");
        std::fs::write(
            dir.join("01-new-aa11.md"),
            "# 1. New\n\n![shot](./01-old-aa11/shot.png) and [raw](01-old-aa11/x)\n",
        )
        .expect("the receipt");
        std::fs::write(
            dir.join("morning-2026-12-12.md"),
            "- [1](./01-old-aa11.md) · [ev](./01-old-aa11/)\n",
        )
        .expect("the morning page");
        std::fs::write(
            dir.join("02-other-bb22.md"),
            "see (./01-old-aa11/shot.png)\n",
        )
        .expect("another receipt");
    }
    let (theirs, ours) = (temp.join("shell"), temp.join("native"));
    let t = theirs.to_string_lossy().into_owned();
    shell(
        "ns_receipt_evidence_move \"$1\" \"$2\" \"$3\" && ns_receipts_relink \"$1\" \"$2\" \"$3\"",
        &[&t, "01-old-aa11.md", "01-new-aa11.md"],
    );
    receipt_files::evidence_move(&ours, "01-old-aa11.md", "01-new-aa11.md")
        .expect("the folder moves");
    receipt_files::relink(&ours, "01-old-aa11.md", "01-new-aa11.md").expect("the pages follow");
    assert_eq!(snapshot(&ours), snapshot(&theirs));
    assert_eq!(
        receipt_files::cell(&ours, "01-new-aa11.md"),
        shell("ns_receipt_cell \"$1\" \"$2\"", &[&t, "01-new-aa11.md"])
    );
    let _ = std::fs::remove_dir_all(&temp);
}
