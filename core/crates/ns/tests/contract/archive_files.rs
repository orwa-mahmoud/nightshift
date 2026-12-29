//! Filing a shift's records into its archive folder leaves the same files as the shell: the punch
//! list's ticked items, the shift log, the handled review entries with a pointer left live, the
//! answered decisions, and a broken pointer named as a snag.

use std::path::Path;
use std::process::Command;

use nightshift_application::filing::archive_files as files;
use nightshift_application::project::site::Site;

use crate::support::{plugin_root, Fixture};

const LIST: &str = "# Punch List — night\n\n## Shift contract\n\nWork it.\n\n## Items\n\n\
- [x] **1. One.** <!-- id: aa11 -->\n  - Gate: `true`\n\
- [ ] **2. Two.** <!-- id: bb22 -->\n\
- [x] **3. Three.** see [r](receipts/03-three-cc33.md) <!-- id: cc33 -->\n";

const RULE: &str = "\n---\n\n";

fn site(f: &Fixture, list: &str) {
    f.file("state-version", "5\n");
    f.file("shifts/night/punch-list.md", list);
    f.file("shifts/night/receipts/03-three-cc33.md", "# 3. Three\n");
    f.file(
        "shifts/night/runtime/shift-log.md",
        "# Shift Log\n- 01:00 shift started\n- 02:00 item 1 ticked\n",
    );
    f.file(
        "shifts/night/inbox/snag-log.md",
        &format!(
            "# Snag Log\n\nHow to use it.\n{RULE}- a flake · seen twice · fixed in abc123 · 2026-12-12\n\
- an open one · evidence\n  wrapped on\n- ignored thing · ignored, harmless\n\
Filed: [gone](../../../archive/nowhere/snag-log.md)\n"
        ),
    );
    f.file(
        "shifts/night/inbox/parking-lot.md",
        &format!("# Parking Lot\n{RULE}- a choice · answered with A\n- still open · waiting\n"),
    );
    f.file(
        "shifts/night/inbox/decisions/one.md",
        "---\nstatus: answered\n---\n# One\n\nA.\n",
    );
    f.file(
        "shifts/night/inbox/decisions/two.md",
        "---\nstatus: open\n---\n# Two\n\nWhich?\n",
    );
    f.file(
        "shifts/night/inbox/decisions/three.md",
        "---\nstatus: open\n---\n# Three\n\nAlready carried.\n",
    );
    f.file(
        "inbox/decisions/three.md",
        "---\nstatus: open\n---\n# Three\n\nAlready carried.\n",
    );
    f.file("archive/g/.shift-id", "abcdef0123456789\n");
}

/// The shell's status for each step, in order.
fn shell(f: &Fixture) -> Vec<i32> {
    let script = "p=\"$1\"; g=\"$p/.nightshift/archive/g\"; \
ns_archive_punch_list \"$p\" \"$g\" >/dev/null; echo $?; \
ns_archive_file_journal \"$p\" \"$g\" >/dev/null; echo $?; \
ns_archive_file_review_source \"$p\" snag-log \"$g\" snags; echo $?; \
ns_archive_file_review_source \"$p\" parking-lot \"$g\" parked; echo $?; \
ns_archive_check_review_pointers \"$p\"; echo $?";
    let out = {
        let mut command = Command::new("bash");
        command
            .arg("-c")
            .arg(format!(
                ". '{}'; {script}",
                plugin_root().join("lib/lib.sh").display()
            ))
            .arg("bash")
            .arg(&f.project)
            .env("NIGHTSHIFT_SHIFT", "night");
        crate::recorded::shell(&mut command)
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| l.trim().parse().expect("a status"))
        .collect()
}

fn code<T>(r: Result<T, u8>) -> i32 {
    r.map_or_else(i32::from, |_| 0)
}

fn native(f: &Fixture) -> Vec<i32> {
    let site = Site::open(&f.project, Some("night".to_owned())).expect("the site opens");
    let g = f.project.join(".nightshift/archive/g");
    vec![
        code(files::punch_list(&site, &g)),
        code(files::journal(&site, &g)),
        code(files::review_source(&site, "snag-log", &g, "snags")),
        code(files::review_source(&site, "parking-lot", &g, "parked")),
        code(files::check_pointers(&site)),
    ]
}

