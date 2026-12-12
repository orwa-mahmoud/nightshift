//! The file map a tick draws, in a repository and in an artifact workspace, comes out as the
//! shell's: the item's map in its receipt, the shift's map page and the recorded commits.

use std::path::{Path, PathBuf};
use std::process::Command;

use nightshift_infra::file_map;
use nightshift_infra::site::Site;

use crate::support::Fixture;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "T")
        .env("GIT_AUTHOR_EMAIL", "t@example.com")
        .env("GIT_COMMITTER_NAME", "T")
        .env("GIT_COMMITTER_EMAIL", "t@example.com")
        .env("GIT_AUTHOR_DATE", "2026-12-01T00:00:00Z")
        .env("GIT_COMMITTER_DATE", "2026-12-01T00:00:00Z")
        .status()
        .expect("git runs");
    assert!(status.success(), "git {args:?}");
}

fn shell(f: &Fixture, call: &str, args: &[&str]) {
    let lib = repo().join("plugins/nightshift/lib/lib.sh");
    let status = {
        let mut command = Command::new("bash");
        command
            .arg("-c")
            .arg(format!(". '{}'; {call}", lib.display()))
            .arg("bash")
            .arg(f.project.join(".nightshift"))
            .arg(&f.project)
            .args(args)
            .env("NIGHTSHIFT_RUN", "night");
        crate::recorded::shell(&mut command, None)
    };
    assert!(status.success(), "{call}");
}

fn site(f: &Fixture, mode: &str) {
    f.file("state-version", "3\n");
    f.file(
        "rules.json",
        "{\"receipts\": {\"evidence\": {\"fileMap\": \"on\"}}}\n",
    );
    f.file(
        "runs/night/punch-list.md",
        "# Punch List — night\n\n## Items\n\n- [x] **1. One.** <!-- id: aa11 -->\n",
    );
    f.file("runs/night/receipts/01-one-aa11.md", "# 1. One\n\nWrote [the page](site/index.html) and `site/app.js` and `notes.md`, see `gone/x.txt`.\n");
    let code = f.project.join("code");
    std::fs::create_dir_all(code.join("src")).expect("the code folder");
    if mode == "repository" {
        git(&code, &["init", "-q"]);
        std::fs::write(code.join("src/a.rs"), "one\ntwo\n").expect("a file");
        std::fs::write(code.join("old.txt"), "same\n").expect("a file");
        std::fs::write(code.join("gone.txt"), "bye\n").expect("a file");
        git(&code, &["add", "."]);
        git(&code, &["commit", "-qm", "start"]);
    } else {
        std::fs::create_dir_all(code.join("site")).expect("the output folder");
        std::fs::write(code.join("site/index.html"), "<p>").expect("an output");
        std::fs::write(code.join("site/app.js"), "x").expect("an output");
    }
    let status = {
        let mut command = Command::new("bash");
        command
            .arg(repo().join("plugins/nightshift/runtime/work-target.sh"))
            .args(["--project"])
            .arg(&f.project)
            .arg("--path")
            .arg(&code)
            .args(if mode == "artifact" {
                &["--mode", "artifact"][..]
            } else {
                &[][..]
            })
            .env("NIGHTSHIFT_RUN", "night");
        crate::recorded::shell(&mut command, None)
    };
    assert!(
        status.status.success(),
        "{}",
        String::from_utf8_lossy(&status.stderr)
    );
}

fn change(f: &Fixture) {
    let code = f.project.join("code");
    std::fs::write(code.join("src/a.rs"), "one\nTWO\nthree\n").expect("a change");
    std::fs::write(code.join("src/b.bin"), [0_u8, 159, 146, 150]).expect("a binary");
    git(&code, &["mv", "old.txt", "renamed.txt"]);
    git(&code, &["rm", "-q", "gone.txt"]);
    git(&code, &["add", "."]);
    git(&code, &["commit", "-qm", "work"]);
}

