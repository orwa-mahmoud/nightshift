//! Every session of every agent over a made-up home: what is measured again, what a project that is
//! gone leaves, and how one agent's trouble leaves the others as they are.

use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use nightshift_application::app::agent_sessions::{all, take_out, Asked};
use nightshift_application::app::projects;
use nightshift_application::system::fs::OnDisk as _;
use nightshift_application::system::{env, fs, process};
use nightshift_domain::ports::{trash::Trash, Ports};
use serde_json::{json, Value};

const LAMP: &str = "0193a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b";
const STUCK: &str = "99999999-2222-4333-8444-555555555555";
const HALL: &str = "11111111-2222-4333-8444-555555555555";

/// Whoever has the process's environment, which every test of this file reads.
static ENVIRONMENT: Mutex<()> = Mutex::new(());

/// Whether the system of the tests has a Trash, which every home begins with.
static HAS_TRASH: AtomicBool = AtomicBool::new(true);

/// A Trash in the made-up home, so that the person's own is left alone.
struct HomeTrash;

fn trash() -> PathBuf {
    PathBuf::from(env::var_os("HOME").expect("a home")).join("trash")
}

impl Trash for HomeTrash {
    fn takes(&self, _path: &Path) -> bool {
        HAS_TRASH.load(Ordering::SeqCst)
    }

    /// Takes every set but one of the session [`STUCK`].
    fn put(&self, sets: &[Vec<PathBuf>]) -> Vec<io::Result<()>> {
        let one = |set: &Vec<PathBuf>| {
            if set
                .iter()
                .any(|path| path.to_string_lossy().contains(STUCK))
            {
                return Err(io::Error::other("the disk said no"));
            }
            fs::create_dir_all(trash())?;
            for path in set {
                let name = path.to_string_lossy().replace(['/', '\\', ':'], "+");
                fs::rename(path, trash().join(name))?;
            }
            Ok(())
        };
        sets.iter().map(one).collect()
    }
}

/// A person's home with nothing in it, removed afterwards.
struct Home {
    root: PathBuf,
    _environment: MutexGuard<'static, ()>,
}

impl Home {
    fn new(name: &str) -> Self {
        let held = ENVIRONMENT.lock().unwrap_or_else(PoisonError::into_inner);
        nightshift_application::connect(Ports {
            trash: Box::new(HomeTrash),
            ..nightshift_infra::adapters()
        });
        HAS_TRASH.store(true, Ordering::SeqCst);
        let root = env::temp_dir().join(format!("ns-all-{name}-{}", env::process_id()));
        if root.is_there() {
            fs::remove_dir_all(&root).expect("an earlier home is removed");
        }
        fs::create_dir_all(&root).expect("the home is made");
        for (names, at) in [
            (["HOME", "USERPROFILE"], ""),
            (["XDG_DATA_HOME", "LOCALAPPDATA"], "data"),
            (["XDG_CONFIG_HOME", "APPDATA"], "config"),
        ] {
            for name in names {
                env::set_var(name, root.join(at));
            }
        }
        for name in ["CLAUDE_CONFIG_DIR", "CODEX_HOME"] {
            env::remove_var(name);
        }
        Self {
            root,
            _environment: held,
        }
    }

