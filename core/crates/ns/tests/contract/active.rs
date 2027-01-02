//! The item being worked is chosen as the shell runtime chooses it.

use std::fs::File;
use std::process::Command;
use std::time::{Duration, SystemTime};

use crate::support::Fixture;
use nightshift_application::project::site::Site;
use nightshift_application::shift::active::{at_work, item};

const LIST: &str = "# Punch List — night\n\n## Items\n\n- [x] **1. Done.** <!-- id: aa11 -->\n- [ ] **2. Second.** <!-- id: bb22 -->\n- [ ] **3. Third.** <!-- id: cc33 -->\n- [ ] **4. Fourth.**\n";

fn touch(site: &Fixture, rel: &str, seconds_ago: u64) {
    let path = site.project.join(".nightshift").join(rel);
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder is created");
    if !path.exists() {
        std::fs::write(&path, "x\n").expect("the file is written");
    }
    let when = SystemTime::now() - Duration::from_secs(seconds_ago);
    File::options()
        .write(true)
        .open(&path)
        .expect("opens")
        .set_modified(when)
        .expect("the time is set");
}

fn shell(site: &Fixture) -> String {
    let lib = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../plugins/nightshift/lib/lib.sh");
    let out = {
        let mut command = Command::new("bash");
        command
            .arg("-c")
            .arg(format!(
                ". '{}'; ns_active_item '{}'",
                lib.display(),
                site.project.display()
            ))
            .env("NIGHTSHIFT_SHIFT", "night");
        crate::recorded::shell(&mut command)
    };
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn native(site: &Fixture) -> String {
    std::env::set_var("NIGHTSHIFT_SHIFT", "night");
    let s = Site::open(&site.project, Some("night".to_owned())).expect("the site opens");
    item(&s).unwrap_or_default()
}

fn base(name: &str) -> Fixture {
    let site = Fixture::new(name);
    site.file("state-version", "5\n");
    site.file("shifts/night/punch-list.md", LIST);
    site
}

#[test]
fn the_active_item_matches_the_shell_runtime() {
    let none = base("active-none");
    assert_eq!(native(&none), shell(&none), "no receipts");

    let newer = base("active-newer");
    touch(&newer, "shifts/night/receipts/02-second-bb22.md", 300);
    touch(&newer, "shifts/night/receipts/03-third-cc33.md", 100);
    assert_eq!(native(&newer), shell(&newer), "the newest receipt");

    let reference = base("active-reference");
    touch(&reference, "shifts/night/receipts/03-third-cc33.md", 600);
    touch(&reference, "shifts/night/runtime/usage/item-start", 60);
    reference.file("shifts/night/runtime/usage/active", "4. Fourth.\n");
    assert_eq!(
        native(&reference),
        shell(&reference),
        "a receipt older than Start, the active span"
    );

    let legacy = base("active-legacy");
    touch(&legacy, "shifts/night/receipts/04-fourth.md", 10);
    assert_eq!(native(&legacy), shell(&legacy), "a receipt named by label");

    let held = base("active-held");
    let mut sleeper = crate::support::agent_at_work(&held);
    touch(&held, "shifts/night/receipts/02-second-bb22.md", 10);
    assert_eq!(
        native(&held),
        shell(&held),
        "an item a running helper holds"
    );
    sleeper.kill().expect("the sleeper is stopped");
    sleeper.wait().expect("the sleeper is reaped");
}

#[test]
fn an_item_given_to_a_worker_is_not_the_coordinators_while_a_agent_runs() {
    let site = base("active-given");
    site.file(
        "shifts/night/punch-list.md",
        &LIST.replace(
            "<!-- id: cc33 -->\n",
            "<!-- id: cc33 -->\n  - Worker: codex\n",
        ),
    );
    let mut sleeper = crate::support::agent_at_work(&site);
    assert_eq!(native(&site), "4. Fourth.", "the next one nobody was given");
    touch(&site, "shifts/night/receipts/03-third-cc33.md", 10);
    assert_eq!(native(&site), "3. Third.", "its receipt says it took it on");
    let receipt = ".nightshift/shifts/night/receipts/03-third-cc33.md";
    std::fs::remove_file(site.project.join(receipt)).expect("removed");
    sleeper.kill().expect("the sleeper is stopped");
    sleeper.wait().expect("the sleeper is reaped");
    assert_eq!(
        native(&site),
        "2. Second.",
        "with nobody at work, the first"
    );
}

#[test]
fn an_item_is_worked_only_once_somebody_took_it_up() {
    let site = base("active-taken-up");
    let open = || Site::open(&site.project, Some("night".to_owned())).expect("the site opens");
    assert_eq!(at_work(&open()), ["bb22"], "a Coordinator alone is at it");

    let mut sleeper = crate::support::agent_at_work(&site);
    let receipt = "shifts/night/receipts/03-third-cc33.md";
    site.file(
        receipt,
        "# 3. Third.\n\n<!-- usage -->\n**Tokens:** 12\n<!-- /usage -->\n\n<!-- item: 3. Third. -->\n",
    );
    assert_eq!(
        at_work(&open()),
        ["bb22"],
        "what the runtime writes takes nothing up"
    );
    site.file(receipt, "# 3. Third.\n\nThe page is read first.\n");
    assert_eq!(at_work(&open()), ["bb22", "cc33"]);
    sleeper.kill().expect("the sleeper is stopped");
    sleeper.wait().expect("the sleeper is reaped");
}

/// The app notes what changed in a list as it hears of it, also when the project is moved just then.
#[test]
fn holding_the_records_of_a_project_that_was_moved_away_makes_none_at_its_old_place() {
    let f = Fixture::new("active-moved");
    f.file("state-version", "5\n");
    let site = Site::open(&f.project, None).expect("the records");
    assert!(
        site.hold(1).is_some(),
        "its own folder for the lock is made when it is not there"
    );
    let away = f.project.with_extension("away");
    std::fs::rename(&f.project, &away).expect("moved");
    assert!(site.hold(1).is_none());
    assert!(!f.project.exists());
    std::fs::rename(&away, &f.project).expect("back");
    assert!(site.hold(1).is_some());
}
