//! What the app's pages say while it hears of every change among the records, as the running app does.
//! Windows lets no program set a folder's time as these do.
#![cfg(unix)]

use std::path::Path;
use std::time::{Duration, SystemTime};

use nightshift_application::app::{overview, projects, shifts};
use nightshift_application::host::limits;
use nightshift_application::told_changes;

/// Writes `text` to `file` in `project`, an hour ago as its time and that of every folder above it say.
fn written(project: &Path, file: &Path, text: &str) {
    let folder = file.parent().expect("its folder");
    std::fs::create_dir_all(folder).expect("the folder is made");
    std::fs::write(file, text).expect("it is written");
    let at = SystemTime::now() - Duration::from_secs(3600);
    for path in file.ancestors().take_while(|path| *path != project) {
        std::fs::File::open(path)
            .and_then(|open| open.set_modified(at))
            .expect("its time is set");
    }
}

/// Nobody tells of this change: the folder of the screenshot is none of those the app watches.
#[test]
fn the_page_of_a_shift_at_rest_shows_evidence_added_a_moment_ago() {
    nightshift_application::connect(nightshift_infra::adapters());
    let project = std::env::temp_dir().join(format!("nightshift-kept-{}", std::process::id()));
    let records = project.join(".nightshift");
    let night = records.join("shifts/night");
    let put = |file: &Path, text: &str| written(&project, file, text);
    put(&records.join("state-version"), "5\n");
    put(
        &night.join("contract.md"),
        "# Punch List — Night\n\n## Items\n\n- [x] **Draw it.** <!-- id: aaaa -->\n",
    );
    put(&night.join("receipts/01-draw-it-aaaa.md"), "# Draw it\n");
    put(&night.join("receipts/01-draw-it-aaaa/before.png"), "a");
    told_changes::listen();
    let evidence = || {
        let (shift, _) = shifts::one(&project, "night").expect("the shift reads");
        shift.evidence.len()
    };

    let before = evidence();
    assert_eq!(before, evidence());
    // Past the moment in which several pages that ask at once get one answer.
    std::thread::sleep(Duration::from_millis(1100));
    put(&night.join("receipts/01-draw-it-aaaa/after.png"), "b");
    assert_eq!(evidence(), before + 1);
    std::fs::remove_dir_all(&project).expect("the project is removed");
}

/// The projects page asks for every project when one of them changes, so a project nobody works in is
/// not read again for it; a change in the project itself shows at once.
#[test]
fn the_card_of_a_project_at_rest_is_kept_until_a_change_in_it_is_told() {
    nightshift_application::connect(nightshift_infra::adapters());
    let temp = std::env::temp_dir().canonicalize();
    let root = temp
        .expect("its real name")
        .join(format!("nightshift-cards-{}", std::process::id()));
    std::env::set_var("XDG_CONFIG_HOME", root.join("config"));
    let question = |project: &str, name: &str| {
        let records = root.join(project).join(".nightshift");
        let file = records.join(format!("inbox/decisions/{name}.md"));
        written(
            &root,
            &file,
            "---\nkind: decision\nstatus: open\n---\n# Which one?\n\nThis one.\n",
        );
        file
    };
    let list = "# Punch List \u{2014} Night\n\n## Items\n\n- [ ] **Draw it.** <!-- id: aaaa -->\n";
    for project in ["harbor", "pier"] {
        let records = root.join(project).join(".nightshift");
        written(&root, &records.join("state-version"), "5\n");
        written(&root, &records.join("shifts/night/contract.md"), list);
        question(project, "first-ab12");
        let path = root.join(project).display().to_string();
        projects::add(&path, false).expect("the project is listed");
    }
    told_changes::listen();
    let open = || {
        let page = overview::every_project().expect("the projects read");
        let each = page["projects"].as_array().expect("a list").clone();
        let open = |p: &serde_json::Value| p["openDecisions"]["total"].as_u64();
        each.iter().filter_map(open).collect::<Vec<_>>()
    };

    assert_eq!(open(), [1, 1]);
    question("harbor", "second-cd34");
    let of_pier = question("pier", "second-cd34");
    told_changes::changed(&of_pier);
    assert_eq!(open(), [1, 2], "only the change in pier was told");

    let armed = root.join("harbor/.nightshift/shifts/night/runtime/.shift-armed");
    written(&root, &armed, "");
    told_changes::changed(&armed);
    assert_eq!(open(), [2, 2]);
    question("harbor", "third-ef56");
    std::thread::sleep(Duration::from_millis(3100));
    assert_eq!(
        open(),
        [3, 2],
        "who works a shift can end with no change told, so its project is soon read again"
    );
    std::fs::remove_dir_all(&root).expect("the projects are removed");
}

/// Nobody tells of a change to an agent's own files either.
#[test]
fn a_subagent_that_is_handed_more_work_counts_as_working_again_at_once() {
    nightshift_application::connect(nightshift_infra::adapters());
    let root = std::env::temp_dir().join(format!("nightshift-subagent-{}", std::process::id()));
    let transcript = root.join("agent-a1.jsonl");
    let reply = r#"{"type":"assistant","message":{"role":"assistant","stop_reason":"end_turn"}}"#;
    written(&root, &transcript, &format!("{reply}\n"));
    told_changes::listen();

    assert!(limits::claude_subagent_finished(&transcript));
    let more = r#"{"type":"user","message":{"role":"user","content":"Go on."}}"#;
    written(&root, &transcript, &format!("{reply}\n{more}\n"));
    assert!(!limits::claude_subagent_finished(&transcript));
    std::fs::remove_dir_all(&root).expect("the transcript is removed");
}
