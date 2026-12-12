//! The index of every filed receipts folder on the developer's laptop, rewritten by each side on
//! its own copy: the page, the timeline and each receipt's navigation line come out the same.

use std::path::{Path, PathBuf};
use std::process::Command;

use nightshift_infra::receipts_index::write_archive_index;

fn folders(root: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for e in entries.filter_map(Result::ok) {
        let p = e.path();
        if !e.file_type().is_ok_and(|t| t.is_dir()) || p.ends_with("worktrees") {
            continue;
        }
        if p.ends_with("receipts") {
            out.push(p);
        } else {
            folders(&p, out);
        }
    }
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("the copy folder");
    let ok = Command::new("rsync")
        .args([
            "-a",
            "--exclude",
            "*.png",
            "--exclude",
            "*.jpg",
            "--exclude",
            "*.gif",
            "--exclude",
            "*.mp4",
            "--exclude",
            "*.webm",
        ])
        .arg(format!("{}/", from.display()))
        .arg(to)
        .status()
        .expect("rsync runs")
        .success();
    assert!(ok, "copy {}", from.display());
}

fn pages(dir: &Path) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = std::fs::read_dir(dir)
        .expect("the folder reads")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "md" || e == "svg"))
        .map(|p| {
            (
                p.file_name().expect("named").to_string_lossy().into_owned(),
                String::from_utf8_lossy(&std::fs::read(&p).unwrap_or_default()).into_owned(),
            )
        })
        .collect();
    out.sort();
    out
}

#[test]
fn archive_indexes_match_the_shell() {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift/lib/lib.sh");
    let temp = std::env::temp_dir().join(format!("ns-archive-index-{}", std::process::id()));
    let mut found = Vec::new();
    for ws in [
        "Developer/oss/nightshift",
        "Developer/sample",
        "Developer/oss/adapttable",
    ] {
        let mut here = Vec::new();
        folders(&home.join(ws).join(".nightshift/archive"), &mut here);
        here.sort();
        // A spread of each workspace's filed folders: the oldest, the newest and two between.
        let step = (here.len() / 4).max(1);
        found.extend(here.into_iter().step_by(step).take(4));
    }
    let mut checked = 0;
    for (n, dir) in found.iter().enumerate() {
        let (theirs, ours) = (
            temp.join(format!("{n}-shell")),
            temp.join(format!("{n}-native")),
        );
        copy(dir, &theirs);
        copy(dir, &ours);
        let open = "02-open-item-zz99.md";
        let out = Command::new("bash")
            .arg("-c")
            .arg(format!(
                ". '{}'; ns_receipts_write_archive_index \"$1\" 2026-12-12 \"$2\"",
                lib.display()
            ))
            .arg("bash")
            .arg(&theirs)
            .arg(open)
            .output()
            .expect("bash runs");
        assert!(out.status.success(), "shell index of {}", dir.display());
        write_archive_index(&ours, "2026-12-12", &[open.to_owned()]).expect("the index is written");
        for ((pa, a), (pb, b)) in pages(&ours).iter().zip(&pages(&theirs)) {
            assert_eq!(pa, pb, "files of {}", dir.display());
            for (x, y) in a.lines().zip(b.lines()) {
                assert_eq!(x, y, "{pa} of {}", dir.display());
            }
            assert_eq!(a, b, "{pa} of {}", dir.display());
        }
        assert_eq!(
            pages(&ours).len(),
            pages(&theirs).len(),
            "files of {}",
            dir.display()
        );
        checked += 1;
    }
    std::fs::remove_dir_all(&temp).expect("the copies are removed");
    eprintln!("checked {checked} filed receipts folders");
}
