//! Which folder a project keeps its records in: the one the person's project list names, else the
//! one the project's link names, else the default one. A choice that leads nowhere is said and makes
//! no second folder, and a link that came through Git and leads outside waits for the person.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use nightshift_application::project::workspace::LINK_FILE;
use serde_json::json;

use crate::support::{execute, native_hook, plugin_root, spelled, Fixture, HookCall};
use crate::workspace::git;

/// A folder that holds projects, records folders and a person's own configuration side by side.
pub struct Bench {
    pub at: Fixture,
}

impl Bench {
    pub fn new(name: &str) -> Self {
        let at = Fixture::new(name);
        fs::remove_dir_all(at.project.join(".nightshift")).expect("the bench is no project");
        Self { at }
    }

    pub fn path(&self, rel: &str) -> PathBuf {
        self.at.project.join(rel)
    }

    /// The path of `rel` as a command prints it.
    pub fn shown(&self, rel: &str) -> String {
        spelled(&self.path(rel).display().to_string())
    }

    pub fn write(&self, rel: &str, text: &str) {
        let path = self.path(rel);
        fs::create_dir_all(path.parent().expect("a file has a folder")).expect("its folder");
        crate::support::write_record(path, text).expect("the file is written");
    }

    pub fn read(&self, rel: &str) -> String {
        crate::support::read_record(self.path(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
    }

    /// Make a records folder at `rel`.
    pub fn records(&self, rel: &str) {
        self.write(&format!("{rel}/state-version"), "5\n");
    }

    /// Make a repository of `rel` that holds everything in it.
    pub fn repository(&self, rel: &str) {
        git(&self.path(rel), &["init", "-q", "-b", "main"]);
        self.commit(rel);
    }

    pub fn commit(&self, rel: &str) {
        git(&self.path(rel), &["add", "-A"]);
        git(&self.path(rel), &["commit", "-q", "-m", "a change"]);
    }

    /// The line of the person's list that names `records` for `project`.
    pub fn listed(&self, project: &str, records: &str) -> String {
        format!(
            "# records\t{}\t{}\n",
            self.path(project).display(),
            self.path(records).display()
        )
    }

    /// Write the person's project list.
    pub fn list(&self, text: &str) {
        self.write("person/nightshift/projects.md", text);
    }

    /// The person whose list, room and own folder the commands read and write.
    fn person(&self) -> Vec<(String, String)> {
        let folder = self.path("person").display().to_string();
        [
            "HOME",
            "XDG_CONFIG_HOME",
            "XDG_DATA_HOME",
            "APPDATA",
            "LOCALAPPDATA",
        ]
        .map(|name| (name.to_owned(), folder.clone()))
        .into()
    }

    /// `ns args`, run in `project`.
    pub fn run(&self, project: &str, args: &[&str]) -> (String, i32) {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
        command
            .args(args)
            .current_dir(self.path(project))
            .envs(self.person())
            .env("NIGHTSHIFT_PLUGIN_ROOT", plugin_root())
            .env_remove("NIGHTSHIFT_SHIFT")
            .env_remove("NIGHTSHIFT_WORKSPACE")
            .env_remove("CLAUDE_PROJECT_DIR")
            .env_remove("CODEX_PROJECT_DIR")
            .env_remove("CURSOR_PROJECT_DIR");
        let (out, err, code) = execute(command, None);
        (spelled(&format!("{out}{err}")), code)
    }

    /// `ns args[0] --project <the project> args[1..]`.
    pub fn ns(&self, project: &str, args: &[&str]) -> (String, i32) {
        let at = self.path(project).display().to_string();
        let mut all = vec![args[0], "--project", &at];
        all.extend(&args[1..]);
        self.run(project, &all)
    }

    /// Whether the commands run in `project` use the records folder `records`.
    pub fn uses(&self, project: &str, records: &str) -> bool {
        let (said, code) = self.ns(project, &["path", "rules"]);
        code == 0 && said.trim() == format!("{}/rules.json", self.shown(records))
    }

    /// What the hook `name` of a conversation in `project` answers.
    fn hook(&self, project: &str, name: &str) -> String {
        let at = self.path(project);
        let payload = json!({
            "session_id": "s1",
            "cwd": at,
            "prompt": "go on",
            "tool_name": "Bash",
            "tool_input": {"command": "touch made-by-the-agent"},
        });
        let env = |_: &Path| {
            let mut all = self.person();
            all.push(("CLAUDE_PROJECT_DIR".into(), at.display().to_string()));
            all
        };
        let call = HookCall {
            host: "claude",
            hook: name,
            payload: &payload.to_string(),
            env: &env,
        };
        native_hook(&self.at, &call).0
    }
}

#[test]
fn the_list_comes_before_the_link_and_the_link_before_the_default_folder() {
    let b = Bench::new("choice-order");
    for folder in ["app/.nightshift", "app/notes", "kept/app"] {
        b.records(folder);
    }
    assert!(b.uses("app", "app/.nightshift"));

    b.write(&format!("app/{LINK_FILE}"), "notes\n");
    assert!(b.uses("app", "app/notes"));

    b.list(&b.listed("app", "kept/app"));
    assert!(b.uses("app", "kept/app"));
    // Both are named, so nobody looks for the records in the folder the link names.
    for verb in ["status", "doctor"] {
        let (said, _) = b.ns("app", &[verb]);
        for folder in ["kept/app", "app/notes"] {
            assert!(said.contains(&b.shown(folder)), "{verb}: {said}");
        }
    }

    // The list alone, and for no other project.
    fs::remove_file(b.path(&format!("app/{LINK_FILE}"))).expect("the link goes");
    assert!(b.uses("app", "kept/app"));
    b.records("other/.nightshift");
    assert!(b.uses("other", "other/.nightshift"));
}

#[test]
fn the_list_keeps_its_records_lines_until_their_project_is_removed() {
    let b = Bench::new("choice-list");
    for folder in ["app/.nightshift", "kept/app", "web/.nightshift"] {
        b.records(folder);
    }
    let own = b.path("app").display().to_string();
    let older = format!("# my projects\n{own}\n");
    b.list(&older);
    let (projects, _) = b.run("app", &["projects", "list"]);
    assert!(b.uses("app", "app/.nightshift"));

    // The line reads as a remark, so the projects are the same ones.
    b.list(&format!("{older}{}", b.listed("app", "kept/app")));
    assert_eq!(b.run("app", &["projects", "list"]).0, projects);
    let web = b.path("web").display().to_string();
    let (said, code) = b.run("app", &["projects", "add", &web]);
    assert_eq!(code, 0, "{said}");
    assert!(b.uses("app", "kept/app"));

    let (said, code) = b.run("app", &["projects", "remove", &own]);
    assert_eq!(code, 0, "{said}");
    let left = b.read("person/nightshift/projects.md");
    assert_eq!(left, format!("# my projects\n{web}\n"));
    assert!(b.uses("app", "app/.nightshift"));
}

#[test]
fn a_clone_finds_the_records_by_its_relative_link() {
    let b = Bench::new("choice-clone");
    b.records("team/notes/night");
    b.write(&format!("team/{LINK_FILE}"), "notes/night\n");
    b.repository("team");
    git(&b.path(""), &["clone", "-q", "team", "copy"]);
    for project in ["team", "copy"] {
        assert!(
            b.uses(project, &format!("{project}/notes/night")),
            "{project}"
        );
        assert!(!b.path(project).join(".nightshift").exists(), "{project}");
    }
}

#[test]
fn a_link_from_git_that_leads_outside_is_used_once_it_is_accepted() {
    let b = Bench::new("choice-outside");
    for folder in ["shared/night", "shared/other"] {
        b.records(folder);
    }
    let link = format!("app/{LINK_FILE}");
    b.write("app/read-me.md", "The project.\n");
    b.repository("app");
    b.write(&link, "../shared/night\n");
    assert!(b.uses("app", "shared/night"), "the person's own link");

    b.commit("app");
    let waits = |records: &str| {
        let (said, code) = b.ns("app", &["path", "rules"]);
        assert_ne!(code, 0, "{said}");
        for named in [b.shown(records).as_str(), "ns records-folder accept"] {
            assert!(said.contains(named), "{named}: {said}");
        }
        assert!(!b.path("app/.nightshift").exists());
    };
    waits("shared/night");
    let accept = || {
        let (said, code) = b.ns("app", &["records-folder", "accept"]);
        assert_eq!(code, 0, "{said}");
    };
    accept();
    assert!(b.uses("app", "shared/night"));

    // The same link leading to another folder is not the one that was accepted.
    b.write(&link, "../shared/other\n");
    b.commit("app");
    waits("shared/other");
    accept();
    assert!(b.uses("app", "shared/other"));

    // The folder the person's own list names needs no acceptance.
    b.write(&link, "../shared/night\n");
    b.commit("app");
    waits("shared/night");
    b.list(&b.listed("app", "shared/night"));
    assert!(b.uses("app", "shared/night"));
}

#[test]
fn a_choice_that_leads_nowhere_makes_no_folder() {
    let b = Bench::new("choice-nowhere");
    let link = |rel: &str| b.write(&format!("{rel}/{LINK_FILE}"), "../shared/night\n");
    // A folder the list names, one a private link names, and the one a clone's own link names.
    b.write("listed/read-me.md", "A project.\n");
    b.list(&b.listed("listed", "shared/night"));
    link("linked");
    link("team");
    b.repository("team");
    git(&b.path(""), &["clone", "-q", "team", "clone"]);

    for project in ["listed", "linked", "clone"] {
        for args in [
            &["status"][..],
            &["doctor"],
            &["path", "rules"],
            &["pages"],
            &["scaffold"],
            &["plan-new", "--name", "Night work"],
            &["start-preflight", "--host", "claude"],
        ] {
            let (said, _) = b.ns(project, args);
            let named = said.contains(&b.shown("shared/night"));
            assert!(named, "{project}: {args:?}: {said}");
        }
        // No shift can be at work there, so a conversation goes on as in any other project.
        for hook in [
            "session-start",
            "prompt-submit",
            "hardhat",
            "pulse",
            "clock-out-gate",
        ] {
            let said = b.hook(project, hook);
            let held = said.contains("BLOCKED") || said.contains("DO NOT STOP");
            assert!(!held, "{project}: {hook}: {said}");
        }
        for made in [&b.path(project).join(".nightshift"), &b.path("shared")] {
            assert!(!made.exists(), "{project}: {}", made.display());
        }
    }
}

#[test]
fn a_change_that_was_cut_short_says_where_the_records_still_are() {
    let b = Bench::new("choice-left");
    b.records("app/.nightshift");
    b.write("app/.nightshift/rules.json", "{}\n");
    b.list(&b.listed("app", "app/notes"));
    let (said, code) = b.ns("app", &["path", "rules"]);
    assert_ne!(code, 0, "{said}");
    assert!(said.contains(&b.shown("app/.nightshift")), "{said}");
    // An empty folder would hide them, so none is offered.
    assert!(!said.contains("records-folder fresh"), "{said}");
    assert!(!b.path("app/notes").exists());
}

#[test]
fn a_purge_forgets_the_listed_folder_and_leaves_a_link_git_tracks() {
    let b = Bench::new("choice-purge");
    b.write(&format!("app/{LINK_FILE}"), "notes/night\n");
    b.write("app/.gitignore", "notes/\n");
    b.repository("app");
    b.records("app/notes/night");
    b.write(
        "app/notes/night/shifts/night/punch-list.md",
        "# Punch List — night\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n",
    );
    let own = b.path("app").display().to_string();
    b.list(&format!("{own}\n{}", b.listed("app", "app/notes/night")));

    let records = b.path("app/notes/night").display().to_string();
    let (said, code) = b.ns("app", &["purge-workspace", "--confirm-path", &records]);
    assert_eq!(code, 0, "{said}");
    assert!(!b.path("app/notes/night").exists(), "{said}");
    assert_eq!(b.read(&format!("app/{LINK_FILE}")), "notes/night\n");
    assert_eq!(b.read("person/nightshift/projects.md"), format!("{own}\n"));
}
