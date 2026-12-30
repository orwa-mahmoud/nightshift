//! `ns projects` keeps the same list as the shell runtime: the same answers to add, list, remove
//! and found, and the same projects.md after each step.

use std::path::{Path, PathBuf};
use std::process::Command;

use nightshift_application::project::workspace::LINK_FILE;

use crate::records_choice::Bench;

struct Side {
    config: PathBuf,
    native: bool,
}

impl Side {
    fn run(&self, home: &Path, cwd: &Path, args: &[&str]) -> (String, String, i32) {
        let mut command = if self.native {
            let mut c = Command::new(env!("CARGO_BIN_EXE_ns"));
            c.arg("projects");
            c
        } else {
            let mut c = Command::new("bash");
            c.arg(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../../plugins/nightshift/runtime/projects.sh"),
            );
            c
        };
        command
            .args(args)
            .env("XDG_CONFIG_HOME", &self.config)
            .env("HOME", home)
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("CODEX_HOME")
            .env("TMPDIR", "/nonexistent-tmp")
            .current_dir(cwd);
        let (out, err, code) = crate::support::execute(command, None);
        let config = crate::support::spelled(&self.config.to_string_lossy());
        let text = |t: &str| t.replace(&config, "<config>");
        (text(&out), text(&err), code)
    }

    fn list_file(&self) -> String {
        let list =
            std::fs::read_to_string(self.config.join("nightshift/projects.md")).unwrap_or_default();
        crate::support::spelled(&list)
    }
}

#[test]
fn projects_matches_the_shell_runtime() {
    crate::support::git_identity();
    // Not under a temporary folder, since the list records only lasting folders by itself, and
    // under no state folder, wherever the repository is checked out.
    let root = crate::support::lasting_base().join(format!("projects-{}", std::process::id()));
    crate::support::clean(&root);
    let home = root.join("home");
    let alpha = home.join("work/alpha");
    let beta = home.join("work/beta");
    for dir in [&alpha, &beta, &home.join("work/plain")] {
        std::fs::create_dir_all(dir).expect("the folder is created");
    }
    std::fs::create_dir_all(beta.join(".nightshift")).expect("beta is a project");
    let sessions = home.join(".claude/projects/-beta");
    std::fs::create_dir_all(&sessions).expect("the sessions folder is created");
    std::fs::write(
        sessions.join("one.jsonl"),
        format!(
            "{{\"cwd\":\"{}\"}}\n",
            crate::support::json_path(&beta.join("src"))
        ),
    )
    .expect("the session is written");
    std::fs::create_dir_all(beta.join("src")).expect("the folder is created");

    let shell = Side {
        config: root.join("config-shell"),
        native: false,
    };
    let native = Side {
        config: root.join("config-native"),
        native: true,
    };
    let (a, b) = (
        alpha.to_string_lossy().into_owned(),
        beta.to_string_lossy().into_owned(),
    );
    let steps: Vec<Vec<&str>> = vec![
        vec!["list"],
        vec!["found"],
        vec!["add", &a],
        vec!["add", &a],
        vec!["add", &b],
        vec!["found"],
        vec!["list"],
        vec!["remove", &a],
        vec!["remove", &a],
        vec!["add", "work/plain"],
        vec!["add", "/no/such/folder"],
        vec!["list", "x"],
        vec!["remove"],
        vec!["bogus", "two", "three"],
        vec!["--bogus"],
        vec![],
    ];
    for step in steps {
        assert_eq!(
            native.run(&home, &home, &step),
            shell.run(&home, &home, &step),
            "projects {step:?}"
        );
        assert_eq!(
            native.list_file(),
            shell.list_file(),
            "projects.md after {step:?}"
        );
    }
    crate::support::clean(&root);
}

/// The person's list, in their own folder on the bench.
const LIST: &str = "person/nightshift/projects.md";

/// Set the project at `yard` up, with the repository `yard/code` whose link names it.
fn set_yard_up(b: &Bench) {
    b.records("yard/.nightshift");
    b.write(
        &format!("yard/code/{LINK_FILE}"),
        &format!("{}\n", b.path("yard").display()),
    );
}

/// What `ns projects args` says on the bench, and how it ends.
fn projects(b: &Bench, args: &[&str]) -> (String, i32) {
    let mut all = vec!["projects"];
    all.extend(args);
    b.run("yard", &all)
}

/// `rel` as a person types it.
fn typed(b: &Bench, rel: &str) -> String {
    b.path(rel).display().to_string()
}

