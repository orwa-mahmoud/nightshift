//! The evidence check reads, records, holds and marks evidence unavailable as the shell does:
//! named files present, missing, empty or of the wrong type, catalog kinds met or not, the check
//! off, the database facts a Database changes section needs, and each unavailable mode.

use std::process::Command;

use nightshift_application::project::site::Site;
use nightshift_application::receipt::evidence;

use crate::support::{plugin_root, Fixture};

const PNG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];

const LIST: &str = "# Punch List — night\n\n## Items\n\n\
- [x] **1. Shots.** <!-- id: aa11 -->\n  - Evidence: `a.png` `b.json` kind: ui check: block\n\
- [x] **2. Report.** <!-- id: bb22 -->\n  - Evidence: `r.txt` check:report\n\
- [x] **3. Off.** <!-- id: cc33 -->\n  - Evidence: `x.txt` check: off\n\
- [ ] **4. Kind.** <!-- id: dd44 -->\n  - Evidence: kind: nosuch kind: docs check: block\n\
- [x] **5. Gone.** <!-- id: ee55 -->\n  - Evidence: `g.txt` check: block\n\
- [x] **6. Db.** <!-- id: ff66 -->\n  - Evidence: check: report\n\
- [ ] **7. Hold.** <!-- id: gg77 -->\n  - Evidence: `h.txt` check: block\n\
- [ ] **8. Park.** <!-- id: hh88 -->\n  - Evidence: `p.txt` unavailable: park\n\
- [ ] **9. Note.** <!-- id: ii99 -->\n  - Evidence: check: report\n";

fn site(f: &Fixture) {
    f.file("state-version", "5\n");
    f.file("shifts/night/punch-list.md", LIST);
    let r = "shifts/night/receipts";
    f.file(&format!("{r}/01-shots-aa11.md"), "# 1. Shots\n");
    f.file(&format!("{r}/01-shots-aa11/b.json"), "{not json");
    std::fs::write(
        f.project
            .join(".nightshift")
            .join(r)
            .join("01-shots-aa11/a.png"),
        PNG,
    )
    .expect("an image");
    std::fs::write(
        f.project
            .join(".nightshift")
            .join(r)
            .join("01-shots-aa11/shot.png"),
        PNG,
    )
    .expect("an image");
    f.file(&format!("{r}/02-report-bb22.md"), "# 2. Report\n");
    f.file(&format!("{r}/02-report-bb22/r.txt"), "");
    f.file(&format!("{r}/04-kind-dd44.md"), "# 4. Kind\n");
    f.file(&format!("{r}/04-kind-dd44/notes.txt"), "words");
    f.file(&format!("{r}/05-gone-ee55.md"), "# 5. Gone\n\n<!-- nightshift:evidence-unavailable -->\nno\n<!-- /nightshift:evidence-unavailable -->\n");
    f.file(
        &format!("{r}/06-db-ff66.md"),
        "# 6. Db\n\n## Database changes\n\nA column.\n",
    );
}

fn shell(f: &Fixture, call: &str, args: &[&str]) -> (String, i32) {
    let out = {
        let mut command = Command::new("bash");
        command
            .arg("-c")
            .arg(format!(
                ". '{}'; {call}",
                plugin_root().join("lib/lib.sh").display()
            ))
            .arg("bash")
            .arg(f.project.join(".nightshift"))
            .arg(&f.project)
            .arg(f.project.join(".nightshift/shifts/night/punch-list.md"))
            .args(args)
            .env("NIGHTSHIFT_SHIFT", "night");
        crate::recorded::shell(&mut command)
    };
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        out.status.code().unwrap_or(-1),
    )
}

fn tree(f: &Fixture) -> Vec<(String, String)> {
    let root = f.project.join(".nightshift/shifts/night");
    let mut out = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d)
            .expect("the folder reads")
            .filter_map(Result::ok)
        {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if !crate::support::of_a_list(&p) {
                let text =
                    String::from_utf8_lossy(&std::fs::read(&p).unwrap_or_default()).into_owned();
                out.push((
                    crate::support::dated(&crate::support::fixture_path(
                        p.strip_prefix(&root).expect("inside"),
                    )),
                    crate::support::dated(&text),
                ));
            }
        }
    }
    out.sort();
    out
}

/// Problems, receipt text and the recorded block of one item, as the shell checks them.
fn check_item(theirs: &Fixture, native: &Site, list: &str, label: &str) {
    let (expected, _) = shell(
        theirs,
        "ns_evidence_problems \"$2\" \"$3\" \"$4\"",
        &[label],
    );
    let ours_list = evidence::problems(native, list, label)
        .expect("the receipt reads")
        .iter()
        .fold(String::new(), |o, p| o + p + "\n");
    assert_eq!(ours_list, expected, "problems of {label}");
    let (expected, code) = shell(
        theirs,
        "ns_evidence_receipt_text \"$2\" \"$3\" \"$4\"",
        &[label],
    );
    assert_eq!(
        evidence::receipt_text(native, list, label).unwrap_or_default(),
        expected,
        "text of {label}"
    );
    assert_eq!(
        evidence::receipt_text(native, list, label).is_some(),
        code == 0,
        "status of {label}"
    );
    shell(theirs, "ns_evidence_record \"$1\" \"$2\" \"$4\"", &[label]);
    evidence::record(native, label).expect("the block is written");
}

