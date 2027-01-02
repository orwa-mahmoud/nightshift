//! `ns share` and `ns room` across two clones of one repository with no database between them:
//! a subset is shared by rewriting only Nightshift's block of the ignore file, Nightshift stages
//! nothing, personal records keep their own history in each person's room, a start names the rules and
//! plans others changed and goes on, a shift goes on in any clone, a conflict is reconciled with plain Git without losing either side, and
//! the same works offline with no repository at all. A team's records behave the same in the
//! project's repository and in one of their own, and a private backup stays its owner's alone. What
//! others get names nobody's computer, and records that already do, or that seem to hold a password
//! or key, are cleaned only when asked.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

use nightshift_application::project::site::Site;

use crate::support::{clean, execute, git_identity, plugin_root, spelled};

const RULES: &str =
    include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json");
/// A plan that names its shift's folder, and links to a file of the project beside the records.
const PLAN: &str = "# Punch List — Harbor\n\n## Shift contract\n\nBuild what [the project](../../../README.md) says, and keep notes in $SHIFT/receipts.\n\n## Items\n\n- [ ] **1. Pier.** <!-- id: aa11 -->\n";

/// A conversation's id as its host gives it, and what shared records call it.
const CONVERSATION: &str = "5c0e8a1f-6a2b-4c3d-9e4f-0a1b2c3d4e5f";
const LABEL: &str = "5c0e8a1f";

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// A throwaway folder for one test, removed when it ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        git_identity();
        let at = std::env::temp_dir().join(format!("ns-share-{}-{name}", std::process::id()));
        clean(&at);
        fs::create_dir_all(&at).expect("the scratch folder is made");
        Self(
            nightshift_application::system::fs::resolved(&at).expect("the scratch folder resolves"),
        )
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        clean(&self.0);
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?} in {}: {}",
        dir.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// What Git has staged in `dir`.
fn staged(dir: &Path) -> String {
    git(dir, &["diff", "--cached", "--name-only"])
}

/// Run `ns <args>` for `project` with `home` as the person's home, and give its JSON answer.
fn ns(project: &Path, home: &Path, args: &[&str]) -> Value {
    let mut args = args.to_vec();
    args.insert(1, "--json");
    let (out, err, code) = ns_raw(project, home, &args);
    assert_eq!(code, 0, "ns {args:?}: {out}{err}");
    serde_json::from_str(out.trim())
        .unwrap_or_else(|e| panic!("ns {args:?} printed no JSON: {e}: {out}"))
}

fn ns_raw(project: &Path, home: &Path, args: &[&str]) -> (String, String, i32) {
    let mut command = ns_command(project, home);
    command
        .args(&args[..1])
        .arg("--project")
        .arg(project)
        .args(&args[1..]);
    execute(command, None)
}

/// `ns` as the person whose home is `home` runs it in `project`.
fn ns_command(project: &Path, home: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .current_dir(project)
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("NIGHTSHIFT_PLUGIN_ROOT", plugin_root())
        .env_remove("NIGHTSHIFT_SHIFT")
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR");
    command
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().expect("a file has a folder")).expect("the folder is made");
    crate::support::write_record(path, text).expect("the file is written");
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_str().map(str::to_owned))
        .collect()
}

/// A project's records as Setup leaves them for a team: the shipped ignore file and a run with a
/// receipt, evidence and the run's runtime scratch.
fn records(project: &Path) {
    let ns = project.join(".nightshift");
    let template =
        repo_root().join("plugins/nightshift/skills/nightshift/references/templates/gitignore.txt");
    fs::create_dir_all(&ns).expect("the state folder is made");
    fs::copy(template, ns.join(".gitignore")).expect("the shipped ignore file is copied");
    write(&ns.join("state-version"), "5\n");
    write(
        &ns.join("plans/harbor/contract.md"),
        "# Harbor\n\nBuild the pier.\n",
    );
    write(
        &ns.join("shifts/night/contract.md"),
        "# Punch List — night\n\n## Items\n\n- [x] **1. Pier.** <!-- id: aa11 -->\n",
    );
    write(
        &ns.join("shifts/night/receipts/01-pier-aa11.md"),
        "# 1. Pier\n\n[the shot](../runtime/evidence/pier.png) and [the log](../runtime/evidence/gone.txt) and [the host](../../../../../../etc/hosts)\n",
    );
    write(&ns.join("shifts/night/runtime/evidence/pier.png"), "png\n");
    write(&ns.join("shifts/night/runtime/.shift-pulse"), "pulse\n");
}

fn category<'a>(state: &'a Value, name: &str) -> &'a Value {
    state["categories"]
        .as_array()
        .and_then(|all| all.iter().find(|c| c["category"] == name))
        .unwrap_or_else(|| panic!("no category {name}: {state}"))
}

fn path_entry<'a>(state: &'a Value, rel: &str) -> &'a Value {
    state["categories"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|c| c["paths"].as_array().into_iter().flatten())
        .find(|p| p["path"] == rel)
        .unwrap_or_else(|| panic!("no path {rel}: {state}"))
}

/// Two clones of one bare repository, each with the home of its own person.
struct Clones {
    base: PathBuf,
    origin: PathBuf,
    a: PathBuf,
    b: PathBuf,
    home_a: PathBuf,
    home_b: PathBuf,
    _scratch: Scratch,
}

#[test]
fn two_clones_share_a_subset_keep_personal_history_and_reconcile_a_conflict() {
    let s = Scratch::new("clones");
    let (origin, a, b) = (s.0.join("origin.git"), s.0.join("a"), s.0.join("b"));
    let (home_a, home_b) = (s.0.join("home-a"), s.0.join("home-b"));
    fs::create_dir_all(&home_a).unwrap();
    fs::create_dir_all(&home_b).unwrap();
    git(&s.0, &["init", "-q", "--bare", "origin.git"]);
    git(&s.0, &["clone", "-q", &origin.display().to_string(), "a"]);
    records(&a);
    write(&a.join("README.md"), "# Harbor\n");
    let c = Clones {
        base: s.0.clone(),
        origin,
        a,
        b,
        home_a,
        home_b,
        _scratch: s,
    };
    solo_then_shared_evidence(&c);
    let room_dir = room_with_history(&c);
    publish_pull_and_start(&c);
    reconcile_a_conflict(&c, &room_dir);
    still_tracked_then_follow(&c);
    promote_from_the_room(&c, &room_dir);
}

