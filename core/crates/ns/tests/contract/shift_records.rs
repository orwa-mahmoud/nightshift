//! The gate's small records read and change as the shell's: receipts settings, item budgets and
//! their state, inbox keys a session has not counted, the session record, and the stand-down
//! reason.

use std::path::Path;
use std::process::Command;

use nightshift_application::project::site::Site;
use nightshift_application::shift::shift_records as records;

use crate::support::Fixture;

fn shell(site: &Fixture, call: &str, args: &[&str]) -> String {
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift/lib/lib.sh");
    let out = {
        let mut command = Command::new("bash");
        command
            .arg("-c")
            .arg(format!(". '{}'; {call}", lib.display()))
            .arg("bash")
            .arg(site.project.join(".nightshift"))
            .arg(&site.project)
            .args(args)
            .env("NIGHTSHIFT_SHIFT", "night");
        crate::recorded::shell(&mut command)
    };
    String::from_utf8_lossy(&out.stdout).into_owned()
}

const LIST: &str = "# Punch List — night\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n  - Budget: soft 30m, hard 1h\n\n  - note\n- [ ] **2. Two.** <!-- id: bb22 -->\n- [ ] **3. Old.**\n";

fn site(f: &Fixture) {
    f.file("state-version", "5\n");
    f.file("rules.json", "{\"receipts\": {\"enabled\": true, \"usage\": \"off\"}, \"shift\": {\"itemBudget\": \"soft 2h\"}}\n");
    f.file("shifts/night/punch-list.md", LIST);
    f.file("shifts/night/runtime/budget.tsv", "1. One.\tsoft\t1797000000\taa11\n3. Old.\thard\t1797000100\t\n2. Two.\tsoft\t1797000200\tbb22\n");
    f.file(
        "shifts/night/inbox/parking-lot.md",
        "# Parking lot\n\n---\n\n- First? · why\n- Second? · why\n",
    );
    f.file(
        "shifts/night/inbox/snag-log.md",
        "# Snag Log\n\n---\n\n- A snag · seen · open\n",
    );
    f.file(
        "shifts/night/runtime/usage/inbox-seen",
        "parking-lot\tFirst? · why\n",
    );
    f.file(
        "shifts/night/runtime/.shift-session",
        "sid\n/t/s.jsonl\n3\n4\ncodex\n",
    );
    f.file(
        "shifts/night/runtime/worker-result",
        "host=cursor\neffort=low\neffort=xhigh\n",
    );
}

#[test]
fn shift_records_match_the_shell() {
    let (theirs, ours) = (
        Fixture::new("records-shell"),
        Fixture::new("records-native"),
    );
    site(&theirs);
    site(&ours);
    std::env::set_var("NIGHTSHIFT_SHIFT", "night");
    let s = Site::open(&ours.project, Some("night".to_owned())).expect("the site opens");
    for key in ["enabled", "usage", "duration"] {
        assert_eq!(
            records::receipts(&s, key),
            shell(&theirs, "ns_receipts \"$2\" \"$3\"", &[key]),
            "{key}"
        );
    }
    for (label, kind) in [
        ("1. One.", "soft"),
        ("3. Old.", "hard"),
        ("2. Two.", "hard"),
    ] {
        let expected = shell(
            &theirs,
            "ns_budget_reached \"$1\" \"$3\" \"$4\"",
            &[label, kind],
        );
        assert_eq!(
            records::budget_reached(&s, label, kind).map_or_default(|v| v + "\n"),
            expected,
            "{label} {kind}"
        );
    }
    for label in ["1. One.", "2. Two."] {
        assert_eq!(
            records::budget_text(&s, label),
            shell(&theirs, "ns_budget_text \"$2\" \"$3\"", &[label]),
            "{label}"
        );
    }
    for label in ["1. One.", "3. Old."] {
        shell(&theirs, "ns_budget_forget \"$1\" \"$3\"", &[label]);
        records::budget_forget(&s, label).expect("the budget is forgotten");
    }
    let read = |f: &Fixture, rel: &str| {
        std::fs::read_to_string(f.project.join(".nightshift/shifts/night").join(rel))
            .unwrap_or_default()
    };
    assert_eq!(
        read(&ours, "runtime/budget.tsv"),
        read(&theirs, "runtime/budget.tsv")
    );
    for kind in ["parking-lot", "snag-log"] {
        let expected = shell(&theirs, "_ns_inbox_unseen_keys \"$1\" \"$3\"", &[kind]);
        let keys = records::unseen_keys(&s, kind);
        assert_eq!(
            keys.iter().fold(String::new(), |out, k| out + k + "\n"),
            expected,
            "{kind}"
        );
        let file = theirs.project.join("keys.txt");
        std::fs::write(&file, &expected).expect("the keys");
        shell(
            &theirs,
            "_ns_inbox_remember \"$1\" \"$3\" \"$4\"",
            &[kind, &file.display().to_string()],
        );
        records::remember(&s, kind, &keys).expect("the keys are remembered");
    }
    assert_eq!(
        read(&ours, "runtime/usage/inbox-seen"),
        read(&theirs, "runtime/usage/inbox-seen")
    );
    assert_eq!(
        records::session_line(&s, 2),
        shell(&theirs, "ns_session_line \"$1\" 2", &[]).trim_end()
    );
    assert_eq!(
        records::session_host(&s),
        shell(&theirs, "ns_session_host \"$1\"", &[])
    );
    assert_eq!(
        records::launch_effort(&s),
        shell(
            &theirs,
            "NIGHTSHIFT_SHIFT= ns_session_launch_effort \"$1\"",
            &[]
        )
        .trim_end()
    );
    shell(
        &theirs,
        "ns_record_reason \"$1\" \"$3\" \"$4\"",
        &["owner-stop", "by\tme  "],
    );
    records::record_reason(&s, "owner-stop", "by\tme  ").expect("the reason is written");
    assert_eq!(
        read(&ours, "runtime/.watch-reason"),
        read(&theirs, "runtime/.watch-reason")
    );
}
