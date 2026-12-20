//! The architecture diagram's history at each tick, the list of items that changed it and the
//! reminder line, as the shell keeps them.

use std::path::Path;
use std::process::Command;

use nightshift_infra::architecture;
use nightshift_infra::site::Site;

use crate::support::Fixture;

fn shell(f: &Fixture, call: &str, args: &[&str]) -> String {
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift/lib/lib.sh");
    let out = {
        let mut command = Command::new("bash");
        command
            .arg("-c")
            .arg(format!(". '{}'; {call}", lib.display()))
            .arg("bash")
            .arg(f.project.join(".nightshift"))
            .arg(&f.project)
            .args(args)
            .env("NIGHTSHIFT_SHIFT", "night");
        crate::recorded::shell(&mut command)
    };
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn site(f: &Fixture) {
    f.file("state-version", "4\n");
    f.file(
        "rules.json",
        "{\"receipts\": {\"evidence\": {\"architecture\": \"on\"}}}\n",
    );
    f.file("shifts/night/punch-list.md", "# Punch List — night\n\n## Items\n\n- [x] **1. One.** <!-- id: aa11 -->\n- [x] **2. Two.** <!-- id: bb22 -->\n- [x] **3. Three.** <!-- id: cc33 -->\n");
    for (name, line) in [
        ("01-one-aa11", "- Diagram: updated — added the queue"),
        ("02-two-bb22", "Diagram: unchanged — docs"),
        ("03-three-cc33", "* Diagram: updated — split the store"),
    ] {
        f.file(
            &format!("shifts/night/receipts/{name}.md"),
            &format!("# {name}\n\n{line}\n"),
        );
    }
    f.file(
        "shifts/night/receipts/architecture.md",
        "```mermaid\ngraph TD; A-->B\n```\n",
    );
}

/// Every file of the shift but the copy of the rules, which the shell kept with no shift armed too.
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
            } else if !p.ends_with("last-rules.json") {
                out.push((
                    crate::support::fixture_path(p.strip_prefix(&root).expect("inside")),
                    std::fs::read_to_string(&p).unwrap_or_default(),
                ));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn architecture_history_matches_the_shell() {
    std::env::set_var("NIGHTSHIFT_SHIFT", "night");
    let (theirs, ours) = (Fixture::new("arch-shell"), Fixture::new("arch-native"));
    site(&theirs);
    site(&ours);
    let native = Site::open(&ours.project, Some("night".to_owned())).expect("the site opens");
    for (label, change) in [("1. One.", false), ("2. Two.", false), ("3. Three.", true)] {
        if change {
            for f in [&theirs, &ours] {
                f.file(
                    "shifts/night/receipts/architecture.md",
                    "```mermaid\ngraph TD; A-->B; B-->C\n```\n",
                );
            }
        }
        shell(
            &theirs,
            "ns_architecture_tick \"$1\" \"$2\" \"$3\"",
            &[label],
        );
        architecture::tick(&native, label).expect("the tick is recorded");
        assert_eq!(tree(&ours), tree(&theirs), "after {label}");
    }
    let changes: String = architecture::changes(&native)
        .iter()
        .fold(String::new(), |out, (l, w)| out + l + "\t" + w + "\n");
    assert_eq!(
        changes,
        shell(&theirs, "ns_architecture_changes \"$2\"", &[])
    );
    assert_eq!(
        architecture::notice(&native),
        shell(&theirs, "ns_architecture_notice \"$2\"", &[])
    );
    assert!(
        tree(&theirs)
            .iter()
            .any(|(p, _)| p == "receipts/03-three-cc33/architecture.md"),
        "the shell kept a second copy"
    );
}