fn tree(root: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d)
            .expect("the folder reads")
            .filter_map(Result::ok)
        {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if !crate::support::of_a_list(&p) {
                out.push((
                    p.strip_prefix(root).expect("inside").display().to_string(),
                    std::fs::read_to_string(&p).unwrap_or_default(),
                ));
            }
        }
    }
    out.sort();
    out
}

fn twin(name: &str, list: &str) {
    let (theirs, ours) = (
        Fixture::new(&format!("{name}-shell")),
        Fixture::new(&format!("{name}-native")),
    );
    site(&theirs, list);
    crate::support::as_one_file(&theirs.project.join(".nightshift/shifts/night"));
    site(&ours, list);
    assert_eq!(native(&ours), shell(&theirs), "statuses of {name}");
    // The recorded shell wrote a broken pointer into the log; it is a snag with a file of its own.
    let pointer =
        "- broken archive pointer · ../../../archive/nowhere/snag-log.md is not a readable file\n";
    let (mut a, mut b) = (
        tree(&ours.project.join(".nightshift")),
        tree(&theirs.project.join(".nightshift")),
    );
    let of_shift = |path: &str| Path::new(path).starts_with("shifts/night/inbox/snags");
    let filed: Vec<_> = a.extract_if(.., |(path, _)| of_shift(path)).collect();
    for (_, text) in &mut b {
        if text.contains(pointer) {
            *text = text.replace(pointer, "");
            assert_eq!(filed.len(), 1, "{name}: {filed:?}");
            assert!(
                filed[0].1.contains("archive/nowhere/snag-log.md"),
                "{filed:?}"
            );
        }
    }
    for (x, y) in a.iter().zip(&b) {
        assert_eq!(x, y, "{name}");
    }
    assert_eq!(a.len(), b.len(), "{name}");
    for folder in ["shifts/night", "archive/g"] {
        let held =
            |f: &Fixture| crate::support::list_in(&f.project.join(".nightshift").join(folder));
        assert_eq!(held(&ours), held(&theirs), "{name}");
    }
}

#[test]
fn filing_matches_the_shell() {
    std::env::set_var("NIGHTSHIFT_PLUGIN_ROOT", plugin_root());
    twin("file-open", LIST);
    twin("file-done", &LIST.replace("- [ ] **2.", "- [x] **2."));
    twin("file-none", &LIST.replace("- [x]", "- [ ]"));
}

#[test]
fn only_missing_filed_review_links_are_flagged() {
    let f = Fixture::new("filed-review-links");
    let log = "shifts/night/inbox/snag-log.md";
    f.file("state-version", "5\n");
    f.file("archive/g/snags.md", "# Filed snags\n");
    f.file(
        log,
        "# Snag Log\n\n\
         Filed: [saved](../../../archive/g/snags.md)\n\
         Filed: [missing](../../../archive/g/missing.md)\n",
    );
    let site = Site::open(&f.project, Some("night".to_owned())).expect("the site opens");
    files::check_pointers(&site).expect("review pointers are checked");
    let found: Vec<_> = tree(&f.project.join(".nightshift/shifts/night/inbox/snags"));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].1.contains("archive/g/missing.md"), "{found:?}");
}

#[test]
fn a_decision_goes_with_the_shift_by_what_its_status_means_however_it_is_typed() {
    let f = Fixture::new("filed-typed-status");
    site(&f, LIST);
    let decision = |name: &str, status: &str| {
        f.file(
            &format!("shifts/night/inbox/decisions/{name}.md"),
            &format!("---\n{status}\n---\n# {name}\n\nWhich?\n"),
        );
    };
    decision("tight", "status:open");
    decision("capital", "Status: Open");
    decision("settled", "Status:Answered");
    let site = Site::open(&f.project, Some("night".to_owned())).expect("the site opens");
    let state = f.project.join(".nightshift");
    files::review_source(&site, "parking-lot", &state.join("archive/g"), "parked")
        .expect("the decisions are filed");
    let waits = |name: &str| {
        let at = format!("shifts/night/inbox/decisions/{name}.md");
        state.join(at).is_file()
    };
    assert!(waits("tight") && waits("capital"), "an open one stays");
    assert!(!waits("settled"), "an answered one goes with the shift");
}