#[test]
fn a_folder_whose_link_names_a_project_adds_that_project_and_no_second_one() {
    let b = Bench::new("projects-linked");
    set_yard_up(&b);
    let yard = b.shown("yard");
    assert_eq!(
        projects(&b, &["add", &typed(&b, "yard/code")]),
        (format!("added\t{yard}\n"), 0)
    );
    assert_eq!(projects(&b, &["list"]), (format!("{yard}\n"), 0));

    // Setting that folder up uses the records there are, and makes no folder of its own.
    let (said, _) = b.ns("yard/code", &["setup-project", "--mode", "artifact"]);
    assert!(b.uses("yard/code", "yard/.nightshift"), "{said}");
    assert!(!b.path("yard/code/.nightshift").exists(), "{said}");
    assert_eq!(projects(&b, &["list"]), (format!("{yard}\n"), 0));
}

#[test]
fn a_listed_project_is_there_already_under_every_spelling_of_its_folder() {
    let b = Bench::new("projects-spelled");
    set_yard_up(&b);
    let yard = b.shown("yard");
    projects(&b, &["add", &typed(&b, "yard")]);
    let mut spellings = vec![
        typed(&b, "yard"),
        format!("{}/", typed(&b, "yard")),
        typed(&b, "yard/code"),
    ];
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(b.path("yard"), b.path("shortcut")).expect("the link is made");
        spellings.push(typed(&b, "shortcut"));
    }
    if cfg!(any(target_os = "macos", windows)) {
        spellings.push(typed(&b, "YARD"));
    }
    let before = b.read(LIST);
    for spelling in spellings {
        assert_eq!(
            projects(&b, &["add", &spelling]),
            (format!("already\t{yard}\n"), 0),
            "{spelling}"
        );
    }
    assert_eq!(b.read(LIST), before);
}

#[test]
fn a_folder_inside_a_project_joins_the_list_only_as_a_project_of_its_own() {
    let b = Bench::new("projects-inside");
    set_yard_up(&b);
    b.write("yard/docs/guide.md", "# Guide\n");
    let docs = typed(&b, "yard/docs");
    let (said, code) = projects(&b, &["add", &docs]);
    assert_eq!(code, 2, "{said}");
    assert!(said.contains(&b.shown("yard")), "{said}");
    assert_eq!(projects(&b, &["list"]), (String::new(), 0));

    let shown = b.shown("yard/docs");
    assert_eq!(
        projects(&b, &["add", "--own", &docs]),
        (format!("added\t{shown}\n"), 0)
    );
    assert_eq!(projects(&b, &["list"]), (format!("{shown}\n"), 0));
}

#[test]
fn adding_without_a_folder_takes_the_project_the_command_runs_in() {
    let b = Bench::new("projects-here");
    set_yard_up(&b);
    b.write("yard/docs/guide.md", "# Guide\n");
    let docs = typed(&b, "yard/docs");
    let yard = b.shown("yard");
    assert_eq!(
        projects(&b, &["--project", &docs, "add"]),
        (format!("added\t{yard}\n"), 0)
    );
    assert_eq!(projects(&b, &["list"]), (format!("{yard}\n"), 0));
}

#[test]
fn a_repository_listed_before_its_project_is_shown_once_as_the_project() {
    let b = Bench::new("projects-repository-first");
    b.write("yard/code/main.rs", "fn main() {}\n");
    projects(&b, &["add", &typed(&b, "yard/code")]);
    set_yard_up(&b);
    let yard = b.shown("yard");
    assert_eq!(projects(&b, &["list"]), (format!("{yard}\n"), 0));
    assert_eq!(
        projects(&b, &["add", &typed(&b, "yard")]),
        (format!("already\t{yard}\n"), 0)
    );
    assert_eq!(projects(&b, &["list"]), (format!("{yard}\n"), 0));
}

#[test]
fn a_list_that_holds_a_project_twice_shows_it_once_and_loses_it_whole() {
    let b = Bench::new("projects-twice");
    set_yard_up(&b);
    b.records("other/.nightshift");
    let list = ["yard", "other", "yard/code", ""]
        .map(|folder| {
            if folder.is_empty() {
                String::new()
            } else {
                typed(&b, folder)
            }
        })
        .join("\n");
    let (yard, other) = (b.shown("yard"), b.shown("other"));
    for named in ["yard", "yard/code"] {
        b.list(&list);
        assert_eq!(projects(&b, &["list"]), (format!("{yard}\n{other}\n"), 0));
        assert_eq!(
            projects(&b, &["remove", &typed(&b, named)]),
            (format!("removed\t{yard}\n"), 0),
            "{named}"
        );
        assert_eq!(b.read(LIST), format!("{}\n", typed(&b, "other")));
    }
}