fn solo_then_shared_evidence(c: &Clones) {
    let Clones { a, home_a, .. } = c;
    // Solo by default: nothing chosen, the evidence stays with the runner.
    let solo = ns(a, home_a, &["share"]);
    assert_eq!(solo["solo"], true, "{solo}");
    assert_eq!(category(&solo, "evidence")["choice"], "personal");
    let shipped = crate::support::read_record(a.join(".nightshift/.gitignore")).unwrap();

    // Share the evidence: a preview changes nothing, an apply rewrites only Nightshift's block.
    let preview = ns(a, home_a, &["share", "--set", "evidence=shared"]);
    assert_eq!(
        strings(&preview["sharing"]),
        ["shifts/night/runtime/evidence/pier.png"]
    );
    assert_eq!(
        crate::support::read_record(a.join(".nightshift/.gitignore")).unwrap(),
        shipped
    );
    // One --set takes several choices, as its usage writes it.
    let both = ["share", "--set", "decisions=personal", "evidence=shared"];
    assert_eq!(ns(a, home_a, &both)["sharing"], preview["sharing"]);
    let applied = ns(a, home_a, &["share", "--set", "evidence=shared", "--apply"]);
    assert_eq!(applied["applied"], true);
    let ignore = crate::support::read_record(a.join(".nightshift/.gitignore")).unwrap();
    assert!(
        ignore.starts_with(&shipped),
        "the person's lines stay as written:\n{ignore}"
    );
    assert!(
        ignore.contains(nightshift_domain::sharing::BEGIN),
        "{ignore}"
    );
    assert_eq!(staged(a), "", "Nightshift stages nothing");
    let visible = git(a, &["status", "--porcelain", "-uall"]);
    assert!(
        visible.contains(".nightshift/shifts/night/runtime/evidence/pier.png"),
        "{visible}"
    );
    assert!(
        !visible.contains(".shift-pulse"),
        "runtime state stays out: {visible}"
    );

    // The present evidence is followable now; the absent one is a missing link; the host file
    // escapes the workspace.
    let state = ns(a, home_a, &["share"]);
    let links: Vec<(String, String)> = state["unfollowable"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| {
            (
                l["to"].as_str().unwrap().to_owned(),
                l["why"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert_eq!(
        links,
        [
            (
                "../runtime/evidence/gone.txt".to_owned(),
                "missing".to_owned()
            ),
            (
                "../../../../../../etc/hosts".to_owned(),
                "outside".to_owned()
            ),
        ]
    );
    write(
        &a.join(".nightshift/plans/harbor/README.md"),
        "# Harbor\n\n[the contract](contract.md)\n",
    );
    let drawn = ns(a, home_a, &["share"]);
    assert!(strings(&drawn["reconstructable"]).contains(&"plans/harbor/README.md".to_owned()));
    assert!(!strings(&drawn["reconstructable"]).contains(&"plans/harbor/contract.md".to_owned()));
    assert!(!strings(&drawn["reconstructable"])
        .contains(&"shifts/night/receipts/01-pier-aa11.md".to_owned()));
}

fn room_with_history(c: &Clones) -> PathBuf {
    let Clones { a, home_a, .. } = c;
    // The person's own notes live in their room, with a history of its own and no remote.
    let room_a = ns(a, home_a, &["room", "--init-git"]);
    assert_eq!(room_a["history"], true);
    let room_dir = PathBuf::from(room_a["path"].as_str().unwrap());
    assert!(
        !room_dir.starts_with(a),
        "the room is outside the repository"
    );
    write(
        &room_dir.join("notes/idea.md"),
        "# Idea\n\nSee [the sketch](sketch.md).\n",
    );
    write(&room_dir.join("notes/sketch.md"), "# Sketch\n");
    write(
        &room_dir.join("notes/.DS_Store"),
        "left by a file manager\n",
    );
    git(&room_dir, &["add", "-A"]);
    git(&room_dir, &["commit", "-q", "-m", "a personal note"]);
    assert_eq!(git(&room_dir, &["remote"]), "");
    room_dir
}

fn publish_pull_and_start(c: &Clones) {
    let Clones {
        base,
        origin,
        a,
        b,
        home_b,
        ..
    } = c;
    // The person publishes with plain Git; the second clone pulls.
    git(a, &["add", "-A"]);
    git(a, &["commit", "-q", "-m", "share the plans and evidence"]);
    git(a, &["push", "-q", "origin", "HEAD:main"]);
    git(
        base,
        &[
            "clone",
            "-q",
            "-b",
            "main",
            &origin.display().to_string(),
            "b",
        ],
    );
    assert!(b
        .join(".nightshift/shifts/night/runtime/evidence/pier.png")
        .is_file());
    assert!(!b
        .join(".nightshift/shifts/night/runtime/.shift-pulse")
        .exists());

    // What others wrote is listed, and a start names it once and goes on.
    let pulled = ns(b, home_b, &["share"]);
    let named: Vec<&str> = pulled["pulled"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["path"].as_str().unwrap())
        .collect();
    assert!(named.contains(&"plans/harbor/contract.md"), "{pulled}");
    let (out, _, _) = ns_raw(b, home_b, &["start-preflight", "--dry-run"]);
    assert!(!out.contains("refuse pulled"), "{out}");
}

fn reconcile_a_conflict(c: &Clones, room_dir: &Path) {
    let Clones { a, b, home_b, .. } = c;
    // Both edit the plan; the second reconciles with plain Git and keeps both sides' work.
    write(
        &a.join(".nightshift/plans/harbor/contract.md"),
        "# Harbor\n\nBuild the pier.\nPaint it red.\n",
    );
    git(a, &["commit", "-q", "-am", "paint"]);
    git(a, &["push", "-q", "origin", "HEAD:main"]);
    write(
        &b.join(".nightshift/plans/harbor/contract.md"),
        "# Harbor\n\nBuild the pier.\nAdd a light.\n",
    );
    git(b, &["commit", "-q", "-am", "light"]);
    let merged = Command::new("git")
        .args(["pull", "-q", "--no-rebase", "origin", "main"])
        .current_dir(b)
        .output()
        .unwrap();
    assert!(!merged.status.success(), "the edits conflict");
    write(
        &b.join(".nightshift/plans/harbor/contract.md"),
        "# Harbor\n\nBuild the pier.\nPaint it red.\nAdd a light.\n",
    );
    git(b, &["commit", "-q", "-am", "both"]);
    let plan = crate::support::read_record(b.join(".nightshift/plans/harbor/contract.md")).unwrap();
    assert!(
        plan.contains("Paint it red.") && plan.contains("Add a light."),
        "{plan}"
    );
    let changed = ns(b, home_b, &["share"]);
    let named = changed["pulled"].to_string();
    assert!(named.contains("plans/harbor/contract.md"), "{changed}");
    // The first person's room kept its history, untouched by the pull.
    assert!(git(room_dir, &["log", "--oneline"]).contains("a personal note"));
}

fn still_tracked_then_follow(c: &Clones) {
    let Clones { a, home_a, .. } = c;
    // A tracked plan later kept personal is reported as still tracked: its copies stay in history.
    let keep = ns(
        a,
        home_a,
        &["share", "--set", "plans/harbor/contract.md=personal"],
    );
    assert_eq!(strings(&keep["stillTracked"]), ["plans/harbor/contract.md"]);
    let kept = ns(
        a,
        home_a,
        &[
            "share",
            "--set",
            "plans/harbor/contract.md=personal",
            "--apply",
        ],
    );
    assert_eq!(
        strings(&kept["unexpected"]),
        ["plans/harbor/contract.md"],
        "the index is checked again"
    );
    let now = ns(a, home_a, &["share"]);
    let entry = path_entry(&now, "plans/harbor/contract.md");
    assert_eq!(
        (&entry["git"], &entry["choice"], &entry["ownChoice"]),
        (
            &Value::from("tracked"),
            &Value::from("personal"),
            &Value::from(true)
        )
    );
    assert_eq!(staged(a), "", "Nightshift untracks nothing");

    // Clearing the path's own choice drops its line, and it follows its category again.
    let follow = ns(
        a,
        home_a,
        &[
            "share",
            "--set",
            "plans/harbor/contract.md=category",
            "--apply",
        ],
    );
    assert!(
        !strings(&follow["managedAfter"])
            .iter()
            .any(|l| l.contains("plans/harbor")),
        "{follow}"
    );
    assert_eq!(
        path_entry(&ns(a, home_a, &["share"]), "plans/").get("choice"),
        Some(&Value::from("shared"))
    );
    let (_, err, code) = ns_raw(a, home_a, &["share", "--set", "plans=category"]);
    assert_eq!(code, 1, "a category has no category to follow: {err}");
}

fn promote_from_the_room(c: &Clones, room_dir: &Path) {
    let Clones { a, home_a, .. } = c;
    // What can be promoted is listed, without the room's own files, its Git history or hidden files.
    assert_eq!(
        strings(&ns(a, home_a, &["room"])["records"]),
        ["notes/idea.md", "notes/sketch.md"]
    );
    // Promoting a room record previews its dependency, then copies it without staging.
    let promote = ns(a, home_a, &["room", "--promote", "notes/idea.md"]);
    assert_eq!(promote["applied"], false);
    assert_eq!(
        strings(&promote["dependencies"]),
        [crate::support::spelled(
            &nightshift_application::system::fs::resolved(room_dir.join("notes/sketch.md"))
                .unwrap()
                .to_string_lossy()
        )]
    );
    assert!(
        !a.join(".nightshift/notes/idea.md").exists(),
        "a preview copies nothing"
    );
    ns(
        a,
        home_a,
        &["room", "--promote", "notes/idea.md", "--apply"],
    );
    assert!(a.join(".nightshift/notes/idea.md").is_file());
    assert_eq!(staged(a), "");
    assert_eq!(git(a, &["remote"]), "origin\n", "no remote was changed");
}

#[test]
fn a_shared_record_in_another_encoding_stops_nothing() {
    let s = Scratch::new("encoding");
    let (project, home) = (s.0.join("project"), s.0.join("home"));
    fs::create_dir_all(&home).expect("a home");
    records(&project);
    git(&project, &["init", "-q"]);
    // As Windows PowerShell writes what a command printed.
    let notes = project.join(".nightshift/shifts/night/receipts/notes.md");
    crate::support::write_record(&notes, b"\xff\xfeo\0k\0").expect("the notes are written");
    let args = ["share", "--set", "receipts=shared", "--apply"];
    ns(&project, &home, &args);
    let state = ns(&project, &home, &["share"]);
    assert_eq!(category(&state, "receipts")["choice"], "shared");
}

#[test]
fn sharing_works_offline_with_no_repository() {
    let s = Scratch::new("offline");
    let (project, home) = (s.0.join("solo"), s.0.join("home"));
    fs::create_dir_all(&home).unwrap();
    records(&project);
    let state = ns(&project, &home, &["share"]);
    assert_eq!(state["repository"], Value::Null);
    assert_eq!(state["solo"], true);
    let applied = ns(
        &project,
        &home,
        &[
            "share",
            "--set",
            "events=shared",
            "--set",
            "evidence=shared",
            "--apply",
        ],
    );
    assert_eq!(applied["applied"], true);
    assert_eq!(
        strings(&applied["sharing"]),
        ["shifts/night/runtime/evidence/pier.png"]
    );
    let after = ns(&project, &home, &["share"]);
    assert_eq!(after["solo"], false);
    assert_eq!(category(&after, "evidence")["choice"], "shared");
    let room = ns(&project, &home, &["room", "--init-git"]);
    assert_eq!(room["history"], true);
}

#[test]
fn a_room_layout_moves_only_personal_keys_the_project_does_not_share() {
    let s = Scratch::new("layout");
    let (project, home) = (s.0.join("p"), s.0.join("home"));
    fs::create_dir_all(&home).unwrap();
    records(&project);
    git(&project, &["init", "-q"]);
    let room = PathBuf::from(
        ns(&project, &home, &["room"])["path"]
            .as_str()
            .unwrap()
            .to_owned(),
    );
    write(
        &room.join("layout.json"),
        "{\"drafting-table\": \"drafts/table.md\", \"plans\": \"plans\", \"receipts\": \"r\"}\n",
    );
    let shown = ns(&project, &home, &["room"]);
    let why = |key: &str| {
        shown["overrides"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["key"] == key)
            .unwrap()["refused"]
            .clone()
    };
    assert_eq!(why("drafting-table"), Value::Null, "{shown}");
    assert_eq!(why("plans"), "the project shares it");
    assert!(
        why("receipts").is_string(),
        "a run's records are not the person's own"
    );
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .args(["path", "--project"])
        .arg(&project)
        .arg("drafting-table")
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"));
    let (out, _, code) = crate::support::execute(command, None);
    assert_eq!(code, 0);
    assert_eq!(
        PathBuf::from(out.trim()),
        room.join("drafts/table.md"),
        "the resolver reads the room"
    );
}

/// Which repository a team shares its records through.
#[derive(Debug, Clone, Copy)]
enum Kept {
    /// The project's, beside the code.
    WithTheCode,
    /// One of their own, inside `.nightshift/`.
    Apart,
}

impl Kept {
    const BOTH: [Self; 2] = [Self::WithTheCode, Self::Apart];
}

/// One member of a team: a clone of the project, and the home of the person who works in it.
struct Member {
    kept: Kept,
    project: PathBuf,
    home: PathBuf,
}

/// Commits everything in `repository`.
fn commit(repository: &Path) {
    git(repository, &["add", "-A"]);
    git(repository, &["commit", "-q", "-m", "save"]);
}

/// Commits everything in `repository` and pushes it.
fn save(repository: &Path) {
    commit(repository);
    git(repository, &["push", "-q", "origin", "HEAD:main"]);
}

impl Member {
    /// The member `name` in a new clone of the project.
    fn join(s: &Scratch, kept: Kept, name: &str) -> Self {
        git(&s.0, &["clone", "-q", "code.git", name]);
        let member = Self {
            kept,
            project: s.0.join(name),
            home: s.0.join(format!("home-{name}")),
        };
        fs::create_dir_all(&member.home).expect("the home is made");
        let computer = format!("{name}-laptop");
        let mut named = ns_command(&member.project, &member.home);
        named.args(["person", "--name", name, "--computer", &computer]);
        let (out, err, code) = execute(named, None);
        assert_eq!(code, 0, "{out}{err}");
        if matches!(kept, Kept::Apart) {
            let state = format!("{name}/.nightshift");
            git(&s.0, &["clone", "-q", "records.git", &state]);
        }
        member
    }

    fn state(&self) -> PathBuf {
        self.project.join(".nightshift")
    }

    /// The repository that holds the records.
    fn repository(&self) -> PathBuf {
        match self.kept {
            Kept::WithTheCode => self.project.clone(),
            Kept::Apart => self.state(),
        }
    }

    fn write(&self, rel: &str, text: &str) {
        write(&self.state().join(rel), text);
    }

    fn read(&self, rel: &str) -> String {
        crate::support::read_record(self.state().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
    }

    /// What `ns <args>` says, and its exit code.
    fn says(&self, args: &[&str]) -> (String, i32) {
        let (out, err, code) = ns_raw(&self.project, &self.home, args);
        (format!("{out}{err}"), code)
    }

    /// Starts what `which` names, in the conversation already open.
    fn start(&self, which: [&str; 2]) -> (String, i32) {
        self.says(&["start-shift", which[0], which[1], "--host", "claude"])
    }

    /// The hook `name` of [`CONVERSATION`], which works the member's shift, after it ran `command`.
    fn hook(&self, name: &str, command: &str) {
        let payload = serde_json::json!({
            "session_id": CONVERSATION, "hook_event_name": "PostToolUse", "tool_name": "Bash",
            "tool_input": { "command": command }, "cwd": self.project,
            "tool_use_id": format!("call-{}", command.len()),
            "tool_response": {
                "stdout": format!("in {}\n", self.home.display()), "stderr": "", "interrupted": false
            }
        })
        .to_string();
        let mut ns = ns_command(&self.project, &self.home);
        ns.args(["hook", "claude", name])
            .env("CLAUDE_PROJECT_DIR", &self.project)
            .env("NIGHTSHIFT_WATCH", "0");
        let (out, err, code) = execute(ns, Some(payload.as_bytes()));
        assert_eq!(code, 0, "{out}{err}");
    }

    fn said_in(&self, file: &str) -> String {
        crate::support::read_record(self.repository().join(file)).unwrap_or_default()
    }

    /// The files others have of this clone, or get with its next push, that hold one of `words`.
    fn holding(&self, words: &[&str]) -> Vec<String> {
        let shared = [
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ];
        git(&self.repository(), &shared)
            .split('\0')
            .filter(|file| {
                let text = self.said_in(file);
                words.iter().any(|w| file.contains(w) || text.contains(w))
            })
            .map(str::to_owned)
            .collect()
    }

    /// The instructions others changed since this member's last start.
    fn changed(&self) -> Vec<String> {
        let state = ns(&self.project, &self.home, &["share"]);
        let list = state["pulled"].as_array().expect("a list");
        list.iter()
            .map(|p| format!(".nightshift/{}", p["path"].as_str().expect("a path")))
            .collect()
    }

    fn pull(&self) {
        git(
            &self.repository(),
            &["pull", "-q", "--no-rebase", "origin", "main"],
        );
    }

    fn shifts(&self) -> Vec<String> {
        nightshift_application::shift::shifts::names(
            &Site::open(&self.project, None).expect("the site opens"),
        )
    }
}

/// Two members of a team that shares its records through the repository `kept` names: the plan
/// `harbor` that `a` wrote waits, and `b` has it from a clone.
fn team(s: &Scratch, kept: Kept) -> [Member; 2] {
    git(&s.0, &["init", "-q", "--bare", "code.git"]);
    git(&s.0, &["init", "-q", "--bare", "records.git"]);
    let a = Member::join(s, kept, "a");
    write(&a.project.join("README.md"), "# Harbor\n");
    let shipped = crate::support::read_record(
        plugin_root().join("skills/nightshift/references/templates/gitignore.txt"),
    );
    a.write(".gitignore", &shipped.expect("the shipped ignore file"));
    a.write("state-version", "5\n");
    a.write("rules.json", RULES);
    a.write("plans/harbor/contract.md", PLAN);
    if matches!(kept, Kept::Apart) {
        write(&a.project.join(".gitignore"), ".nightshift/\n");
        save(&a.project);
    }
    save(&a.repository());
    let b = Member::join(s, kept, "b");
    [a, b]
}

/// The line of a start's words that names what others changed.
fn pulled(said: &str) -> Option<&str> {
    said.lines().find(|line| line.starts_with("ok pulled "))
}

#[test]
fn a_start_names_the_rules_and_the_plan_others_changed_once_and_goes_on() {
    for kept in Kept::BOTH {
        let s = Scratch::new(&format!("pulled-{kept:?}"));
        let [a, b] = team(&s, kept);
        assert_eq!(
            a.changed(),
            Vec::<String>::new(),
            "{kept:?}: a wrote it all"
        );
        b.write("plans/light/contract.md", &PLAN.replace("Harbor", "Light"));
        let (said, code) = b.start(["--plan", "light"]);
        assert_eq!(code, 0, "{kept:?}: {said}");
        let line = pulled(&said).unwrap_or_else(|| panic!("{kept:?}: {said}"));
        assert!(line.contains("rules.json"), "{kept:?}: {line}");
        assert!(!line.contains("harbor"), "{kept:?} another plan: {line}");

        // What a teammate changes after that start is told by the next one, and by no later one.
        a.write("rules.json", &format!("{RULES}\n"));
        let longer = PLAN.replace("Pier", "Long pier");
        a.write("plans/harbor/contract.md", &longer);
        save(&a.repository());
        commit(&b.repository());
        b.pull();
        let (said, code) = b.start(["--plan", "harbor"]);
        assert_eq!(code, 0, "{kept:?}: {said}");
        let told: Vec<&str> = said
            .lines()
            .filter(|l| l.starts_with("ok pulled "))
            .collect();
        assert_eq!(told.len(), 1, "{kept:?}: {said}");
        for path in ["plans/harbor/contract.md", "rules.json"] {
            assert!(told[0].contains(path), "{kept:?} names {path}: {said}");
        }
        let shift = b.shifts().into_iter().find(|n| n.starts_with("harbor"));
        let (said, code) = b.start(["--shift", &shift.expect("it started")]);
        assert_eq!(code, 0, "{kept:?}: {said}");
        assert_eq!(pulled(&said), None, "{kept:?}: {said}");
        assert_eq!(b.changed(), Vec::<String>::new(), "{kept:?}");

        // What a person writes over it themselves is no news to them.
        b.write("rules.json", &format!("{RULES}\n\n"));
        assert_eq!(b.changed(), Vec::<String>::new(), "{kept:?}");
    }
}

/// A plan of nine items called `name`.
fn nine(name: &str) -> String {
    let items = (1..=9).fold(String::new(), |list, n| {
        list + &format!("- [ ] **{n}. Part {n}.** <!-- id: pa{n}{n} -->\n")
    });
    format!("# Punch List — {name}\n\n## Shift contract\n\nBuild it.\n\n## Items\n\n{items}")
}

/// The rules of a team whose shifts work in a worktree of their own.
fn in_worktrees() -> String {
    let mut rules: Value = serde_json::from_str(RULES).expect("the template");
    rules["shift"]["isolation"] = "worktree".into();
    rules.to_string()
}

impl Member {
    /// This member's conversation is on the shift `shift`, armed.
    fn arm(&self, shift: &str) {
        self.write(&format!("shifts/{shift}/runtime/.shift-armed"), "");
        self.write(
            &format!("shifts/{shift}/runtime/.shift-session"),
            &format!("{CONVERSATION}\n\n\n\nclaude\n"),
        );
        self.hook("pulse", "true");
    }

    /// Ticks the items `which` of `shift`, each with its receipt, as its session does.
    fn finish(&self, shift: &str, which: std::ops::RangeInclusive<usize>) {
        let list = format!("shifts/{shift}/contract.md");
        for n in which {
            self.write(
                &format!("shifts/{shift}/receipts/0{n}-part-{n}-pa{n}{n}.md"),
                &format!("# {n}. Part {n}.\n\nDone.\n"),
            );
            let open = format!("- [ ] **{n}.");
            let done = format!("- [x] **{n}.");
            self.write(&list, &self.read(&list).replace(&open, &done));
            self.hook("pulse", "true");
        }
    }

    /// Where this member works `shift`, and on which branch.
    fn worktree(&self, shift: &str) -> (PathBuf, String) {
        let site = Site::open(&self.project, Some(shift.to_owned())).expect("the site opens");
        let own =
            nightshift_application::checkout::checkouts::recorded(&site).expect("the record reads");
        let w = &own.first().expect("the shift has a worktree").worktree;
        (w.path.clone(), w.branch.clone())
    }
}

#[test]
fn a_shift_a_teammate_began_goes_on_from_its_records_and_its_pushed_code() {
    for kept in Kept::BOTH {
        let s = Scratch::new(&format!("goes-on-{kept:?}"));
        let [a, b] = team(&s, kept);
        a.write("rules.json", &in_worktrees());
        a.write("plans/harbor/contract.md", &nine("Harbor"));
        save(&a.repository());
        let (said, code) = a.start(["--plan", "harbor"]);
        assert_eq!(code, 0, "{kept:?}: {said}");
        let shift = a.shifts().remove(0);
        let own = |rel: &str| format!("shifts/{shift}/{rel}");

        // Four items done, the fifth half done, five decisions, and the code on its branch.
        a.arm(&shift);
        a.finish(&shift, 1..=4);
        a.write(
            &own("receipts/05-part-5-pa55.md"),
            "# 5. Part 5.\n\nThe posts stand; the deck is left.\n",
        );
        let lot = a.read(&own("inbox/parking-lot.md"));
        let bullets = (1..=5).fold(String::new(), |list, n| {
            list + &format!("- Colour {n} · Medium · blue · nobody said\n")
        });
        a.write(&own("inbox/parking-lot.md"), &format!("{lot}\n{bullets}"));
        a.says(&["pages"]);
        let (work, branch) = a.worktree(&shift);
        write(&work.join("pier.txt"), "four posts\n");
        git(&work, &["add", "-A"]);
        git(&work, &["commit", "-q", "-m", "Set the posts"]);
        git(&work, &["push", "-q", "origin", &branch]);
        save(&a.repository());
        b.pull();

        // A look at it changes no file others get.
        for look in [&["pages"][..], &["status"], &["doctor"]] {
            b.says(look);
        }
        let changed = git(&b.repository(), &["diff"]);
        assert_eq!(changed, "", "{kept:?}");

        // Start with no name goes on with the only shift that has open work, and so does its name.
        let (said, code) = b.says(&["start-preflight", "--host", "claude"]);
        assert_eq!(code, 0, "{kept:?}: {said}");
        assert!(
            said.contains(&format!("ok shift {shift}")),
            "{kept:?}: {said}"
        );
        let (said, code) = b.start(["--shift", &shift]);
        assert_eq!(code, 0, "{kept:?}: {said}");
        assert!(!said.contains("warn worktree"), "{kept:?}: {said}");
        let goes_on = "ok record b (b-laptop) goes on with this shift after a (a-laptop)";
        assert!(said.contains(goes_on), "{kept:?}: {said}");
        let (there, on) = b.worktree(&shift);
        assert_eq!(on, branch, "{kept:?}");
        assert!(
            there.starts_with(&b.project),
            "{kept:?}: {}",
            there.display()
        );
        assert_eq!(
            crate::support::read_record(there.join("pier.txt")).expect("the code came"),
            "four posts\n"
        );
        let (next, _) = b.says(&["punch-list", "next"]);
        assert!(next.contains("**5. Part 5.**"), "{kept:?}: {next}");

        // The records name both, and a second start adds nothing.
        let record = b.read(&own("plan-record.md"));
        for line in ["- started · a · ", "- continued · b · "] {
            assert_eq!(record.matches(line).count(), 1, "{kept:?}: {record}");
        }
        b.start(["--shift", &shift]);
        assert_eq!(b.read(&own("plan-record.md")), record, "{kept:?}");
        b.arm(&shift);
        b.finish(&shift, 5..=9);
        for (n, who, other) in [(1, "a (a-laptop)", "b ("), (9, "b (b-laptop)", "a (")] {
            let receipt = b.read(&own(&format!("receipts/0{n}-part-{n}-pa{n}{n}.md")));
            let by = receipt.split("**Worked by**").nth(1).unwrap_or_default();
            assert!(by.contains(who), "{kept:?} item {n}: {receipt}");
            assert!(!by.contains(other), "{kept:?} item {n}: {receipt}");
        }

        // Stop, Reset and Archive work it as if it had begun here, its five decisions with it.
        let project = b.project.to_string_lossy().into_owned();
        for verb in ["stop-shift", "reset-shift"] {
            let (said, code) = b.says(&[verb, "--project", &project, "--shift", &shift]);
            assert_eq!(code, 0, "{kept:?} {verb}: {said}");
        }
        b.arm(&shift);
        b.says(&["stop-shift", "--shift", &shift]);
        b.hook("clock-out-gate", "true");
        let (said, code) = b.says(&["archive-receipts", "--shift", &shift]);
        assert_eq!(code, 0, "{kept:?}: {said}");
        assert!(b.shifts().is_empty(), "{kept:?}: {said}");
        let open = fs::read_dir(b.state().join("inbox/decisions")).expect("they moved");
        let moved = open
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().starts_with("colour-"))
            .count();
        assert_eq!(moved, 5, "{kept:?}: {said}");
    }
}

#[test]
fn with_two_shifts_of_a_teammate_start_asks_which_and_going_back_takes_the_new_commits() {
    for kept in Kept::BOTH {
        let s = Scratch::new(&format!("two-{kept:?}"));
        let [a, b] = team(&s, kept);
        a.write("rules.json", &in_worktrees());
        a.write("plans/light/contract.md", &PLAN.replace("Harbor", "Light"));
        save(&a.repository());
        for plan in ["harbor", "light"] {
            let (said, code) = a.start(["--plan", plan]);
            assert_eq!(code, 0, "{kept:?}: {said}");
        }
        save(&a.repository());
        b.pull();
        let (said, code) = b.says(&["start-preflight", "--host", "claude"]);
        assert_ne!(code, 0, "{kept:?}: {said}");
        assert!(said.contains("refuse shift-selection"), "{kept:?}: {said}");
        for shift in b.shifts() {
            assert!(said.contains(&shift), "{kept:?}: {said}");
        }

        // Its branch was never pushed: the start says so and goes on.
        let shift = b.shifts().into_iter().find(|n| n.starts_with("harbor"));
        let shift = shift.expect("the shift of harbor");
        let (said, code) = b.start(["--shift", &shift]);
        assert_eq!(code, 0, "{kept:?}: {said}");
        assert!(
            said.contains("warn worktree the branch "),
            "{kept:?}: {said}"
        );
        let (there, branch) = b.worktree(&shift);
        write(&there.join("deck.txt"), "planks\n");
        git(&there, &["add", "-A"]);
        git(&there, &["commit", "-q", "-m", "Lay the deck"]);
        git(&there, &["push", "-q", "origin", &branch]);
        save(&b.repository());

        // Whoever began it takes it back with what was committed meanwhile.
        a.pull();
        let (said, code) = a.start(["--shift", &shift]);
        assert_eq!(code, 0, "{kept:?}: {said}");
        let (back, _) = a.worktree(&shift);
        assert!(back.join("deck.txt").is_file(), "{kept:?}: {said}");
        let record = a.read(&format!("shifts/{shift}/plan-record.md"));
        let last = record.lines().last().unwrap_or_default();
        assert!(last.starts_with("- continued · a · "), "{kept:?}: {record}");
    }
}

#[test]
fn a_finished_shift_of_a_teammates_does_not_keep_others_from_starting_theirs() {
    for kept in Kept::BOTH {
        let s = Scratch::new(&format!("over-{kept:?}"));
        let [a, b] = team(&s, kept);
        let (said, code) = a.start(["--plan", "harbor"]);
        assert_eq!(code, 0, "{kept:?}: {said}");
        let list = format!("shifts/{}/contract.md", a.shifts().remove(0));
        a.write(&list, &a.read(&list).replace("- [ ]", "- [x]"));
        save(&a.repository());
        b.pull();

        b.write("plans/light/contract.md", &PLAN.replace("Harbor", "Light"));
        let (said, code) = b.says(&["start-preflight", "--host", "claude"]);
        assert_eq!(code, 0, "{kept:?}: {said}");
        assert!(said.contains("plans=1"), "{kept:?}: {said}");

        // Once it is filed, only what this clone kept to itself of it is left, which is no shift.
        let theirs = list.trim_end_matches("/contract.md");
        b.write(&format!("{theirs}/runtime/last-rules.json"), "{}\n");
        fs::remove_dir_all(a.state().join(theirs)).expect("it goes");
        save(&a.repository());
        b.pull();
        for look in ["status", "pages", "scaffold"] {
            b.says(&[look]);
            let here = b.state().join(theirs);
            for page in ["contract.md", "README.md", "receipts/README.md"] {
                assert!(!here.join(page).exists(), "{kept:?} {look} wrote {page}");
            }
        }
    }
}

/// A drawn page lists what both people wrote once, and nobody has a conflict to settle or a changed
/// file they never touched.
#[test]
fn pages_drawn_in_two_clones_merge_by_themselves_and_are_drawn_right_again() {
    for kept in Kept::BOTH {
        let s = Scratch::new(&format!("drawn-{kept:?}"));
        let [a, b] = team(&s, kept);
        let choices = ["plans=shared", "decisions=shared", "receipts=shared"];
        let set = choices.iter().flat_map(|c| ["--set", c]);
        let share: Vec<&str> = ["share", "--apply"].into_iter().chain(set).collect();
        ns(&a.project, &a.home, &share);
        a.says(&["pages"]);
        save(&a.repository());
        b.pull();
        // Reading what waits here, a plan of a teammate's among it, changes no file others get.
        a.write("plans/quay/contract.md", &PLAN.replace("harbor", "quay"));
        save(&a.repository());
        b.pull();
        b.says(&["start-preflight", "--host", "claude"]);
        let changed = git(&b.repository(), &["status", "--porcelain"]);
        assert_eq!(changed, "", "{kept:?}");

        for (member, title) in [(&a, "Paint the pier"), (&b, "Count the boats")] {
            let new = ["draft", "new", "--title", title, "--text", "By summer."];
            let (out, code) = member.says(&new);
            assert_eq!(code, 0, "{out}");
            git(&member.repository(), &["add", "-A"]);
            git(&member.repository(), &["commit", "-q", "-m", title]);
        }
        git(&a.repository(), &["push", "-q", "origin", "HEAD:main"]);
        b.pull();
        // The new draft is a teammate's word; the page that lists it is not.
        let page = format!(".nightshift/{}", "staging/drafting-table.md");
        let changed = b.changed();
        assert!(
            changed.iter().any(|c| c.contains("/drafts/")),
            "{kept:?}: {changed:?}"
        );
        assert!(!changed.contains(&page), "{kept:?}: {changed:?}");
        let (out, code) = b.says(&["pages"]);
        assert_eq!(code, 0, "{out}");
        let table = b.read("staging/drafting-table.md");
        for title in ["Paint the pier", "Count the boats"] {
            assert_eq!(table.matches(title).count(), 1, "{kept:?}: {table}");
        }
        assert!(!table.contains("<<<<<<<"), "{table}");

        // What somebody types in the page itself is their word again.
        // Drawing the page again may only have put the two in order, which is a change to save, or none.
        git(&b.repository(), &["add", "-A"]);
        let kept_page = ["commit", "-q", "--allow-empty", "-m", "draw the pages"];
        git(&b.repository(), &kept_page);
        git(&b.repository(), &["push", "-q", "origin", "HEAD:main"]);
        a.pull();
        let page = "staging/drafting-table.md";
        a.write(page, &format!("{}\nPaint it red.\n", a.read(page)));
        save(&a.repository());
        b.pull();
        let named = format!(".nightshift/{page}");
        assert!(b.changed().contains(&named), "{kept:?}");
    }
}

#[test]
fn a_shared_shift_has_a_code_of_its_own_and_names_nobodys_folder() {
    for kept in Kept::BOTH {
        let s = Scratch::new(&format!("named-{kept:?}"));
        let [a, _b] = team(&s, kept);
        let (said, code) = a.says(&["plan-new", "--name", "Lighthouse"]);
        assert_eq!(code, 0, "{kept:?}: {said}");
        let (said, code) = a.start(["--plan", "harbor"]);
        assert_eq!(code, 0, "{kept:?}: {said}");

        let shift = a.shifts().remove(0);
        let own = shift.strip_prefix("harbor-").unwrap_or_default();
        assert!(
            own.len() == 6 && own.bytes().all(|b| b.is_ascii_hexdigit()),
            "{kept:?}: {shift}"
        );
        let list = format!("shifts/{shift}/contract.md");
        assert!(
            a.read(&list)
                .contains(&format!("./.nightshift/shifts/{shift}/receipts")),
            "{kept:?}: {}",
            a.read(&list)
        );
        let folder = a.project.to_string_lossy();
        for written in [list.as_str(), "plans/lighthouse/contract.md"] {
            assert!(
                !a.read(written).contains(&*folder),
                "{kept:?}: {written} names {folder}"
            );
        }
    }
}

#[test]
fn doctor_names_a_private_file_git_tracks_with_the_command_that_stops_it() {
    for kept in Kept::BOTH {
        let s = Scratch::new(&format!("tracked-{kept:?}"));
        let [a, _b] = team(&s, kept);
        a.write("runtime/note", "private\n");
        git(&a.state(), &["add", "-f", "runtime/note"]);
        let named = "Git tracks .nightshift/runtime/note,";
        let command = format!(
            "git -C \"{}\" rm --cached --quiet -- \"runtime/note\"",
            spelled(&a.state().to_string_lossy())
        );
        let (said, _) = a.says(&["doctor"]);
        assert!(
            said.contains(named) && said.contains(&command),
            "{kept:?}: {said}"
        );

        git(
            &a.state(),
            &["rm", "--cached", "--quiet", "--", "runtime/note"],
        );
        assert_eq!(a.read("runtime/note"), "private\n", "{kept:?}");
        let (said, _) = a.says(&["doctor"]);
        assert!(!said.contains(named), "{kept:?}: {said}");
    }
}

/// A repository with one commit whose records `ns setup-project` made, and its person's home.
fn set_up(s: &Scratch, ignored: &str) -> (PathBuf, PathBuf) {
    let (project, home) = (s.0.join("p"), s.0.join("home"));
    fs::create_dir_all(&home).expect("the home folder is made");
    write(&project.join(".gitignore"), ignored);
    git(&project, &["init", "-q", "-b", "main"]);
    git(&project, &["add", "-A"]);
    git(&project, &["commit", "-q", "-m", "start"]);
    let (out, err, code) = ns_raw(&project, &home, &["setup-project"]);
    assert_eq!(code, 0, "{out}{err}");
    write(&project.join(".nightshift/runtime/note"), "private\n");
    (project, home)
}

#[test]
fn a_records_folder_the_work_target_makes_is_kept_out_of_git_too() {
    let s = Scratch::new("target-first");
    let (project, home) = (s.0.join("my app"), s.0.join("home"));
    fs::create_dir_all(&home).expect("the home folder is made");
    fs::create_dir_all(&project).expect("the project is made");
    git(&project, &["init", "-q", "-b", "main"]);
    // As the Setup skill runs them: the target is recorded before any file is written.
    let path = project.display().to_string();
    for step in [&["work-target", "--path", &path][..], &["scaffold"]] {
        let (out, err, code) = ns_raw(&project, &home, step);
        assert_eq!(code, 0, "{out}{err}");
    }
    assert_eq!(seen_by_git(&project), Vec::<String>::new());
}

/// The records Git would add to `project` now.
fn seen_by_git(project: &Path) -> Vec<String> {
    git(project, &["ls-files", "--others", "--exclude-standard"])
        .lines()
        .map(|file| {
            file.strip_prefix(".nightshift/")
                .unwrap_or_else(|| panic!("{file} is no record"))
                .to_owned()
        })
        .collect()
}

#[test]
fn a_new_projects_records_reach_git_only_as_far_as_the_person_shares_them() {
    let s = Scratch::new("new");
    let (project, home) = set_up(&s, "dist/\n");
    assert_eq!(git(&project, &["status", "--porcelain", "-uall"]), "");
    let state = ns(&project, &home, &["share"]);
    assert_eq!(category(&state, "rules")["choice"], "personal");

    let preview = ns(&project, &home, &["share", "--set", "rules=shared"]);
    let sharing = strings(&preview["sharing"]);
    assert!(sharing.contains(&"rules.json".to_owned()), "{preview}");
    assert!(
        seen_by_git(&project).is_empty(),
        "a preview changes nothing"
    );

    let set = ["share", "--set", "rules=shared", "--apply"];
    ns(&project, &home, &set);
    assert_eq!(
        seen_by_git(&project),
        [
            ".gitattributes",
            ".gitignore",
            "rules.json",
            "state-version"
        ]
    );
    let state = ns(&project, &home, &["share"]);
    assert_eq!(category(&state, "rules")["choice"], "shared");
    assert_eq!(category(&state, "plans")["choice"], "personal");
}

#[test]
fn a_first_choice_shares_a_shifts_records_and_none_of_its_private_files() {
    let s = Scratch::new("first");
    let (project, home) = set_up(&s, "dist/\n");
    let shared = [
        "archive/2026-11-02/receipts/01-pier-aa11.md",
        "shifts/night/inbox/snag-log.md",
        "shifts/night/contract.md",
        "shifts/night/receipts/01-pier-aa11.md",
    ];
    let private = [
        "archive/2026-11-02/receipts/01-pier-aa11/log.txt",
        "archive/2026-11-02/runtime/watch-log",
        "archive/history-index.md",
        "archive/history/summary.md",
        "shifts/night/inbox/messages.md",
        "shifts/night/receipts/01-pier-aa11/log.txt",
        "shifts/night/runtime/watch-log",
    ];
    for file in shared.iter().chain(&private) {
        write(&project.join(".nightshift").join(file), "text\n");
    }
    let mut set = vec!["share", "--apply"];
    for choice in ["plans=shared", "receipts=shared"] {
        set.extend(["--set", choice]);
    }
    ns(&project, &home, &set);
    let seen = seen_by_git(&project);
    for file in shared {
        assert!(seen.contains(&file.to_owned()), "{file}: {seen:?}");
    }
    for file in private {
        assert!(!seen.contains(&file.to_owned()), "{file}: {seen:?}");
    }
}

#[test]
fn private_files_git_sees_are_named_and_the_first_choice_closes_them() {
    // As earlier versions left the records: with no ignore rules, or with the person's own alone.
    for own in ["", "*.bak\n"] {
        let s = Scratch::new(&format!("open-{}", own.len()));
        let (project, home) = set_up(&s, "dist/\n");
        fs::remove_file(project.join(".git/info/exclude")).expect("the rule goes");
        let rules = project.join(".nightshift/.gitignore");
        if !own.is_empty() {
            write(&rules, own);
        }
        let private = "runtime/note".to_owned();
        assert!(seen_by_git(&project).contains(&private));
        let warning = "Git sees the private files of this computer in .nightshift/";
        let (said, _, _) = ns_raw(&project, &home, &["doctor"]);
        assert!(said.contains(warning), "{own:?}: {said}");

        let set = ["share", "--set", "evidence=personal", "--apply"];
        ns(&project, &home, &set);
        let seen = seen_by_git(&project);
        assert!(!seen.contains(&private), "{own:?}: {seen:?}");
        assert!(
            seen.contains(&"rules.json".to_owned()),
            "what nobody asked to change stays as it was: {own:?}: {seen:?}"
        );
        let kept = crate::support::read_record(&rules).expect("the records' ignore rules");
        assert!(kept.contains(own), "{own:?}: {kept}");
        let (said, _, _) = ns_raw(&project, &home, &["doctor"]);
        assert!(!said.contains(warning), "{own:?}: {said}");
    }
}

#[test]
fn a_line_of_the_persons_that_leaves_the_records_out_is_named_and_kept() {
    let s = Scratch::new("own-line");
    let own = "dist/\n.nightshift/\n";
    let (project, home) = set_up(&s, own);
    let set = ["share", "--set", "rules=shared", "--apply"];
    let applied = ns(&project, &home, &set);
    assert_eq!(applied["leftOutBy"]["file"], ".gitignore");
    assert_eq!(applied["leftOutBy"]["line"], ".nightshift/");
    let file = project.join(".gitignore");
    assert_eq!(
        crate::support::read_record(&file).expect("the person's file"),
        own
    );
    assert_eq!(seen_by_git(&project), Vec::<String>::new());

    // A later line that lets the records in again leaves nothing out.
    write(&file, "dist/\n.nightshift/\n!.nightshift/\n");
    let applied = ns(&project, &home, &set);
    assert!(applied["leftOutBy"].is_null(), "{applied}");

    // Without that line the choice made earlier holds, and Git sees no more than it.
    write(&file, "dist/\n");
    let seen = git(&project, &["status", "--porcelain", "-uall"]);
    assert!(seen.contains("/rules.json"), "{seen}");
    assert!(!seen.contains("/runtime/"), "{seen}");
}

#[test]
fn setup_goes_on_where_gits_folder_takes_no_rule_and_says_what_to_add() {
    let s = Scratch::new("no-rule");
    let (project, home) = (s.0.join("p"), s.0.join("home"));
    fs::create_dir_all(&home).expect("the home folder is made");
    fs::create_dir_all(&project).expect("the project is made");
    git(&project, &["init", "-q", "-b", "main"]);
    // A file where Git keeps the folder of its rules, so none can be written.
    let rules = project.join(".git/info");
    if rules.is_dir() {
        fs::remove_dir_all(&rules).expect("the rules go");
    }
    write(&rules, "not a folder\n");
    let (out, err, code) = ns_raw(&project, &home, &["setup-project"]);
    assert_eq!(code, 0, "{out}{err}");
    let warned = out.lines().find(|line| line.starts_with("warn "));
    assert!(
        warned.is_some_and(|line| line.contains("a line .nightshift/ in")),
        "{out}"
    );
}

#[test]
fn share_names_the_repository_that_holds_the_records_and_changes_what_it_shares() {
    for kept in Kept::BOTH {
        let s = Scratch::new(&format!("holds-{kept:?}"));
        let [a, _b] = team(&s, kept);
        let shot = "shifts/night/runtime/evidence/pier.png";
        a.write(shot, "png\n");
        let state = ns(&a.project, &a.home, &["share"]);
        assert_eq!(
            state["repository"],
            spelled(&a.repository().to_string_lossy()),
            "{kept:?}"
        );
        assert_eq!(
            path_entry(&state, "plans/harbor/contract.md")["git"],
            "tracked",
            "{kept:?}"
        );
        assert_eq!(
            state["unfollowable"],
            Value::Array(Vec::new()),
            "{kept:?}: teammates have the project's own files"
        );

        let set = ["share", "--set", "evidence=shared", "--apply"];
        let applied = ns(&a.project, &a.home, &set);
        assert_eq!(applied["applied"], true, "{kept:?}: {applied}");
        let visible = git(&a.repository(), &["status", "--porcelain", "-uall"]);
        assert!(visible.contains(shot), "{kept:?}: {visible}");
        assert_eq!(staged(&a.repository()), "", "{kept:?}");
    }
}

#[test]
fn records_in_a_private_backup_are_shared_with_nobody() {
    let s = Scratch::new("backup");
    let [a, _b] = team(&s, Kept::Apart);
    git(&a.state(), &["remote", "remove", "origin"]);
    a.write("rules.json", &format!("{RULES}\n"));
    git(&a.state(), &["commit", "-q", "-am", "a rule of my own"]);

    let (said, code) = a.start(["--plan", "harbor"]);
    assert_eq!(code, 0, "nothing waits for a yes: {said}");
    assert_eq!(a.shifts(), ["harbor"], "a folder nobody else can meet");
    let list = a.read("shifts/harbor/contract.md");
    let folder = a.project.to_string_lossy();
    assert!(list.contains(&*folder), "{list}");

    git(&a.state(), &["add", "-A"]);
    git(&a.state(), &["commit", "-q", "-m", "the shift"]);
    let (said, code) = a.start(["--shift", "harbor"]);
    assert_eq!(code, 0, "its own shift goes on: {said}");
    let (said, code) = a.says(&["share", "--set", "evidence=shared", "--apply"]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("no remote"), "{said}");
}

#[test]
fn a_shift_worked_ended_and_filed_names_neither_the_home_folder_nor_a_conversation() {
    for kept in Kept::BOTH {
        // A name with a dot in it: a shown command leaves out one long enough to be a key.
        let s = Scratch::new(&format!("nameless.{kept:?}"));
        let [a, b] = team(&s, kept);
        let (said, code) = a.start(["--plan", "harbor"]);
        assert_eq!(code, 0, "{kept:?}: {said}");
        let shift = a.shifts().remove(0);
        let site = Site::open(&a.project, Some(shift.clone())).expect("the site opens");
        let own = |rel: &str| format!("shifts/{shift}/{rel}");
        let [home, project] = [&a.home, &a.project].map(|p| p.display().to_string());
        let notes = a.home.join("notes.md").display().to_string();
        let resume = format!("claude --resume {CONVERSATION}");
        let nameless = |when: &str| {
            let named: Vec<String> = a
                .holding(&[&home, &project, CONVERSATION])
                .iter()
                .map(|file| format!("{file}: {}", a.said_in(file)))
                .collect();
            assert!(named.is_empty(), "{kept:?} {when}: {named:#?}");
        };
        a.write(
            &own("rules.json"),
            r#"{"receipts":{"evidence":{"commands":"on"}}}"#,
        );
        a.write(&own("runtime/.shift-armed"), "");
        a.write(
            &own("runtime/.shift-session"),
            &format!("{CONVERSATION}\n\n\n\nclaude\n"),
        );
        a.hook("pulse", "true");
        a.hook("pulse", &format!("{resume} -p \"read {notes}\""));

        // What an agent writes by hand, and what the watchman tells the person.
        let receipt = nightshift_application::receipt::receipts::path(&site, "1. Pier.", None);
        write(
            &receipt,
            &format!(
                "# 1. Pier\n\nBuilt in {} from {notes}.\n",
                a.project.join("pier").display()
            ),
        );
        nightshift_application::shift::watch::park(
            &site,
            &format!("the shift was revived: {resume}"),
        );
        let list = own("contract.md");
        a.write(&list, &a.read(&list).replace("- [ ]", "- [x]"));
        a.hook("pulse", "true");
        nameless("at work");
        let text = crate::support::read_record(&receipt).expect("the receipt reads");
        assert!(
            text.replace('\\', "/")
                .contains("Built in pier from ~/notes.md."),
            "{kept:?}: {text}"
        );
        let ran = crate::support::read_record(receipt.with_extension("").join("commands.md"))
            .expect("the page of what ran reads");
        assert!(
            ran.contains(&format!("claude --resume {LABEL} -p")),
            "{kept:?}: {ran}"
        );
        let opener = format!("ns conversation {LABEL}");
        assert!(!a.holding(&[&opener]).is_empty(), "{kept:?}: the notice");

        let (said, code) = a.says(&["stop-shift", "--shift", &shift]);
        assert_eq!(code, 0, "{kept:?}: {said}");
        a.hook("clock-out-gate", "true");
        nameless("ended");
        let (said, code) = a.says(&["archive-receipts", "--shift", &shift]);
        assert_eq!(code, 0, "{kept:?}: {said}");
        assert!(a.shifts().is_empty(), "{kept:?}: {said}");
        nameless("filed");

        // The person who ran it opens the conversation from the notice; a teammate cannot.
        let (said, code) = a.says(&["conversation", LABEL]);
        assert_eq!(code, 0, "{kept:?}: {said}");
        assert_eq!(said.lines().next(), Some(resume.as_str()), "{kept:?}");
        save(&a.repository());
        b.pull();
        let (said, code) = b.says(&["conversation", LABEL]);
        assert_eq!(code, 1, "{kept:?}: {said}");
    }
}

#[test]
fn records_that_name_the_computer_are_listed_and_only_the_chosen_ones_are_cleaned() {
    let s = Scratch::new("naming");
    let [a, _b] = team(&s, Kept::WithTheCode);
    let home = a.home.display().to_string();
    let resume = format!("claude --resume {CONVERSATION}");
    let text = format!("# 1. Pier\n\nRead {home}/notes.md, then {resume}\n");
    let [first, second] =
        ["monday", "tuesday"].map(|shift| format!("shifts/{shift}/receipts/01-pier-aa11.md"));
    a.write(&first, &text);
    a.write(&second, &text);
    // The list ends with its one item, so the line is that item's.
    let plan = "plans/harbor/items/01-pier-aa11.md";
    a.write(
        "plans/harbor/contract.md",
        &format!("{PLAN}\nThe notes are in {home}/notes.md.\n"),
    );
    let mut rules: Value = serde_json::from_str(RULES).expect("the template");
    rules["watchAgent"] = format!("{home}/cli/agent").into();
    a.write("rules.json", &rules.to_string());

    // Each record with why it is not one to clean, when it is not.
    let listed = |state: &Value| -> Vec<(String, Value)> {
        let all = state["naming"].as_array().into_iter().flatten();
        all.map(|n| {
            let path = n["path"].as_str().unwrap_or_default();
            (path.to_owned(), n["fixed"].clone())
        })
        .collect()
    };
    let settings = ("rules.json".to_owned(), Value::from("settings"));
    let state = ns(&a.project, &a.home, &["share"]);
    assert_eq!(
        listed(&state),
        [
            (plan.to_owned(), Value::Null),
            settings.clone(),
            (first.clone(), Value::Null),
            (second.clone(), Value::Null),
        ],
        "{state}"
    );
    assert!(
        state["secrets"]
            .as_array()
            .into_iter()
            .flatten()
            .all(|one| one["path"] != first),
        "{state}"
    );

    let preview = ns(&a.project, &a.home, &["share", "--clean", &first]);
    assert_eq!(preview["applied"], false, "{preview}");
    assert_eq!(a.read(&first), text, "a preview changes nothing");
    let applied = ns(
        &a.project,
        &a.home,
        &["share", "--clean", &first, plan, "--apply"],
    );
    assert_eq!(applied["applied"], true, "{applied}");
    assert_eq!(
        a.read(&first),
        format!("# 1. Pier\n\nRead ~/notes.md, then ns conversation {LABEL}\n")
    );
    assert_eq!(a.read(&second), text, "nobody chose it");
    let (said, code) = a.says(&["share", "--clean", "rules.json", "--apply"]);
    assert_eq!(code, 1, "{said}");
    assert_eq!(a.read("rules.json"), rules.to_string(), "{said}");

    let state = ns(&a.project, &a.home, &["share"]);
    assert_eq!(
        listed(&state),
        [settings, (second, Value::Null)],
        "what is left: {state}"
    );
    assert_eq!(
        state["pulled"],
        Value::Array(Vec::new()),
        "the plan the person accepted stays accepted: {state}"
    );
    let (said, code) = a.says(&["conversation", LABEL]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(said.lines().next(), Some(resume.as_str()));
}

fn made_up_key() -> String {
    format!("{}{}", "sk-", "abcdefghijklmnopqrstuv")
}

fn seemed<'a>(state: &'a Value, path: &str) -> Option<&'a Value> {
    state["secrets"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|one| one["path"] == path)
}

fn finds_of(record: &Value) -> Vec<(String, u64)> {
    record["finds"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|one| {
            (
                one["kind"].as_str().unwrap_or_default().to_owned(),
                one["line"].as_u64().unwrap_or_default(),
            )
        })
        .collect()
}

#[test]
fn records_that_seem_to_hold_a_secret_are_listed_and_only_the_chosen_ones_are_cleaned() {
    let s = Scratch::new("secrets-list");
    let [a, _b] = team(&s, Kept::WithTheCode);
    let key = made_up_key();
    let made_up = "not-a-real-password";
    let text = format!("# Older\n\npassword={made_up}\nkey {key}\nThe rest stays.\n");
    let [first, second] =
        ["monday", "tuesday"].map(|shift| format!("shifts/{shift}/receipts/01-pier-aa11.md"));
    a.write(&first, &text);
    a.write(&second, &text);

    let state = ns(&a.project, &a.home, &["share"]);
    let listed = seemed(&state, &first).unwrap_or_else(|| panic!("listed: {state}"));
    assert_eq!(
        finds_of(listed),
        [("password".to_owned(), 3), ("key".to_owned(), 4)],
        "{listed}"
    );
    assert_eq!(listed["fixed"], Value::Null, "{listed}");
    let dumped = state.to_string();
    assert!(!dumped.contains(made_up), "{dumped}");
    assert!(!dumped.contains(&key), "{dumped}");
    let (said, code) = a.says(&["share"]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("secrets"), "{said}");
    assert!(said.contains("password"), "{said}");
    assert!(said.contains("line 3"), "{said}");
    assert!(!said.contains(made_up), "{said}");
    assert!(!said.contains(&key), "{said}");
    assert_eq!(a.read(&first), text, "listing changes nothing");

    let preview = ns(&a.project, &a.home, &["share", "--clean", &first]);
    assert_eq!(preview["applied"], false, "{preview}");
    assert_eq!(a.read(&first), text, "a preview changes nothing");
    let applied = ns(
        &a.project,
        &a.home,
        &["share", "--clean", &first, "--apply"],
    );
    assert_eq!(applied["applied"], true, "{applied}");
    let next = a.read(&first);
    assert!(!next.contains(made_up), "{next}");
    assert!(!next.contains(&key), "{next}");
    assert!(next.contains("# Older"), "{next}");
    assert!(next.contains("The rest stays."), "{next}");
    assert!(next.contains("password="), "{next}");
    assert_eq!(a.read(&second), text, "nobody chose it");

    let preview = ns(&a.project, &a.home, &["share", "--set", "evidence=shared"]);
    assert!(
        seemed(&preview, &second).is_some(),
        "a --set preview lists what would be shared: {preview}"
    );
}

#[test]
fn settings_signed_lines_and_raw_data_that_seem_to_hold_a_secret_are_listed_and_not_written() {
    let s = Scratch::new("secrets-fixed");
    let [a, _b] = team(&s, Kept::WithTheCode);
    let key = made_up_key();
    let made_up = "not-a-real-password";
    let mut rules: Value = serde_json::from_str(RULES).expect("the template");
    rules["watchAgent"] = format!("password={made_up}").into();
    a.write("rules.json", &rules.to_string());
    let signed = "shifts/monday/receipts/events.jsonl";
    let signed_text = format!("{{\"signature\":\"x\",\"note\":\"password={made_up}\"}}\n");
    a.write(signed, &signed_text);
    let raw = "shifts/monday/runtime/note.txt";
    let raw_text = format!("password={made_up}\n{key}\n");
    a.write(raw, &raw_text);
    let ignore = a.read(".gitignore");
    a.write(
        ".gitignore",
        &format!("{ignore}\n!/shifts/*/runtime/\n!/shifts/*/runtime/note.txt\n"),
    );

    let state = ns(&a.project, &a.home, &["share"]);
    let settings = seemed(&state, "rules.json").unwrap_or_else(|| panic!("settings: {state}"));
    assert_eq!(settings["fixed"], "settings", "{settings}");
    let signed_listed = seemed(&state, signed).unwrap_or_else(|| panic!("signed: {state}"));
    assert_eq!(signed_listed["fixed"], "signed", "{signed_listed}");
    let raw_listed = seemed(&state, raw).unwrap_or_else(|| panic!("raw: {state}"));
    assert_eq!(raw_listed["fixed"], "raw", "{raw_listed}");
    let dumped = state.to_string();
    assert!(!dumped.contains(made_up), "{dumped}");
    assert!(!dumped.contains(&key), "{dumped}");

    for path in ["rules.json", signed, raw] {
        let (said, code) = a.says(&["share", "--clean", path, "--apply"]);
        assert_eq!(code, 1, "{path}: {said}");
    }
    assert_eq!(a.read("rules.json"), rules.to_string());
    assert_eq!(a.read(signed), signed_text);
    assert_eq!(a.read(raw), raw_text);

    let preview = ns(&a.project, &a.home, &["share", "--clean", "shifts/monday"]);
    assert_eq!(preview["applied"], false, "{preview}");
    let left = |path: &str| {
        preview["leftSecrets"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|one| one["path"] == path)
    };
    assert!(left(signed), "{preview}");
    assert!(left(raw), "{preview}");
    let applied = ns(
        &a.project,
        &a.home,
        &["share", "--clean", "shifts/monday", "--apply"],
    );
    assert_eq!(applied["applied"], true, "{applied}");
    let left = |path: &str| {
        applied["leftSecrets"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|one| one["path"] == path)
    };
    assert!(left(signed), "{applied}");
    assert!(left(raw), "{applied}");
    assert_eq!(a.read("rules.json"), rules.to_string());
    assert_eq!(a.read(signed), signed_text);
    assert_eq!(a.read(raw), raw_text);
}

#[test]
fn with_sharing_off_a_secret_in_a_receipt_is_not_listed_and_stays() {
    let s = Scratch::new("secrets-share-off");
    git(&s.0, &["init", "-q", "--bare", "code.git"]);
    let a = Member::join(&s, Kept::WithTheCode, "a");
    write(&a.project.join("README.md"), "# Harbor\n");
    write(&a.project.join(".gitignore"), ".nightshift/\n");
    a.write("state-version", "5\n");
    a.write("rules.json", RULES);
    a.write("plans/harbor/contract.md", PLAN);
    git(&a.project, &["add", "README.md", ".gitignore"]);
    git(&a.project, &["commit", "-q", "-m", "save"]);
    let key = made_up_key();
    let text = format!("# Older\n\npassword=not-a-real-password\nkey {key}\n");
    let receipt = "shifts/monday/receipts/01-pier-aa11.md";
    a.write(receipt, &text);
    let state = ns(&a.project, &a.home, &["share"]);
    assert!(seemed(&state, receipt).is_none(), "{state}");
    assert_eq!(a.read(receipt), text);
}

#[test]
fn the_secret_settings_decide_what_listing_and_clean_take_out() {
    let key = made_up_key();
    let text = format!("# Older\n\nkey {key}\nid ACME-123456789012\nThe rest stays.\n");
    let receipt = "shifts/monday/receipts/01-pier-aa11.md";

    let s = Scratch::new("secrets-list-off");
    let [a, _b] = team(&s, Kept::WithTheCode);
    let mut rules: Value = serde_json::from_str(RULES).expect("the rules read");
    rules["takeOutSecrets"] = false.into();
    a.write("rules.json", &rules.to_string());
    a.write(receipt, &text);
    let state = ns(&a.project, &a.home, &["share"]);
    assert!(seemed(&state, receipt).is_none(), "{state}");
    ns(
        &a.project,
        &a.home,
        &["share", "--clean", receipt, "--apply"],
    );
    assert!(a.read(receipt).contains(&key), "{}", a.read(receipt));

    let s = Scratch::new("secrets-list-own-off");
    let [a, _b] = team(&s, Kept::WithTheCode);
    let mut rules: Value = serde_json::from_str(RULES).expect("the rules read");
    rules["useOwnSecretList"] = false.into();
    rules["alsoTakeOutSecrets"] = "ACME-[0-9]{12}".into();
    a.write("rules.json", &rules.to_string());
    a.write(receipt, &text);
    let state = ns(&a.project, &a.home, &["share"]);
    let listed = seemed(&state, receipt).unwrap_or_else(|| panic!("listed: {state}"));
    assert_eq!(finds_of(listed), [("pattern".to_owned(), 4)], "{listed}");
    ns(
        &a.project,
        &a.home,
        &["share", "--clean", receipt, "--apply"],
    );
    let next = a.read(receipt);
    assert!(next.contains(&key), "{next}");
    assert!(!next.contains("ACME-123456789012"), "{next}");
    assert!(next.contains("The rest stays."), "{next}");

    let s = Scratch::new("secrets-list-never");
    let [a, _b] = team(&s, Kept::WithTheCode);
    let mut rules: Value = serde_json::from_str(RULES).expect("the rules read");
    rules["alsoTakeOutSecrets"] = "ACME-[0-9]{12}".into();
    rules["neverTakeOutSecrets"] = "ACME-123456789012".into();
    a.write("rules.json", &rules.to_string());
    a.write(receipt, &text);
    let state = ns(&a.project, &a.home, &["share"]);
    let listed = seemed(&state, receipt).unwrap_or_else(|| panic!("listed: {state}"));
    assert!(
        finds_of(listed).iter().all(|(kind, _)| kind != "pattern"),
        "{listed}"
    );
    ns(
        &a.project,
        &a.home,
        &["share", "--clean", receipt, "--apply"],
    );
    assert!(
        a.read(receipt).contains("ACME-123456789012"),
        "{}",
        a.read(receipt)
    );
}

#[test]
fn a_broken_secret_pattern_is_named_and_the_own_list_still_lists() {
    let s = Scratch::new("secrets-broken");
    let [a, _b] = team(&s, Kept::WithTheCode);
    let key = made_up_key();
    let receipt = "shifts/monday/receipts/01-pier-aa11.md";
    let text = format!("# Older\n\nkey {key}\nid ACME-123456789012\nThe rest stays.\n");
    a.write(receipt, &text);
    let mut rules: Value = serde_json::from_str(RULES).expect("the rules read");
    rules["alsoTakeOutSecrets"] = "ACME-[0-9".into();
    a.write("rules.json", &rules.to_string());
    let state = ns(&a.project, &a.home, &["share"]);
    let problem = state["secretProblem"].as_str().unwrap_or_default();
    assert!(problem.contains("ACME-[0-9"), "{state}");
    assert!(problem.contains("alsoTakeOutSecrets"), "{state}");
    let listed = seemed(&state, receipt).unwrap_or_else(|| panic!("listed: {state}"));
    assert!(
        finds_of(listed).iter().any(|(kind, _)| kind == "key"),
        "{listed}"
    );
    assert_eq!(a.read(receipt), text, "listing changes nothing");
    let (said, code) = a.says(&["share"]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("ACME-[0-9"), "{said}");
    let (said, code) = a.says(&["share", "--set", "evidence=shared"]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("ACME-[0-9"), "{said}");
    let (said, code) = a.says(&["share", "--clean", receipt]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("ACME-[0-9"), "{said}");
    ns(
        &a.project,
        &a.home,
        &["share", "--clean", receipt, "--apply"],
    );
    let next = a.read(receipt);
    assert!(!next.contains(&key), "{next}");
    assert!(next.contains("ACME-123456789012"), "{next}");
    assert!(next.contains("The rest stays."), "{next}");
}

#[test]
fn a_shared_archive_keeps_the_raw_data_of_older_shifts_personal() {
    let s = Scratch::new("filed-raw");
    let [a, _b] = team(&s, Kept::WithTheCode);
    a.write(".gitignore", "/runtime/\n/archive/\n");
    let raw = [
        "archive/2026-11-02/usage-unknown/segments.tsv",
        "archive/2026-11-02/run/events/session.jsonl",
        "archive/2026-11-02/shift-log.md",
    ];
    for file in raw {
        a.write(file, "raw\n");
    }
    let receipt = "archive/2026-11-02/receipts/01-pier.md";
    a.write(receipt, "# 1. Pier\n");
    let set = ["share", "--set", "receipts=shared", "--apply"];
    ns(&a.project, &a.home, &set);
    let visible = git(&a.project, &["status", "--porcelain", "-uall"]);
    assert!(visible.contains(receipt), "{visible}");
    assert!(!raw.iter().any(|file| visible.contains(file)), "{visible}");
}

const OWN_FILES: &[&str] = &[
    "plans/harbor/notes.txt",
    "mine.md",
    "extra",
    "extra/keep.txt",
    "shifts/night/receipts/notes.txt",
    "shifts/night/receipts/notes.md",
    "shifts/night/receipts/01-pier-aa11/notes.txt",
    "shifts/night/runtime/events/notes.txt",
    "archive/filed/notes.txt",
    "archive/filed/notes.md",
    "archive/filed/receipts/notes.txt",
    "archive/filed/receipts/notes.md",
    "archive/filed/receipts/01-pier-aa11/notes.txt",
];

fn own_files_team(name: &str) -> (Scratch, Member) {
    let s = Scratch::new(name);
    let [a, _b] = team(&s, Kept::WithTheCode);
    a.write("plans/harbor/notes.txt", "notes\n");
    a.write(
        "plans/harbor/README.md",
        "# Harbor\n\n[the contract](contract.md)\n",
    );
    a.write("mine.md", "# Mine\n");
    a.write("extra/keep.txt", "keep\n");
    a.write("secret-own.txt", "private\n");
    a.write("shifts/night/receipts/notes.txt", "notes\n");
    a.write("shifts/night/receipts/notes.md", "# Notes\n");
    a.write("shifts/night/receipts/01-pier-aa11.md", "# 1. Pier\n");
    a.write("shifts/night/receipts/01-pier-aa11/notes.txt", "notes\n");
    a.write("shifts/night/runtime/events/notes.txt", "notes\n");
    a.write("shifts/night/runtime/events/session.jsonl", "{}\n");
    a.write("archive/filed/.shift-id", "filed\n");
    a.write("archive/filed/contract.md", PLAN);
    a.write("archive/filed/notes.txt", "notes\n");
    a.write("archive/filed/notes.md", "# Notes\n");
    a.write("archive/filed/receipts/notes.txt", "notes\n");
    a.write("archive/filed/receipts/notes.md", "# Notes\n");
    a.write("archive/filed/receipts/01-pier-aa11.md", "# 1. Pier\n");
    a.write("archive/filed/receipts/01-pier-aa11/notes.txt", "notes\n");
    ns(
        &a.project,
        &a.home,
        &["share", "--set", "events=shared", "--apply"],
    );
    let ignore = a.read(".gitignore");
    a.write(
        ".gitignore",
        &format!(
            "{ignore}\n!/mine.md\n!/extra/\n!/shifts/*/receipts/*/\n!/archive/*/receipts/*/\n"
        ),
    );
    (s, a)
}

#[test]
fn own_files_the_team_gets_are_listed_apart_from_the_pages_nightshift_draws() {
    let (_s, a) = own_files_team("own-files");
    let state = ns(&a.project, &a.home, &["share"]);
    let own = strings(&state["own"]);
    let drawn = strings(&state["reconstructable"]);
    for path in OWN_FILES {
        assert!(own.contains(&path.to_string()), "{path} own: {state}");
        assert!(
            !drawn.contains(&path.to_string()),
            "{path} reconstructable: {state}"
        );
    }
    for path in [
        "shifts/night/receipts/01-pier-aa11.md",
        "shifts/night/runtime/events/session.jsonl",
        "archive/filed/receipts/01-pier-aa11.md",
        "archive/filed/contract.md",
    ] {
        assert!(!own.contains(&path.to_owned()), "{path} own: {state}");
    }
    assert!(
        !own.contains(&"secret-own.txt".to_owned()),
        "ignored own file: {state}"
    );
    assert!(
        drawn.contains(&"plans/harbor/README.md".to_owned()),
        "{state}"
    );
    assert!(
        !own.contains(&"plans/harbor/README.md".to_owned()),
        "{state}"
    );
    assert!(
        !own.contains(&"plans/harbor/contract.md".to_owned()),
        "{state}"
    );
}

#[test]
fn the_share_text_lists_own_files_apart_from_the_pages_nightshift_draws() {
    let (_s, a) = own_files_team("own-files-text");
    let (said, code) = a.says(&["share"]);
    assert_eq!(code, 0, "{said}");
    for path in OWN_FILES {
        assert!(
            said.lines().any(|line| line == format!("own {path}")),
            "{said}"
        );
        assert!(
            !said
                .lines()
                .any(|line| line == format!("reconstructable {path}")),
            "{said}"
        );
    }
    assert!(
        !said.lines().any(|line| line == "own secret-own.txt"),
        "{said}"
    );
}

/// Starts `a`'s waiting plan, arms the conversation, and gives the first item a receipt of `text`.
fn receipt_at_work(a: &Member, text: &str) -> (String, PathBuf) {
    let (said, code) = a.start(["--plan", "harbor"]);
    assert_eq!(code, 0, "{said}");
    let shift = a.shifts().remove(0);
    let own = |rel: &str| format!("shifts/{shift}/{rel}");
    a.write(&own("runtime/.shift-armed"), "");
    a.write(
        &own("runtime/.shift-session"),
        &format!("{CONVERSATION}\n\n\n\nclaude\n"),
    );
    let _ = crate::support::plugin_root();
    let site = Site::open(&a.project, Some(shift.clone())).expect("the site opens");
    let receipt = nightshift_application::receipt::receipts::path(&site, "1. Pier.", None);
    write(&receipt, text);
    (shift, receipt)
}

fn tick_first(a: &Member, shift: &str) {
    let list = format!("shifts/{shift}/contract.md");
    a.write(&list, &a.read(&list).replace("- [ ]", "- [x]"));
    a.hook("pulse", "true");
}

#[test]
fn a_tick_takes_a_password_and_a_key_out_of_a_shared_receipt() {
    let s = Scratch::new("secrets-tick");
    let [a, _b] = team(&s, Kept::WithTheCode);
    let key = format!("{}{}", "sk-", "abcdefghijklmnopqrstuv");
    let older = format!("# Older\n\npassword=kept-as-written\n{key}\nThe rest stays.\n");
    a.write("shifts/monday/receipts/01-pier-aa11.md", &older);
    let text = format!("# 1. Pier\n\npassword=not-a-real-password\nkey {key}\nThe rest stays.\n");
    let (shift, receipt) = receipt_at_work(&a, &text);
    tick_first(&a, &shift);
    let next = crate::support::read_record(&receipt).expect("the receipt reads");
    assert!(!next.contains("not-a-real-password"), "{next}");
    assert!(!next.contains(&key), "{next}");
    assert!(next.contains("# 1. Pier"), "{next}");
    assert!(next.contains("The rest stays."), "{next}");
    assert!(next.contains("password="), "{next}");
    assert_eq!(a.read("shifts/monday/receipts/01-pier-aa11.md"), older);
    let log = a.read(&format!("shifts/{shift}/runtime/shift-log.md"));
    assert!(log.contains("password"), "{log}");
    assert!(log.contains("key"), "{log}");
    assert!(!log.contains("not-a-real-password"), "{log}");
    assert!(!log.contains(&key), "{log}");
}

#[test]
fn with_sharing_off_a_tick_leaves_a_password_and_a_key_as_they_are() {
    let s = Scratch::new("secrets-off");
    git(&s.0, &["init", "-q", "--bare", "code.git"]);
    let a = Member::join(&s, Kept::WithTheCode, "a");
    write(&a.project.join("README.md"), "# Harbor\n");
    write(&a.project.join(".gitignore"), ".nightshift/\n");
    a.write("state-version", "5\n");
    a.write("rules.json", RULES);
    a.write("plans/harbor/contract.md", PLAN);
    git(&a.project, &["add", "README.md", ".gitignore"]);
    git(&a.project, &["commit", "-q", "-m", "save"]);
    let key = format!("{}{}", "sk-", "abcdefghijklmnopqrstuv");
    let text = format!("# 1. Pier\n\npassword=not-a-real-password\nkey {key}\nThe rest stays.\n");
    let (shift, receipt) = receipt_at_work(&a, &text);
    tick_first(&a, &shift);
    let next = crate::support::read_record(&receipt).expect("the receipt reads");
    assert!(next.contains("password=not-a-real-password"), "{next}");
    assert!(next.contains(&key), "{next}");
}

#[test]
fn the_secret_settings_decide_what_a_tick_takes_out() {
    let key = format!("{}{}", "sk-", "abcdefghijklmnopqrstuv");
    let text = format!("# 1. Pier\n\nkey {key}\nid ACME-123456789012\nThe rest stays.\n");

    let s = Scratch::new("secrets-check-off");
    let [a, _b] = team(&s, Kept::WithTheCode);
    let mut rules: Value = serde_json::from_str(RULES).expect("the rules read");
    rules["takeOutSecrets"] = false.into();
    a.write("rules.json", &rules.to_string());
    let (shift, receipt) = receipt_at_work(&a, &text);
    tick_first(&a, &shift);
    let next = crate::support::read_record(&receipt).expect("the receipt reads");
    assert!(next.contains(&key), "{next}");

    let s = Scratch::new("secrets-own-off");
    let [a, _b] = team(&s, Kept::WithTheCode);
    let mut rules: Value = serde_json::from_str(RULES).expect("the rules read");
    rules["useOwnSecretList"] = false.into();
    rules["alsoTakeOutSecrets"] = "ACME-[0-9]{12}".into();
    a.write("rules.json", &rules.to_string());
    let (shift, receipt) = receipt_at_work(&a, &text);
    tick_first(&a, &shift);
    let next = crate::support::read_record(&receipt).expect("the receipt reads");
    assert!(next.contains(&key), "{next}");
    assert!(!next.contains("ACME-123456789012"), "{next}");
    assert!(next.contains("The rest stays."), "{next}");

    let s = Scratch::new("secrets-never");
    let [a, _b] = team(&s, Kept::WithTheCode);
    let mut rules: Value = serde_json::from_str(RULES).expect("the rules read");
    rules["alsoTakeOutSecrets"] = "ACME-[0-9]{12}".into();
    rules["neverTakeOutSecrets"] = "ACME-123456789012".into();
    a.write("rules.json", &rules.to_string());
    let (shift, receipt) = receipt_at_work(&a, &text);
    tick_first(&a, &shift);
    let next = crate::support::read_record(&receipt).expect("the receipt reads");
    assert!(next.contains("ACME-123456789012"), "{next}");
}

#[test]
fn a_hand_edited_broken_secret_pattern_leaves_the_own_list_on() {
    let s = Scratch::new("secrets-broken-tick");
    let [a, _b] = team(&s, Kept::WithTheCode);
    let key = format!("{}{}", "sk-", "abcdefghijklmnopqrstuv");
    let text = format!("# 1. Pier\n\nkey {key}\nid ACME-123456789012\nThe rest stays.\n");
    let (shift, receipt) = receipt_at_work(&a, &text);
    let mut rules: Value = serde_json::from_str(RULES).expect("the rules read");
    rules["alsoTakeOutSecrets"] = "ACME-[0-9".into();
    a.write("rules.json", &rules.to_string());
    tick_first(&a, &shift);
    let next = crate::support::read_record(&receipt).expect("the receipt reads");
    assert!(!next.contains(&key), "{next}");
    assert!(next.contains("ACME-123456789012"), "{next}");
    assert!(next.contains("The rest stays."), "{next}");
}

#[test]
fn the_first_share_offers_signing_once_and_a_no_is_kept() {
    let s = Scratch::new("share-offer");
    let [a, _b] = team(&s, Kept::WithTheCode);
    a.write("shifts/night/runtime/evidence/pier.png", "png\n");
    let preview = ns(&a.project, &a.home, &["share", "--set", "evidence=shared"]);
    assert_eq!(preview["offerSigning"], false, "{preview}");
    let applied = ns(
        &a.project,
        &a.home,
        &["share", "--set", "evidence=shared", "--apply"],
    );
    assert_eq!(applied["applied"], true, "{applied}");
    assert_eq!(applied["offerSigning"], true, "{applied}");
    let again = ns(
        &a.project,
        &a.home,
        &["share", "--set", "evidence=shared", "--apply"],
    );
    assert_eq!(again["offerSigning"], false, "{again}");

    let s = Scratch::new("share-offer-no");
    let [a, _b] = team(&s, Kept::WithTheCode);
    a.write("shifts/night/runtime/evidence/pier.png", "png\n");
    let first = ns(
        &a.project,
        &a.home,
        &["share", "--set", "evidence=shared", "--apply"],
    );
    assert_eq!(first["offerSigning"], true, "{first}");
    let declined = ns(&a.project, &a.home, &["share", "--offer", "declined"]);
    assert_eq!(declined["shareOffer"], "declined", "{declined}");
    let later = ns(
        &a.project,
        &a.home,
        &["share", "--set", "evidence=shared", "--apply"],
    );
    assert_eq!(later["offerSigning"], false, "{later}");
}

/// What is listed as a secret follows the project's settings, also beside the one shift of the
/// project, which keeps the settings it started with.
#[test]
fn the_list_of_secrets_follows_the_projects_settings_beside_its_only_shift() {
    let _ = crate::support::plugin_root();
    let s = Scratch::new("secrets-beside-a-shift");
    let [a, _b] = team(&s, Kept::WithTheCode);
    let (shift, _receipt) = receipt_at_work(&a, "# 1. Pier\n\nNothing here.\n");
    let mut rules: Value = serde_json::from_str(RULES).expect("the rules read");
    rules["neverTakeOutSecrets"] = "example-only-value".into();
    a.write("rules.json", &rules.to_string());
    let older = &format!("shifts/{shift}/receipts/older.md");
    a.write(older, "# Older\n\npassword=example-only-value\n");
    let state = ns(&a.project, &a.home, &["share"]);
    assert!(seemed(&state, older).is_none(), "{state}");
}

/// A project whose owner wrote the lines that share its event history shares the signed actions and
/// the keys with the next conversation, and each of the two can still be kept apart.
#[test]
fn an_event_history_shared_by_the_persons_own_lines_takes_in_the_signed_actions_and_keys() {
    let s = Scratch::new("events-by-hand");
    let [a, _b] = team(&s, Kept::WithTheCode);
    let signed = || a.holding(&["an-example-signature"]);
    let line = "{\"signature\":\"an-example-signature\"}\n";
    a.write("events/a.jsonl", line);
    a.write("roster/a.jsonl", line);
    let shipped = a.read(".gitignore");
    a.hook("session-start", "true");
    assert_eq!(a.read(".gitignore"), shipped, "nothing shares the events");

    let own = format!(
        "{shipped}\n# mine\n!/shifts/*/runtime/\n/shifts/*/runtime/*\n!/shifts/*/runtime/events/\n!/shifts/*/runtime/shift-log.md\n"
    );
    a.write(".gitignore", &own);
    a.hook("session-start", "true");
    let whole = a.read(".gitignore");
    assert!(whole.starts_with(&own), "{whole}");
    let both = [
        ".nightshift/events/a.jsonl".to_owned(),
        ".nightshift/roster/a.jsonl".to_owned(),
    ];
    assert_eq!(signed(), both);
    a.hook("session-start", "true");
    assert_eq!(a.read(".gitignore"), whole, "a second time adds nothing");

    let keep = |target: &str| {
        let choice = format!("{target}=personal");
        ns(&a.project, &a.home, &["share", "--set", &choice, "--apply"]);
    };
    keep("events/");
    let state = ns(&a.project, &a.home, &["share"]);
    assert_eq!(category(&state, "events")["choice"], "shared", "{state}");
    assert_eq!(path_entry(&state, "events/")["choice"], "personal");
    assert_eq!(path_entry(&state, "roster")["choice"], "shared");
    assert_eq!(signed(), both[1..]);

    keep("events");
    assert!(signed().is_empty(), "{:?}", signed());
}