fn mark_unavailable(theirs: &Fixture, native: &Site) {
    for (label, reason) in [
        ("7. Hold.", "the  device\tis gone"),
        ("8. Park.", ""),
        ("9. Note.", "no screen"),
    ] {
        let (expected, _) = shell(
            theirs,
            "ns_evidence_unavailable \"$2\" \"$4\" \"$5\"",
            &[label, reason],
        );
        assert_eq!(
            evidence::unavailable(native, label, reason).map_or_default(|m| m + "\n"),
            expected,
            "unavailable {label}"
        );
    }
    assert_eq!(evidence::unavailable(native, "nobody", "x"), None);
}

fn assert_same_tree(ours: &Fixture, theirs: &Fixture) {
    let ids = regex::Regex::new(r"-[a-z][a-z0-9]{3}\.md").expect("compiles");
    let id = |t: &str| ids.replace_all(t, "-<id>.md").into_owned();
    let time = regex::Regex::new(r"[0-9]{4}-[0-9]{2}-[0-9]{2}[ T][0-9:]+( \(UTC[+-][0-9:]+\))?")
        .expect("compiles");
    let normal = |t: Vec<(String, String)>| {
        t.into_iter()
            .map(|(p, x)| {
                let x = x
                    .lines()
                    .filter(|l| !l.starts_with("recorded-by:"))
                    .collect::<Vec<_>>()
                    .join("\n");
                (id(&p), id(&time.replace_all(&x, "<time>")))
            })
            .collect::<Vec<_>>()
    };
    // The trade-off is a snag of its item, in a file of its own.
    let settled = |f: &Fixture| -> (Vec<_>, Vec<_>) {
        let all = normal(tree(f)).into_iter();
        all.partition(|(path, _)| path.starts_with("inbox/snag"))
    };
    let ((snags, a), (_, b)) = (settled(ours), settled(theirs));
    let (_, snag) = snags
        .iter()
        .find(|(path, _)| path.starts_with("inbox/snags/"))
        .expect("the snag has a file");
    for said in [
        "status: accepted-tradeoff\n",
        "item: Item 7 — Hold.\n",
        "the device is gone",
    ] {
        assert!(snag.contains(said), "{said} is not in {snag}");
    }
    for (x, y) in a.iter().zip(&b) {
        assert_eq!(x, y);
    }
    assert_eq!(a.len(), b.len());
    let list = |f: &Fixture| crate::support::list_in(&f.project.join(".nightshift/shifts/night"));
    assert_eq!(list(ours), list(theirs));
}

#[test]
fn evidence_is_checked_as_the_shell_checks_it() {
    std::env::set_var("NIGHTSHIFT_SHIFT", "night");
    std::env::set_var("NIGHTSHIFT_PLUGIN_ROOT", plugin_root());
    let (theirs, ours) = (
        Fixture::new("evidence-shell"),
        Fixture::new("evidence-native"),
    );
    site(&theirs);
    site(&ours);
    let native = Site::open(&ours.project, Some("night".to_owned())).expect("the site opens");
    let list =
        crate::support::read_record(ours.project.join(".nightshift/shifts/night/punch-list.md"))
            .expect("the list");
    for label in [
        "1. Shots.",
        "2. Report.",
        "3. Off.",
        "4. Kind.",
        "5. Gone.",
        "6. Db.",
    ] {
        check_item(&theirs, &native, &list, label);
    }
    assert_eq!(
        evidence::hold(&native).unwrap_or_default(),
        shell(&theirs, "ns_evidence_hold \"$2\" \"$3\"", &[]).0
    );
    mark_unavailable(&theirs, &native);
    assert_same_tree(&ours, &theirs);
}

/// Whether a shift whose one item asks for `evidence` is held, and what the agent is told.
fn held_for(name: &str, evidence: &str, files: &[&str]) -> Option<String> {
    std::env::set_var("NIGHTSHIFT_PLUGIN_ROOT", plugin_root());
    let f = Fixture::new(name);
    f.file("state-version", "5\n");
    f.file(
        "shifts/night/punch-list.md",
        &format!("# Punch List — night\n\n## Items\n\n- [x] **1. Export.** <!-- id: ex11 -->\n{evidence}"),
    );
    f.file("shifts/night/receipts/01-export-ex11.md", "# 1. Export\n");
    for file in files {
        f.file(
            &format!("shifts/night/receipts/01-export-ex11/{file}"),
            "words",
        );
    }
    let site = Site::open(&f.project, Some("night".to_owned())).expect("the site opens");
    evidence::hold(&site)
}

#[test]
fn a_shift_is_held_for_a_file_named_on_any_line_of_an_items_evidence() {
    for (name, asked) in [
        (
            "evidence-list",
            "  - Evidence: check: block\n    - the run `run.txt`\n    - the tests `tests.md`\n",
        ),
        (
            "evidence-indented",
            "  - Evidence: the run `run.txt` check: block\n    the tests `tests.md`\n",
        ),
        (
            "evidence-twice",
            "  - Evidence: the run `run.txt`\n  - Verify: read it\n  - Evidence: the tests `tests.md` check: block\n",
        ),
    ] {
        let held = held_for(name, asked, &["run.txt"]).expect("the shift is held");
        assert!(held.contains("missing tests.md"), "{name}: {held}");
        assert!(!held.contains("run.txt"), "{name}: {held}");
        assert_eq!(held_for(name, asked, &["run.txt", "tests.md"]), None);
    }
}

#[test]
fn a_hold_names_the_file_an_evidence_kind_wants() {
    let asked = "  - Evidence: `run.txt` kind: code/cli-or-tooling/command check: block\n";
    let held = held_for("evidence-kind", asked, &["run.txt"]).expect("the shift is held");
    assert!(
        held.contains("code/cli-or-tooling/command needs command.txt"),
        "{held}"
    );
    let both = ["run.txt", "command.txt"];
    assert_eq!(held_for("evidence-kind", asked, &both), None);
}