fn files(f: &Fixture) -> Vec<(String, String)> {
    let root = f.project.join(".nightshift/runs/night");
    [
        "receipts/01-one-aa11.md",
        "receipts/shift-map.md",
        "run/file-map",
    ]
    .iter()
    .map(|rel| {
        (
            (*rel).to_owned(),
            std::fs::read_to_string(root.join(rel)).unwrap_or_default(),
        )
    })
    .collect()
}

#[test]
fn file_maps_match_the_shell() {
    std::env::set_var("NIGHTSHIFT_RUN", "night");
    for mode in ["repository", "artifact"] {
        let (theirs, ours) = (
            Fixture::new(&format!("map-shell-{mode}")),
            Fixture::new(&format!("map-native-{mode}")),
        );
        site(&theirs, mode);
        site(&ours, mode);
        let native = Site::open(&ours.project, Some("night".to_owned())).expect("the site opens");
        shell(&theirs, "ns_filemap_start \"$2\"", &[]);
        file_map::start(&native).expect("the start is recorded");
        if mode == "repository" {
            change(&theirs);
            change(&ours);
        }
        shell(
            &theirs,
            "ns_filemap_tick \"$1\" \"$2\" \"$3\"",
            &["1. One."],
        );
        file_map::tick(&native, "1. One.").expect("the map is drawn");
        let p = |f: &Fixture| f.project.display().to_string();
        let ours_files: Vec<(String, String)> = files(&ours)
            .into_iter()
            .map(|(k, v)| (k, v.replace(&p(&ours), "<p>")))
            .collect();
        let theirs_files: Vec<(String, String)> = files(&theirs)
            .into_iter()
            .map(|(k, v)| (k, v.replace(&p(&theirs), "<p>")))
            .collect();
        assert!(
            theirs_files[1].1.starts_with("# Shift file map"),
            "the shell drew the page: {theirs_files:?}"
        );
        assert_eq!(ours_files, theirs_files, "{mode}");
    }
}

#[test]
fn file_map_listings_match_the_shell_at_every_size() {
    use nightshift_domain::file_map::{render, Kind, Row};
    let temp = std::env::temp_dir().join(format!("ns-map-render-{}", std::process::id()));
    std::fs::create_dir_all(&temp).expect("the temp folder");
    for n in [1, 3, 40, 41, 90] {
        let rows: Vec<Row> = (0..n)
            .map(|i| Row {
                path: match i % 4 {
                    0 => format!("top{i}.txt"),
                    1 => format!("a/b/c/deep{i}.rs"),
                    2 => format!("a/b{}/f{i}.md", i % 7),
                    _ => format!("z/{}/g{i}.bin", i % 3),
                },
                status: ["M", "A", "D", "R"][i % 4].to_owned(),
                old: if i % 4 == 3 {
                    format!("old/{i}")
                } else {
                    String::new()
                },
                add: if i % 4 == 3 {
                    "-".to_owned()
                } else {
                    (i * 3).to_string()
                },
                del: if i % 4 == 3 {
                    "-".to_owned()
                } else {
                    i.to_string()
                },
            })
            .collect();
        for (kind, word) in [(Kind::Git, "git"), (Kind::Artifact, "artifact")] {
            let file = temp.join("rows.tsv");
            let text = rows.iter().fold(String::new(), |out, r| {
                out + &[r.path.as_str(), &r.status, &r.old, &r.add, &r.del].join("\t") + "\n"
            });
            std::fs::write(&file, text).expect("the rows");
            let lib = repo().join("plugins/nightshift/lib/lib.sh");
            let out = {
                let mut command = Command::new("bash");
                command
                    .arg("-c")
                    .arg(format!(
                        ". '{}'; ns_filemap_render \"$1\" \"$2\"",
                        lib.display()
                    ))
                    .arg("bash")
                    .arg(&file)
                    .arg(word);
                crate::recorded::shell(&mut command, None)
            };
            assert_eq!(
                render(&rows, kind),
                String::from_utf8_lossy(&out.stdout),
                "{n} rows, {word}"
            );
        }
    }
    crate::support::clean(&temp);
}