    fn write(&self, path: &str, text: &str) -> PathBuf {
        let file = self.root.join(path);
        fs::create_dir_all(file.parent().expect("a parent")).expect("the folders are made");
        fs::write(&file, text).expect("the file is written");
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
        if let Err(e) = fs::remove_dir_all(&self.root) {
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
    fs::create_dir_all(&project).expect("the project is made");
    let lamp = home.claude(LAMP, &project, "Fix the lamp");
    home.claude(HALL, &project, "Sweep the hall");
    let first = look();
    assert_eq!(first["measured"], 2, "{first}");
    let again = look();
    assert_eq!(again["measured"], 0, "{again}");
    assert_eq!(again["sessions"], first["sessions"]);

    let mut open = fs::OpenOptions::new()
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
    fs::create_dir_all(&project).expect("the project is made");
    home.claude(LAMP, &project, "Fix the lamp");
    let gone = |look: &Value| of(&look["sessions"], "id", LAMP)["project"]["gone"].clone();
    assert_eq!(gone(&look()), false);
    fs::remove_dir_all(&project).expect("the project is deleted");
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
    fs::create_dir_all(home.root.join(".gemini/antigravity-cli/conversations"))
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
    fs::rename(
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

/// Takes the sessions `ids` of Claude Code out and answers what the program says: those that went, and
/// why each of the others stayed.
fn taken_out(ids: &[&str], for_good: bool) -> (Vec<String>, Vec<(String, String)>) {
    let sessions: Vec<Value> = ids
        .iter()
        .map(|id| json!({ "agent": "claude", "id": id }))
        .collect();
    let asked = Asked::parse(&json!({ "sessions": sessions, "forGood": for_good }));
    let told = take_out(&asked.expect("sessions are named")).expect("the projects are read");
    let text = |one: &Value, field: &str| one[field].as_str().expect("a text").to_owned();
    let list = |field: &str| told[field].as_array().expect("a list").clone();
    (
        list("moved").iter().map(|one| text(one, "id")).collect(),
        list("kept")
            .iter()
            .map(|one| (text(one, "id"), text(one, "why")))
            .collect(),
    )
}

fn stayed(id: &str, why: &str) -> Vec<(String, String)> {
    vec![(id.to_owned(), why.to_owned())]
}

#[test]
fn a_session_goes_with_all_that_is_its_own_and_nothing_of_another() {
    let home = Home::new("goes");
    let lamp = home.claude(LAMP, &home.root, "Fix the lamp");
    let hall = home.claude(HALL, &home.root, "Sweep the hall");
    let edited = |id: &str| home.write(&format!(".claude/file-history/{id}/a@v1"), "before");
    let (own, others) = (edited(LAMP), edited(HALL));
    let printed = home.write(&format!(".claude/projects/one/{LAMP}/a.txt"), "printed");
    let before = look();
    assert_eq!(of_claude(&before, LAMP)["stays"], Value::Null, "{before}");
    assert_eq!(taken_out(&[LAMP], false), (vec![LAMP.to_owned()], vec![]));
    for gone in [&lamp, &own, &printed] {
        assert!(!gone.is_there(), "{}", gone.display());
    }
    assert!(hall.is_there() && others.is_there());
    assert_eq!(fs::paths_in(trash()).expect("it is there").len(), 3);
    let after = look();
    let bytes = |look: &Value, id: &str| of_claude(look, id)["bytes"].as_u64();
    assert_eq!(
        of(&after["agents"], "agent", "claude")["bytes"].as_u64(),
        bytes(&before, HALL),
        "the room shows at once"
    );
}

fn of_claude<'a>(look: &'a Value, id: &str) -> &'a Value {
    of(&look["sessions"], "id", id)
}

#[test]
fn one_that_started_to_run_or_cannot_be_moved_stays_and_the_others_go() {
    let home = Home::new("runs");
    for id in [LAMP, HALL, STUCK] {
        home.claude(id, &home.root, "Fix the lamp");
    }
    assert_eq!(of_claude(&look(), LAMP)["stays"], Value::Null);
    let pid = env::process_id().to_string();
    let noted = json!({ "pid": env::process_id(), "sessionId": LAMP, "procStart": process::start_time(&pid) });
    home.write(".claude/sessions/1.json", &noted.to_string());
    let (moved, mut kept) = taken_out(&[LAMP, HALL, STUCK, "gone"], false);
    kept.sort();
    assert_eq!(moved, [HALL]);
    let mut expected = [
        stayed(LAMP, "running"),
        stayed(STUCK, "failed"),
        stayed("gone", "gone"),
    ]
    .concat();
    expected.sort();
    assert_eq!(kept, expected);
    let after = look();
    assert_eq!(of_claude(&after, LAMP)["stays"], "running");
    assert_eq!(of_claude(&after, STUCK)["title"], "Fix the lamp");
}

#[test]
fn a_session_of_a_shift_that_is_not_over_stays_until_it_is() {
    let home = Home::new("shift");
    let project = home.root.join("lamp");
    home.claude(LAMP, &project, "Fix the lamp");
    home.write("lamp/.nightshift/state-version", "5\n");
    let night = "lamp/.nightshift/shifts/night";
    let list = |mark: &str| {
        let text = format!("# Punch List\n\n- [{mark}] **Fix the lamp.** <!-- id: ab12 -->\n");
        home.write(&format!("{night}/punch-list.md"), &text);
    };
    list(" ");
    home.write(&format!("{night}/runtime/.shift-session"), LAMP);
    projects::add(&project.display().to_string(), false).expect("the project is listed");
    assert_eq!(of_claude(&look(), LAMP)["stays"], "shift");
    assert_eq!(taken_out(&[LAMP], true), (vec![], stayed(LAMP, "shift")));
    list("x");
    home.write(&format!("{night}/runtime/.ended"), "");
    let after = look();
    assert_eq!(of_claude(&after, LAMP)["stays"], Value::Null, "{after}");
    assert_eq!(
        of_claude(&after, LAMP)["pointers"][0]["id"],
        "night",
        "the question names it"
    );
}

#[test]
fn without_a_trash_a_session_goes_only_when_the_person_agreed_that_it_is_for_good() {
    let home = Home::new("for-good");
    let lamp = home.claude(LAMP, &home.root, "Fix the lamp");
    home.write(&format!(".claude/projects/one/{LAMP}/a.txt"), "printed");
    HAS_TRASH.store(false, Ordering::SeqCst);
    assert_eq!(of(&look()["agents"], "agent", "claude")["trash"], false);
    assert_eq!(taken_out(&[LAMP], false), (vec![], stayed(LAMP, "noTrash")));
    assert!(lamp.is_there());
    assert_eq!(taken_out(&[LAMP], true), (vec![LAMP.to_owned()], vec![]));
    assert!(!lamp.is_there() && !trash().is_there());
}
