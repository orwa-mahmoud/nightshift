//! What the app's pages say while it hears of every change among the records, as the running app does.
//! Windows lets no program set a folder's time as these do.
#![cfg(unix)]

use std::path::Path;
use std::time::{Duration, SystemTime};

use nightshift_application::app::shifts;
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
