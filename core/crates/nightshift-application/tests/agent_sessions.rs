//! Every session of every agent over a made-up home: what is measured again, what a project that is
//! gone leaves, and how one agent's trouble leaves the others as they are.

#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "a test prepares and reads the disk from outside the program"
)]

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use nightshift_application::app::agent_sessions::all;
use serde_json::{json, Value};

const LAMP: &str = "0193a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b";
const HALL: &str = "11111111-2222-4333-8444-555555555555";

/// Whoever has the process's environment, which every test of this file reads.
static ENVIRONMENT: Mutex<()> = Mutex::new(());

/// A person's home with nothing in it, removed afterwards.
struct Home {
    root: PathBuf,
    _environment: MutexGuard<'static, ()>,
}

impl Home {
    fn new(name: &str) -> Self {
        let held = ENVIRONMENT.lock().unwrap_or_else(PoisonError::into_inner);
        nightshift_application::connect(nightshift_infra::adapters());
        let root = std::env::temp_dir().join(format!("ns-all-{name}-{}", std::process::id()));
        if root.exists() {
            std::fs::remove_dir_all(&root).expect("an earlier home is removed");
        }
        std::fs::create_dir_all(&root).expect("the home is made");
        for (names, at) in [
            (["HOME", "USERPROFILE"], ""),
            (["XDG_DATA_HOME", "LOCALAPPDATA"], "data"),
            (["XDG_CONFIG_HOME", "APPDATA"], "config"),
        ] {
            for name in names {
                std::env::set_var(name, root.join(at));
            }
        }
        for name in ["CLAUDE_CONFIG_DIR", "CODEX_HOME"] {
            std::env::remove_var(name);
        }
        Self {
            root,
            _environment: held,
        }
    }

    fn write(&self, path: &str, text: &str) -> PathBuf {
        let file = self.root.join(path);
        std::fs::create_dir_all(file.parent().expect("a parent")).expect("the folders are made");
        std::fs::write(&file, text).expect("the file is written");
        file
    }

    /// A session of Claude Code that worked in `folder`.
    fn claude(&self, id: &str, folder: &Path, asked: &str) -> PathBuf {
        let line = json!({ "type": "user", "cwd": folder, "message": { "content": asked } });
        self.write(
            &format!(".claude/projects/one/{id}.jsonl"),
            &format!("{line}\n"),
        )
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        if let Err(e) = std::fs::remove_dir_all(&self.root) {
            eprintln!("{} was not removed: {e}", self.root.display());
        }
    }
}

fn look() -> Value {
    all().expect("the sessions are read")
}

fn of<'a>(list: &'a Value, field: &str, is: &str) -> &'a Value {
    list.as_array()
        .expect("a list")
        .iter()
        .find(|one| one[field] == is)
        .unwrap_or_else(|| panic!("no {is} in {list}"))
}

#[test]
fn only_what_changed_is_measured_again() {
    let home = Home::new("again");
    let project = home.root.join("lamp");
    std::fs::create_dir_all(&project).expect("the project is made");
    let lamp = home.claude(LAMP, &project, "Fix the lamp");
    home.claude(HALL, &project, "Sweep the hall");
    let first = look();
    assert_eq!(first["measured"], 2, "{first}");
    let again = look();
    assert_eq!(again["measured"], 0, "{again}");
    assert_eq!(again["sessions"], first["sessions"]);

    let mut open = std::fs::OpenOptions::new()
        .append(true)
        .open(lamp)
        .expect("it opens");
    open.write_all(&vec![b' '; 200_000]).expect("it grows");
    drop(open);
    let grown = look();
    assert_eq!(grown["measured"], 1, "{grown}");
    let size = |look: &Value| of(&look["sessions"], "id", LAMP)["bytes"].as_u64();
    assert!(size(&grown) > size(&first), "{grown}");

    home.write(
        &format!(".claude/projects/one/{HALL}/tool-results/a.txt"),
        "printed",
    );
    assert_eq!(
        look()["measured"],
        1,
        "a session with a new folder is measured again"
    );
}

#[test]
fn an_agents_sum_is_that_of_its_sessions() {
    let home = Home::new("sum");
    home.claude(LAMP, &home.root, "Fix the lamp");
    home.claude(HALL, &home.root, "Sweep the hall");
    let look = look();
    let each: u64 = look["sessions"]
        .as_array()
        .expect("a list")
        .iter()
        .filter_map(|session| session["bytes"].as_u64())
        .sum();
    assert!(each > 0);
    assert_eq!(of(&look["agents"], "agent", "claude")["bytes"], each);
}

#[test]
fn a_session_of_a_deleted_project_stays_and_is_marked() {
    let home = Home::new("gone");
    let project = home.root.join("lamp");
    std::fs::create_dir_all(&project).expect("the project is made");
    home.claude(LAMP, &project, "Fix the lamp");
    let gone = |look: &Value| of(&look["sessions"], "id", LAMP)["project"]["gone"].clone();
    assert_eq!(gone(&look()), false);
    std::fs::remove_dir_all(&project).expect("the project is deleted");
    let after = look();
    assert_eq!(gone(&after), true, "{after}");
    assert_eq!(after["measured"], 0);
    assert_eq!(of(&after["sessions"], "id", LAMP)["title"], "Fix the lamp");
}

#[test]
fn each_agent_says_how_it_stands_and_none_hides_another() {
    let home = Home::new("states");
    home.claude(LAMP, &home.root, "Fix the lamp");
    home.write(
        ".codex/sessions/2027/01/02/conversation-7.bin",
        "another shape",
    );
    std::fs::create_dir_all(home.root.join(".gemini/antigravity-cli/conversations"))
        .expect("the folder is made");
    let look = look();
    let state = |agent: &str| of(&look["agents"], "agent", agent)["state"].clone();
    assert_eq!(state("claude"), "read", "{look}");
    assert_eq!(state("codex"), "changed");
    assert_eq!(state("cursor"), "notInstalled");
    assert_eq!(state("antigravity"), "none");
}

#[test]
fn an_agent_whose_sessions_moved_elsewhere_is_told_as_changed() {
    let home = Home::new("moved");
    home.claude(LAMP, &home.root, "Fix the lamp");
    look();
    std::fs::rename(
        home.root.join(".claude/projects"),
        home.root.join(".claude/conversations"),
    )
    .expect("the folder is renamed");
    let look = look();
    assert_eq!(
        of(&look["agents"], "agent", "claude")["state"],
        "changed",
        "{look}"
    );
}
