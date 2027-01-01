//! Finding what a request in the person's words means, over a project's real records: runs named
//! alike, items that failed on different days, and the receipts that say when.

#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "a test prepares and reads the disk from outside the program"
)]

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use nightshift_application::app::find::{among, Destination, Project, Sources};
use nightshift_application::system::clock::{self, Precision};
use nightshift_domain::calendar::{civil_from_days, days_from_civil};
use nightshift_domain::find::Kind;

/// Whoever has the process's environment, which every test of this file reads.
static ENVIRONMENT: Mutex<()> = Mutex::new(());

/// A folder of its own, which the person's data folder is in too, removed afterwards.
struct Folder {
    root: PathBuf,
    _environment: MutexGuard<'static, ()>,
}

impl Folder {
    fn new(name: &str) -> Self {
        let held = ENVIRONMENT.lock().unwrap_or_else(PoisonError::into_inner);
        nightshift_application::connect(nightshift_infra::adapters());
        let root = std::env::temp_dir().join(format!("ns-find-{name}-{}", std::process::id()));
        if root.exists() {
            std::fs::remove_dir_all(&root).expect("an earlier folder is removed");
        }
        std::fs::create_dir_all(&root).expect("the folder is made");
        for name in ["XDG_DATA_HOME", "LOCALAPPDATA"] {
            std::env::set_var(name, root.join("data"));
        }
        Self {
            root,
            _environment: held,
        }
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        if let Err(e) = std::fs::remove_dir_all(&self.root) {
            eprintln!("{} was not removed: {e}", self.root.display());
        }
    }
}

/// Local noon `days_back` days before today, as UNIX seconds.
fn noon(days_back: i64) -> i64 {
    let today = clock::today();
    let part = |a: usize, b: usize| today[a..b].parse::<i64>().expect("a date");
    let (y, m, d) =
        civil_from_days(days_from_civil(part(0, 4), part(5, 7), part(8, 10)) - days_back);
    clock::parse_local(&format!("{y:04}-{m:02}-{d:02}T12:00:00")).expect("noon is on the clock")
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("the folders are made");
    std::fs::write(path, text).expect("the record is written");
}

/// A live run with one item, one receipt whose work ended half an hour after `at`, and one gate
/// check at `at` that passed or failed.
fn run(project: &Path, name: &str, title: &str, item: (&str, &str), at: i64, passed: bool) {
    let dir = project.join(".nightshift/shifts").join(name);
    let (id, item_title) = item;
    let mark = if passed { "x" } else { " " };
    std::fs::create_dir_all(&dir).expect("the shift's folder is made");
    nightshift_application::shift::punch_file::create(
        &dir.join(nightshift_domain::list_files::CONTRACT_FILE),
        &format!("# Punch List — {title}\n\n## Items\n\n- [{mark}] **1. {item_title}.** <!-- id: {id} -->\n"),
    )
    .expect("the list is written");
    let stamp = |s: i64| clock::local_time(s, Precision::Minute).expect("a moment");
    write(
        &dir.join(format!("receipts/01-{name}-{id}.md")),
        &format!(
            "# 1. {item_title}.\n\n| Time | |\n| --- | --- |\n| span | {} \u{2192} {} |\n",
            stamp(at),
            stamp(at + 1800)
        ),
    );
    let exit = i32::from(!passed);
    write(
        &dir.join("runtime/events/worker-test.jsonl"),
        &format!(
            "{{\"id\":\"{name}-check\",\"at\":{at},\"kind\":\"check\",\"item\":\"{id}\",\"reason\":\"gate\",\"data\":{{\"command\":\"make inspect\",\"exit\":{exit}}}}}\n"
        ),
    );
}

fn plant(folder: &Folder) -> Sources {
    let project = folder.root.join("plant");
    write(&project.join(".nightshift/state-version"), "5\n");
    run(
        &project,
        "nightly-inspection",
        "Nightly inspection",
        ("p1mp", "Check the pumps"),
        noon(1),
        false,
    );
    run(
        &project,
        "weekly-inspection",
        "Weekly inspection",
        ("v4lv", "Check the valves"),
        noon(3),
        false,
    );
    run(
        &project,
        "inspection-notes",
        "Inspection notes",
        ("n0te", "File the notes"),
        noon(1),
        true,
    );
    Sources {
        projects: vec![Project {
            id: "plant-id".into(),
            name: "Plant".into(),
            path: project,
        }],
        sessions: Vec::new(),
        councils: Vec::new(),
    }
}

fn found(sources: &Sources, request: &str) -> Vec<Destination> {
    among(sources, request, &clock::today(), &clock::local_day).expect("the records read")
}

#[test]
fn yesterdays_failed_inspection_is_the_run_whose_item_failed_yesterday_with_its_receipt_and_time() {
    let folder = Folder::new("yesterday");
    let sources = plant(&folder);
    let all = found(&sources, "Show me yesterday's failed inspection");
    let first = &all[0];
    assert_eq!(
        (first.kind, first.shift_id.as_deref()),
        (Kind::Shift, Some("nightly-inspection")),
        "{all:#?}"
    );
    assert_eq!(first.path, "/projects/plant-id/shifts/nightly-inspection");
    assert_eq!(first.matched, ["inspection", "failed", "yesterday"]);
    let receipt = all
        .iter()
        .find(|d| d.kind == Kind::Receipt && d.shift_id.as_deref() == Some("nightly-inspection"))
        .expect("the run's receipt is among the places");
    // The receipt's own table rounds its span to the minute.
    let ended = (noon(1) + 1800) / 60 * 60;
    assert_eq!(receipt.at, Some(ended));
    assert_eq!(
        receipt.path,
        "/projects/plant-id/shifts/nightly-inspection?highlight=receipt%3A01-nightly-inspection-p1mp"
    );
    assert_eq!(receipt.title, "Check the pumps.");
    assert!(
        all.iter()
            .any(|d| d.kind == Kind::Item && d.shift_id.as_deref() == Some("nightly-inspection")),
        "{all:#?}"
    );
    // The ones that failed another day, or did not fail, are not what was asked for.
    assert!(
        all.iter()
            .all(|d| d.shift_id.as_deref() == Some("nightly-inspection")),
        "{all:#?}"
    );
}

#[test]
fn an_ambiguous_request_answers_every_place_it_may_mean_and_an_unknown_one_none() {
    let folder = Folder::new("ambiguous");
    let sources = plant(&folder);
    let shifts: Vec<Option<String>> = found(&sources, "the inspection run")
        .into_iter()
        .filter(|d| d.kind == Kind::Shift)
        .map(|d| d.shift_id)
        .collect();
    assert_eq!(shifts.len(), 3, "{shifts:?}");
    assert_eq!(found(&sources, "the lighthouse keeper"), Vec::new());
}
